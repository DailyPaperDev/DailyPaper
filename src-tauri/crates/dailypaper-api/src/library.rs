//! Zotero-style library commands: collections, tags, PDF attachments and
//! metadata-assisted imports.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dailypaper_pdf::{
    LandingPageResolution, MetadataLookup, OpenAccessLookup, PdfFileMetadata, PdfService,
    PdfSourceCandidate, collect_auto_pdf_candidates, collect_pdf_candidates,
    download_pdf_with_policy_and_referrer, extract_doi, extract_pdf_metadata,
    lookup_metadata_by_doi, lookup_metadata_by_query, lookup_open_access, resolve_landing_page,
    resolve_pdf_path, safe_file_name, validate_pdf_header,
};
pub use dailypaper_storage::LibraryTrashItem;
use dailypaper_storage::{
    LibraryAttachment, LibraryAttachmentInput, LibraryCollection, LibraryDuplicateCandidate,
    LibraryPage, LibraryPaperInput, LibraryPaperMetadata, LibraryTag, LocalPdfRecord,
    normalize_dedup_doi, normalize_library_doi,
};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tauri::State;
use tokio::fs::{self, File};
use tokio::io::AsyncReadExt;

use crate::pdf::{
    PdfMetadataResponse, spawn_pdf_index_for_attachment, spawn_pdf_index_for_attachment_detached,
};
use crate::validation::clean_paper_id;

const MAX_FILE_PATH_CHARS: usize = 4096;
const LIBRARY_DIR_NAME: &str = "library";
const LIBRARY_PDF_AUTO_ATTEMPTS: usize = 3;
const LIBRARY_PDF_MAX_RESOLVED_PER_PAGE: usize = 4;
const LIBRARY_PDF_RETRY_DELAY: Duration = Duration::from_millis(300);
static ATTACHMENT_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPageResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub page: LibraryPage,
    pub local_pdfs: BTreeMap<String, LocalPdfRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCollectionResponse {
    pub ok: bool,
    pub collection: LibraryCollection,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOkResponse {
    pub ok: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTrashResponse {
    pub ok: bool,
    pub items: Vec<LibraryTrashItem>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTagResponse {
    pub ok: bool,
    pub tag: LibraryTag,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRefreshMetadataResponse {
    pub ok: bool,
    pub paper_id: String,
    pub updated: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPaperRelationsResponse {
    pub ok: bool,
    pub paper_id: String,
    pub collection_ids: Option<Vec<String>>,
    pub tags: Option<Vec<LibraryTag>>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPdfImportDecision {
    pub action: String,
    #[serde(default)]
    pub paper_id: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPdfImportResponse {
    pub ok: bool,
    pub paper_id: String,
    pub created: bool,
    pub metadata_matched: bool,
    pub attachment: Option<LibraryAttachment>,
    pub needs_confirmation: bool,
    pub metadata: Option<LibraryPaperMetadata>,
    pub duplicate_candidates: Vec<LibraryDuplicateCandidate>,
    pub replaced_attachment_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDoiResponse {
    pub ok: bool,
    pub paper_id: String,
    pub created: bool,
    pub attachment: Option<LibraryAttachment>,
    pub download_error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySendResponse {
    pub ok: bool,
    pub paper_id: String,
    pub collection_id: Option<String>,
    pub attachment: Option<LibraryAttachment>,
    pub attachment_error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPdfDownloadResponse {
    pub ok: bool,
    pub paper_id: String,
    pub attachment: LibraryAttachment,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPdfSource {
    pub url: String,
    pub label: String,
    pub kind: String,
    pub is_preprint: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing_page_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPdfSourcesResponse {
    pub ok: bool,
    pub paper_id: String,
    pub sources: Vec<LibraryPdfSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub(crate) fn clean_library_id(value: &str, label: &str) -> Result<String, String> {
    let cleaned = value.trim();
    if cleaned.is_empty() || cleaned.len() > 120 {
        return Err(format!("{label}无效"));
    }
    if !cleaned
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(format!("{label}无效"));
    }
    Ok(cleaned.to_owned())
}

fn clean_optional_id(value: Option<String>, label: &str) -> Result<Option<String>, String> {
    match value {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                clean_library_id(trimmed, label).map(Some)
            }
        }
        None => Ok(None),
    }
}

fn lookup_error(lookup: &MetadataLookup, fallback: &str) -> String {
    lookup.error.clone().unwrap_or_else(|| fallback.to_owned())
}

/// Refresh a Library paper's metadata from Crossref. Lookup functions are
/// injected so the flow can be tested offline without touching the network.
#[doc(hidden)]
pub async fn refresh_library_paper_metadata_with_lookup<D, DFut, Q, QFut>(
    storage: &dailypaper_storage::Storage,
    paper_id: &str,
    lookup_doi: D,
    lookup_query: Q,
) -> Result<LibraryRefreshMetadataResponse, String>
where
    D: FnOnce(String) -> DFut,
    DFut: std::future::Future<Output = MetadataLookup>,
    Q: FnOnce(String) -> QFut,
    QFut: std::future::Future<Output = MetadataLookup>,
{
    let target = storage
        .library_refresh_target(paper_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "论文不在文献库中".to_owned())?;
    let title = target.title.trim().to_owned();
    let doi = normalize_dedup_doi(&target.doi);
    if doi.is_empty() && title.is_empty() {
        return Err("论文缺少 DOI 和标题，无法刷新元数据".to_owned());
    }
    let mut found = None;
    if !doi.is_empty() {
        let lookup = lookup_doi(doi.clone()).await;
        if !lookup.ok {
            return Err(lookup_error(&lookup, "元信息查询失败"));
        }
        if lookup.found {
            found = lookup.metadata;
        }
    }
    if found.is_none() && !title.is_empty() {
        let lookup = lookup_query(title.clone()).await;
        if !lookup.ok {
            return Err(lookup_error(&lookup, "元信息查询失败"));
        }
        if lookup.found {
            found = lookup.metadata;
        }
    }
    let Some(mut metadata) = found else {
        return Err(if doi.is_empty() {
            "未找到匹配的文献元数据".to_owned()
        } else {
            "未找到该 DOI 的文献元数据".to_owned()
        });
    };
    if metadata.doi.trim().is_empty() && !doi.is_empty() {
        metadata.doi = doi;
    }
    if metadata.title.trim().is_empty() {
        metadata.title = title;
    }
    storage
        .refresh_library_paper_metadata(paper_id, metadata)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryRefreshMetadataResponse {
        ok: true,
        paper_id: paper_id.to_owned(),
        updated: true,
    })
}

fn new_attachment_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = ATTACHMENT_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{}-{nanos}-{counter}", std::process::id());
    let hex: String = Sha1::digest(seed.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("att-{}", &hex[..16])
}

fn library_pdf_dir(service: &PdfService) -> PathBuf {
    service.pdf_dir().join(LIBRARY_DIR_NAME)
}

async fn ensure_library_pdf_dir(service: &PdfService) -> Result<PathBuf, String> {
    let dir = library_pdf_dir(service);
    fs::create_dir_all(&dir)
        .await
        .map_err(|_| "无法创建文献库 PDF 目录".to_owned())?;
    Ok(dir)
}

pub(crate) async fn verify_library_pdf_available(
    service: &PdfService,
    paper_id: &str,
) -> Result<(), String> {
    let attachments = service
        .storage()
        .library_attachments_for_paper(paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let dir = library_pdf_dir(service);
    for attachment in attachments {
        let Ok(Some(file)) = service
            .storage()
            .library_attachment_file(&attachment.id)
            .await
        else {
            continue;
        };
        let Ok(path) = resolve_pdf_path(&dir, &file.file_name) else {
            continue;
        };
        let Ok(mut handle) = File::open(&path).await else {
            continue;
        };
        let mut header = [0u8; 5];
        if handle.read_exact(&mut header).await.is_ok() && validate_pdf_header(&header) {
            return Ok(());
        }
    }
    Err("本地还没有这篇论文的 PDF".to_owned())
}

async fn validate_pdf_file(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("请选择 PDF 文件".to_owned());
    }
    if trimmed.chars().count() > MAX_FILE_PATH_CHARS {
        return Err("PDF 文件路径过长".to_owned());
    }
    let path = PathBuf::from(trimmed);
    let metadata = fs::metadata(&path)
        .await
        .map_err(|_| "所选 PDF 文件不存在或无法读取".to_owned())?;
    if !metadata.is_file() {
        return Err("请选择 PDF 文件".to_owned());
    }
    let mut file = File::open(&path)
        .await
        .map_err(|_| "所选 PDF 文件无法读取".to_owned())?;
    let mut header = [0u8; 5];
    file.read_exact(&mut header)
        .await
        .map_err(|_| "所选文件不是有效 PDF".to_owned())?;
    if !validate_pdf_header(&header) {
        return Err("所选文件不是有效 PDF".to_owned());
    }
    Ok(path)
}

async fn extract_pdf_file_metadata(path: &Path) -> Option<PdfFileMetadata> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || extract_pdf_metadata(&path))
        .await
        .ok()
        .and_then(Result::ok)
}

fn original_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("document.pdf")
        .chars()
        .take(200)
        .collect()
}

fn split_authors(raw: Option<&str>) -> Vec<String> {
    let Some(text) = raw else {
        return Vec::new();
    };
    let parts: Vec<String> = if text.contains(';') || text.contains('\n') {
        text.split([';', '\n'])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    } else if let Some((first, rest)) = text.split_once(" and ") {
        std::iter::once(first)
            .chain(rest.split(" and "))
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    } else {
        vec![text.trim().to_owned()]
    };
    parts.into_iter().take(200).collect()
}

fn split_keywords(raw: Option<&str>) -> Vec<String> {
    let Some(text) = raw else {
        return Vec::new();
    };
    text.split([',', ';', '\n'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| item.chars().take(80).collect())
        .take(80)
        .collect()
}

#[doc(hidden)]
pub async fn resolve_pdf_metadata_with_lookup<D, DFut, Q, QFut>(
    original_name: &str,
    pdf_meta: Option<&PdfFileMetadata>,
    lookup_doi: D,
    lookup_query: Q,
) -> (LibraryPaperMetadata, bool)
where
    D: FnOnce(String) -> DFut,
    DFut: std::future::Future<Output = MetadataLookup>,
    Q: FnOnce(String) -> QFut,
    QFut: std::future::Future<Output = MetadataLookup>,
{
    let mut embedded = LibraryPaperMetadata::default();
    if let Some(meta) = pdf_meta {
        embedded.title = meta.title.clone().unwrap_or_default();
        embedded.authors = split_authors(meta.author.as_deref());
        embedded.keywords = split_keywords(meta.keywords.as_deref());
    }
    if embedded.title.trim().is_empty() {
        embedded.title = Path::new(original_name)
            .file_stem()
            .and_then(|value| value.to_str())
            .map(|value| value.replace(['_', '-'], " "))
            .unwrap_or_else(|| "Untitled paper".to_owned());
    }
    let mut doi_candidate: Option<String> = pdf_meta.and_then(|meta| meta.doi.clone());
    if doi_candidate.is_none()
        && let Some(meta) = pdf_meta
    {
        for value in [
            meta.title.as_deref(),
            meta.subject.as_deref(),
            meta.keywords.as_deref(),
            meta.creator.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(doi) = extract_doi(value) {
                doi_candidate = Some(doi);
                break;
            }
        }
    }
    if doi_candidate.is_none() {
        doi_candidate = extract_doi(original_name);
    }

    if let Some(doi) = doi_candidate.clone() {
        let lookup = lookup_doi(doi).await;
        if lookup.ok
            && lookup.found
            && let Some(mut metadata) = lookup.metadata
        {
            if metadata.authors.is_empty() {
                metadata.authors = embedded.authors.clone();
            }
            if metadata.keywords.is_empty() {
                metadata.keywords = embedded.keywords.clone();
            }
            return (metadata, true);
        }
    }

    let query = format!(
        "{} {}",
        embedded.title.trim(),
        embedded.authors.first().map(String::as_str).unwrap_or("")
    );
    if query.trim().len() >= 4 {
        let lookup = lookup_query(query).await;
        if lookup.ok
            && lookup.found
            && let Some(mut metadata) = lookup.metadata
        {
            if metadata.authors.is_empty() {
                metadata.authors = embedded.authors.clone();
            }
            if metadata.keywords.is_empty() {
                metadata.keywords = embedded.keywords.clone();
            }
            return (metadata, true);
        }
    }

    embedded.doi = doi_candidate.unwrap_or_default();
    (embedded, false)
}

async fn resolve_pdf_metadata(
    original_name: &str,
    pdf_meta: Option<&PdfFileMetadata>,
) -> (LibraryPaperMetadata, bool) {
    resolve_pdf_metadata_with_lookup(
        original_name,
        pdf_meta,
        |doi| async move { lookup_metadata_by_doi(&doi).await },
        |query| async move { lookup_metadata_by_query(&query).await },
    )
    .await
}

fn pdf_display_name(title: &str) -> String {
    let clean_title = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect::<String>();
    if clean_title.is_empty() {
        "Open Access PDF.pdf".to_owned()
    } else {
        format!("{clean_title}.pdf")
    }
}

async fn store_existing_local_pdf(
    service: &PdfService,
    paper_id: &str,
    source: &Path,
    title: &str,
    source_url: &str,
    page_count: Option<i64>,
) -> Result<LibraryAttachment, String> {
    let dir = ensure_library_pdf_dir(service).await?;
    let attachment_id = new_attachment_id();
    let file_name = safe_file_name(&attachment_id);
    let destination = dir.join(&file_name);
    fs::copy(source, &destination)
        .await
        .map_err(|_| "无法将 PDF 复制到文献库目录".to_owned())?;
    let size = fs::metadata(&destination)
        .await
        .map(|meta| meta.len() as i64)
        .unwrap_or(0);
    let kind = if source_url.trim().is_empty() {
        "uploaded"
    } else {
        "downloaded"
    };
    let input = LibraryAttachmentInput {
        id: attachment_id,
        paper_id: paper_id.to_owned(),
        file_name,
        display_name: pdf_display_name(title),
        source_url: source_url.trim().to_owned(),
        kind: kind.to_owned(),
        size_bytes: size.max(0),
        page_count,
    };
    match service.storage().add_library_attachment(&input).await {
        Ok(attachment) => Ok(attachment),
        Err(error) => {
            let _ = fs::remove_file(&destination).await;
            Err(error.to_string())
        }
    }
}

async fn store_uploaded_pdf(
    service: &PdfService,
    paper_id: &str,
    source: &Path,
    original_name: &str,
    page_count: Option<i64>,
) -> Result<LibraryAttachment, String> {
    let dir = ensure_library_pdf_dir(service).await?;
    let attachment_id = new_attachment_id();
    let file_name = safe_file_name(&attachment_id);
    let destination = dir.join(&file_name);
    fs::copy(source, &destination)
        .await
        .map_err(|_| "无法将 PDF 复制到文献库目录".to_owned())?;
    let size = fs::metadata(&destination)
        .await
        .map(|meta| meta.len() as i64)
        .unwrap_or(0);
    let input = LibraryAttachmentInput {
        id: attachment_id,
        paper_id: paper_id.to_owned(),
        file_name,
        display_name: original_name.to_owned(),
        source_url: String::new(),
        kind: "uploaded".to_owned(),
        size_bytes: size.max(0),
        page_count,
    };
    match service.storage().add_library_attachment(&input).await {
        Ok(attachment) => Ok(attachment),
        Err(error) => {
            let _ = fs::remove_file(&destination).await;
            Err(error.to_string())
        }
    }
}

fn normalize_source_url(value: &str) -> String {
    let trimmed = value.trim();
    match url::Url::parse(trimmed) {
        Ok(mut parsed) => {
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => trimmed.to_owned(),
    }
}

fn library_pdf_source(candidate: &PdfSourceCandidate) -> LibraryPdfSource {
    LibraryPdfSource {
        url: candidate.url.clone(),
        label: candidate.label.clone(),
        kind: candidate.kind.clone(),
        is_preprint: candidate.is_preprint,
        landing_page_url: candidate.landing_page_url.clone(),
        version: candidate.version.clone(),
    }
}

async fn download_attachment(
    service: &PdfService,
    paper_id: &str,
    url: &str,
    title: &str,
    referrer: Option<&str>,
) -> Result<LibraryAttachment, String> {
    let dir = ensure_library_pdf_dir(service).await?;
    let attachment_id = new_attachment_id();
    let file_name = safe_file_name(&attachment_id);
    let destination = dir.join(&file_name);
    let downloaded = download_pdf_with_policy_and_referrer(
        url,
        &destination,
        service.enforces_url_policy(),
        referrer,
    )
    .await
    .map_err(|error| error.message)?;
    let page_count = extract_pdf_file_metadata(&destination)
        .await
        .map(|meta| meta.page_count as i64);
    let display_name = pdf_display_name(title);
    let input = LibraryAttachmentInput {
        id: attachment_id,
        paper_id: paper_id.to_owned(),
        file_name,
        display_name,
        source_url: url.to_owned(),
        kind: "downloaded".to_owned(),
        size_bytes: downloaded.size as i64,
        page_count,
    };
    match service.storage().add_library_attachment(&input).await {
        Ok(attachment) => Ok(attachment),
        Err(error) => {
            let _ = fs::remove_file(&destination).await;
            Err(error.to_string())
        }
    }
}

async fn resolve_landing_cached(
    cache: &mut Vec<(String, Result<LandingPageResolution, String>)>,
    url: &str,
    enforce_url_policy: bool,
) -> Result<LandingPageResolution, String> {
    if let Some((_, result)) = cache.iter().find(|(key, _)| key == url) {
        return result.clone();
    }
    let result = resolve_landing_page(url, enforce_url_policy)
        .await
        .map_err(|error| error.message);
    cache.push((url.to_owned(), result.clone()));
    result
}

fn push_expanded_candidate(
    expanded: &mut Vec<(PdfSourceCandidate, String)>,
    candidate: PdfSourceCandidate,
    referrer: String,
) -> bool {
    let key = normalize_source_url(&candidate.url);
    if expanded
        .iter()
        .any(|(existing, _)| normalize_source_url(&existing.url) == key)
    {
        return false;
    }
    expanded.push((candidate, referrer));
    true
}

fn append_resolved_downloads(
    work: &mut Vec<(PdfSourceCandidate, Option<String>)>,
    expanded: &mut Vec<(PdfSourceCandidate, String)>,
    resolution: &LandingPageResolution,
    parent: &PdfSourceCandidate,
) {
    for pdf_url in resolution
        .pdf_urls
        .iter()
        .take(LIBRARY_PDF_MAX_RESOLVED_PER_PAGE)
    {
        let discovered = PdfSourceCandidate {
            url: pdf_url.clone(),
            label: parent.label.clone(),
            kind: "other".to_owned(),
            is_preprint: parent.is_preprint,
            landing_page_url: None,
            version: parent.version.clone(),
            host_type: parent.host_type.clone(),
        };
        if push_expanded_candidate(expanded, discovered.clone(), resolution.page_url.clone()) {
            work.push((discovered, Some(resolution.page_url.clone())));
        }
    }
}

async fn auto_download_attachment<O, OFut>(
    service: &PdfService,
    paper_id: &str,
    doi: &str,
    title: &str,
    lookup_oa: O,
) -> Result<LibraryAttachment, String>
where
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    auto_download_attachment_with_source(service, paper_id, doi, title, None, lookup_oa).await
}

async fn auto_download_attachment_with_source<O, OFut>(
    service: &PdfService,
    paper_id: &str,
    doi: &str,
    title: &str,
    source_url: Option<&str>,
    lookup_oa: O,
) -> Result<LibraryAttachment, String>
where
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    let trimmed_doi = doi.trim();
    let oa = if trimmed_doi.is_empty() || trimmed_doi.starts_with("local:") {
        OpenAccessLookup::default()
    } else {
        lookup_oa(trimmed_doi.to_owned()).await
    };
    let info = service.storage().paper_pdf_info(paper_id).await.ok();
    let sources = service
        .storage()
        .paper_sources(paper_id)
        .await
        .unwrap_or_default();
    let all_candidates = info
        .as_ref()
        .map(|info| collect_pdf_candidates(info, &sources, &oa))
        .unwrap_or_default();

    let explicit_source = source_url.map(str::trim).filter(|value| !value.is_empty());
    let candidates: Vec<PdfSourceCandidate> = match explicit_source {
        Some(requested) => {
            let key = normalize_source_url(requested);
            all_candidates
                .iter()
                .find(|candidate| normalize_source_url(&candidate.url) == key)
                .cloned()
                .map(|candidate| vec![candidate])
                .ok_or_else(|| "未找到指定的 PDF 来源".to_owned())?
        }
        None => match info.as_ref() {
            Some(info) => {
                let mut candidates = collect_auto_pdf_candidates(info, &sources, &oa);
                if !service.page_discovery_enabled() {
                    candidates.retain(|candidate| candidate.kind != "landing");
                }
                candidates
            }
            None => Vec::new(),
        },
    };

    if oa.ok && explicit_source.is_none() {
        let cached_pdf = oa.pdf_url.clone().or_else(|| {
            candidates
                .iter()
                .find(|candidate| candidate.kind != "landing")
                .map(|candidate| candidate.url.clone())
        });
        let _ = service
            .storage()
            .set_paper_pdf_cache(paper_id, cached_pdf.as_deref(), oa.oa_url.as_deref())
            .await;
    }
    if candidates.is_empty() {
        return Err(oa
            .error
            .unwrap_or_else(|| "未找到可自动下载的开放获取 PDF".to_owned()));
    }

    let mut last_error = String::new();
    let mut any_attempt = false;
    let mut page_cache: Vec<(String, Result<LandingPageResolution, String>)> = Vec::new();
    let mut expanded: Vec<(PdfSourceCandidate, String)> = Vec::new();

    for attempt in 0..LIBRARY_PDF_AUTO_ATTEMPTS {
        let mut tried_this_round: Vec<String> = Vec::new();
        let mut work: Vec<(PdfSourceCandidate, Option<String>)> = candidates
            .iter()
            .cloned()
            .map(|candidate| (candidate, None))
            .chain(
                expanded
                    .iter()
                    .cloned()
                    .map(|(candidate, referrer)| (candidate, Some(referrer))),
            )
            .collect();
        let mut index = 0usize;
        while index < work.len() {
            let (candidate, referrer_override) = work[index].clone();
            index += 1;
            let key = normalize_source_url(&candidate.url);
            if tried_this_round.iter().any(|tried| tried == &key) {
                continue;
            }
            tried_this_round.push(key);
            any_attempt = true;

            if candidate.kind != "landing" {
                let referrer = referrer_override.or_else(|| candidate.landing_page_url.clone());
                match download_attachment(
                    service,
                    paper_id,
                    &candidate.url,
                    title,
                    referrer.as_deref(),
                )
                .await
                {
                    Ok(attachment) => {
                        spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
                        return Ok(attachment);
                    }
                    Err(error) => {
                        last_error = error;
                        if service.page_discovery_enabled()
                            && let Some(landing) = candidate.landing_page_url.as_deref()
                        {
                            match resolve_landing_cached(
                                &mut page_cache,
                                landing,
                                service.enforces_url_policy(),
                            )
                            .await
                            {
                                Ok(resolution) => {
                                    append_resolved_downloads(
                                        &mut work,
                                        &mut expanded,
                                        &resolution,
                                        &candidate,
                                    );
                                }
                                Err(error) => last_error = error,
                            }
                        }
                    }
                }
            } else if service.page_discovery_enabled() {
                match resolve_landing_cached(
                    &mut page_cache,
                    &candidate.url,
                    service.enforces_url_policy(),
                )
                .await
                {
                    Ok(resolution) => {
                        append_resolved_downloads(
                            &mut work,
                            &mut expanded,
                            &resolution,
                            &candidate,
                        );
                    }
                    Err(error) => last_error = error,
                }
            }
        }
        if attempt + 1 < LIBRARY_PDF_AUTO_ATTEMPTS {
            tokio::time::sleep(LIBRARY_PDF_RETRY_DELAY).await;
        }
    }

    if !any_attempt && last_error.is_empty() {
        last_error = "开放获取 PDF 下载失败".to_owned();
    }
    Err(if last_error.is_empty() {
        "开放获取 PDF 下载失败".to_owned()
    } else {
        last_error
    })
}

#[tauri::command]
pub async fn library_get_page(
    service: State<'_, Arc<PdfService>>,
    query: Option<String>,
    collection_id: Option<String>,
    tag_id: Option<String>,
    sort: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<LibraryPageResponse, String> {
    let query = query.unwrap_or_default();
    let query = query.trim();
    if query.chars().count() > 500 {
        return Err("搜索内容过长".to_owned());
    }
    let collection_id = clean_optional_id(collection_id, "分组 ID")?;
    let tag_id = clean_optional_id(tag_id, "标签 ID")?;
    let page = page.unwrap_or(1);
    let page_size = page_size.unwrap_or(20);
    if page < 1 || !(1..=100).contains(&page_size) {
        return Err("分页参数无效".to_owned());
    }
    let library_page = service
        .storage()
        .library_page(
            query,
            collection_id.as_deref(),
            tag_id.as_deref(),
            sort.as_deref().unwrap_or("added"),
            page as usize,
            page_size as usize,
        )
        .await
        .map_err(|error| error.to_string())?;
    let ids: BTreeSet<&str> = library_page
        .items
        .iter()
        .map(|item| item.paper.id.as_str())
        .collect();
    let local_pdfs = service
        .local_pdfs_state()
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|(id, _)| ids.contains(id.as_str()))
        .collect();
    Ok(LibraryPageResponse {
        ok: true,
        page: library_page,
        local_pdfs,
    })
}

#[tauri::command]
pub async fn library_create_collection(
    storage: State<'_, dailypaper_storage::Storage>,
    name: String,
) -> Result<LibraryCollectionResponse, String> {
    let collection = storage
        .create_library_collection(&name)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryCollectionResponse {
        ok: true,
        collection,
    })
}

#[tauri::command]
pub async fn library_rename_collection(
    storage: State<'_, dailypaper_storage::Storage>,
    collection_id: String,
    name: String,
) -> Result<LibraryCollectionResponse, String> {
    let collection_id = clean_library_id(&collection_id, "分组 ID")?;
    let collection = storage
        .rename_library_collection(&collection_id, &name)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryCollectionResponse {
        ok: true,
        collection,
    })
}

#[tauri::command]
pub async fn library_set_collection_icon(
    storage: State<'_, dailypaper_storage::Storage>,
    collection_id: String,
    icon: String,
) -> Result<LibraryCollectionResponse, String> {
    let collection_id = clean_library_id(&collection_id, "分组 ID")?;
    let collection = storage
        .set_library_collection_icon(&collection_id, &icon)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryCollectionResponse {
        ok: true,
        collection,
    })
}

#[tauri::command]
pub async fn library_delete_collection(
    storage: State<'_, dailypaper_storage::Storage>,
    collection_id: String,
) -> Result<LibraryOkResponse, String> {
    let collection_id = clean_library_id(&collection_id, "分组 ID")?;
    storage
        .delete_library_collection(&collection_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryOkResponse { ok: true })
}

#[tauri::command]
pub async fn library_set_paper_collections(
    storage: State<'_, dailypaper_storage::Storage>,
    paper_id: String,
    collection_ids: Vec<String>,
) -> Result<LibraryPaperRelationsResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let cleaned: Vec<String> = collection_ids
        .iter()
        .map(|id| clean_library_id(id, "分组 ID"))
        .collect::<Result<Vec<_>, _>>()?;
    let assigned = storage
        .set_library_paper_collections(&paper_id, &cleaned)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryPaperRelationsResponse {
        ok: true,
        paper_id,
        collection_ids: Some(assigned),
        tags: None,
    })
}

#[tauri::command]
pub async fn library_set_paper_tags(
    storage: State<'_, dailypaper_storage::Storage>,
    paper_id: String,
    tags: Vec<String>,
) -> Result<LibraryPaperRelationsResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    if tags.len() > 200 {
        return Err("标签数量过多".to_owned());
    }
    let assigned = storage
        .set_library_paper_tags(&paper_id, &tags)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryPaperRelationsResponse {
        ok: true,
        paper_id,
        collection_ids: None,
        tags: Some(assigned),
    })
}

#[tauri::command]
pub async fn library_delete_tag(
    storage: State<'_, dailypaper_storage::Storage>,
    tag_id: String,
) -> Result<LibraryOkResponse, String> {
    let tag_id = clean_library_id(&tag_id, "标签 ID")?;
    storage
        .delete_library_tag(&tag_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryOkResponse { ok: true })
}

#[tauri::command]
pub async fn library_rename_tag(
    storage: State<'_, dailypaper_storage::Storage>,
    tag_id: String,
    name: String,
) -> Result<LibraryTagResponse, String> {
    let tag_id = clean_library_id(&tag_id, "标签 ID")?;
    let tag = storage
        .rename_library_tag(&tag_id, &name)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryTagResponse { ok: true, tag })
}

#[tauri::command]
pub async fn library_delete_paper(
    storage: State<'_, dailypaper_storage::Storage>,
    paper_id: String,
) -> Result<LibraryOkResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    storage
        .delete_library_paper(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryOkResponse { ok: true })
}

#[tauri::command]
pub async fn library_restore_paper(
    storage: State<'_, dailypaper_storage::Storage>,
    paper_id: String,
) -> Result<LibraryOkResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    storage
        .restore_library_paper(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryOkResponse { ok: true })
}

#[doc(hidden)]
pub async fn purge_library_paper_with_service(
    service: &PdfService,
    paper_id: &str,
) -> Result<(), String> {
    let file_names = service
        .storage()
        .purge_library_paper(paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let dir = library_pdf_dir(service);
    for file_name in file_names {
        if let Ok(path) = resolve_pdf_path(&dir, &file_name) {
            let _ = fs::remove_file(path).await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn library_purge_paper(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<LibraryOkResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    purge_library_paper_with_service(service.inner().as_ref(), &paper_id).await?;
    Ok(LibraryOkResponse { ok: true })
}

#[tauri::command]
pub async fn library_get_trash(
    storage: State<'_, dailypaper_storage::Storage>,
) -> Result<LibraryTrashResponse, String> {
    let items = storage
        .library_trash()
        .await
        .map_err(|error| error.to_string())?;
    Ok(LibraryTrashResponse { ok: true, items })
}

#[tauri::command]
pub async fn library_refresh_metadata(
    storage: State<'_, dailypaper_storage::Storage>,
    paper_id: String,
) -> Result<LibraryRefreshMetadataResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    refresh_library_paper_metadata_with_lookup(
        storage.inner(),
        &paper_id,
        |doi| async move { lookup_metadata_by_doi(&doi).await },
        |query| async move { lookup_metadata_by_query(&query).await },
    )
    .await
}

async fn resolve_or_use_metadata(
    original_name: &str,
    pdf_meta: Option<&PdfFileMetadata>,
    provided: Option<LibraryPaperMetadata>,
    matched: Option<bool>,
) -> (LibraryPaperMetadata, bool) {
    if let Some(metadata) = provided
        && !metadata.title.trim().is_empty()
    {
        return (metadata, matched.unwrap_or(true));
    }
    resolve_pdf_metadata(original_name, pdf_meta).await
}

enum ParsedImportDecision {
    New,
    AddToPaper(String),
    ReplaceAttachment(String, String),
}

fn parse_import_decision(
    decision: Option<LibraryPdfImportDecision>,
) -> Result<Option<ParsedImportDecision>, String> {
    let Some(decision) = decision else {
        return Ok(None);
    };
    match decision.action.trim() {
        "new" => Ok(Some(ParsedImportDecision::New)),
        "addToPaper" => {
            let paper_id = clean_paper_id(
                decision
                    .paper_id
                    .as_deref()
                    .ok_or_else(|| "缺少目标论文 ID".to_owned())?,
            )?;
            Ok(Some(ParsedImportDecision::AddToPaper(paper_id)))
        }
        "replaceAttachment" => {
            let paper_id = clean_paper_id(
                decision
                    .paper_id
                    .as_deref()
                    .ok_or_else(|| "缺少目标论文 ID".to_owned())?,
            )?;
            let attachment_id = clean_library_id(
                decision
                    .attachment_id
                    .as_deref()
                    .ok_or_else(|| "缺少要替换的 PDF 附件 ID".to_owned())?,
                "附件 ID",
            )?;
            Ok(Some(ParsedImportDecision::ReplaceAttachment(
                paper_id,
                attachment_id,
            )))
        }
        _ => Err("未知的 PDF 导入处理方式".to_owned()),
    }
}

async fn remove_attachment_file_and_record(
    service: &PdfService,
    attachment_id: &str,
) -> Result<(), String> {
    let Some(file) = service
        .storage()
        .remove_library_attachment(attachment_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("PDF 附件不存在".to_owned());
    };
    let dir = library_pdf_dir(service);
    if let Ok(path) = resolve_pdf_path(&dir, &file.file_name) {
        let _ = fs::remove_file(path).await;
    }
    Ok(())
}

#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub async fn import_library_pdf_with_service(
    service: &PdfService,
    file_path: String,
    paper_id: Option<String>,
    collection_id: Option<String>,
    decision: Option<LibraryPdfImportDecision>,
    metadata: Option<LibraryPaperMetadata>,
    metadata_matched: Option<bool>,
) -> Result<LibraryPdfImportResponse, String> {
    let collection_id = clean_optional_id(collection_id, "分组 ID")?;
    let target_paper_id = paper_id.as_deref().map(clean_paper_id).transpose()?;
    let parsed_decision = parse_import_decision(decision)?;
    let path = validate_pdf_file(&file_path).await?;
    let original_name = original_file_name(&path);
    let pdf_meta = extract_pdf_file_metadata(&path).await;
    let page_count = pdf_meta.as_ref().map(|meta| meta.page_count as i64);

    // Legacy/direct path: adding a PDF to an explicitly chosen paper. No duplicate
    // detection or metadata update is performed.
    if parsed_decision.is_none()
        && let Some(existing_id) = target_paper_id
    {
        service
            .storage()
            .paper_pdf_info(&existing_id)
            .await
            .map_err(|error| error.to_string())?;
        let attachment =
            store_uploaded_pdf(service, &existing_id, &path, &original_name, page_count).await?;
        if let Some(collection_id) = collection_id.as_deref() {
            service
                .storage()
                .add_library_paper_to_collection(&existing_id, collection_id)
                .await
                .map_err(|error| error.to_string())?;
        }
        spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
        return Ok(LibraryPdfImportResponse {
            ok: true,
            paper_id: existing_id,
            created: false,
            metadata_matched: false,
            attachment: Some(attachment),
            needs_confirmation: false,
            metadata: None,
            duplicate_candidates: Vec::new(),
            replaced_attachment_id: None,
        });
    }

    match parsed_decision {
        None => {
            let (resolved, matched) = resolve_or_use_metadata(
                &original_name,
                pdf_meta.as_ref(),
                metadata,
                metadata_matched,
            )
            .await;
            let candidates = service
                .storage()
                .find_library_duplicates(&resolved)
                .await
                .map_err(|error| error.to_string())?;
            if !candidates.is_empty() {
                return Ok(LibraryPdfImportResponse {
                    ok: true,
                    paper_id: String::new(),
                    created: false,
                    metadata_matched: matched,
                    attachment: None,
                    needs_confirmation: true,
                    metadata: Some(resolved),
                    duplicate_candidates: candidates,
                    replaced_attachment_id: None,
                });
            }
            let source_id = resolved.doi.clone();
            let upsert = service
                .storage()
                .upsert_library_paper(LibraryPaperInput {
                    metadata: resolved.clone(),
                    source: "pdf".to_owned(),
                    source_id,
                    source_url: String::new(),
                })
                .await
                .map_err(|error| error.to_string())?;
            let attachment =
                store_uploaded_pdf(service, &upsert.paper.id, &path, &original_name, page_count)
                    .await?;
            if let Some(collection_id) = collection_id.as_deref() {
                service
                    .storage()
                    .add_library_paper_to_collection(&upsert.paper.id, collection_id)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
            Ok(LibraryPdfImportResponse {
                ok: true,
                paper_id: upsert.paper.id,
                created: upsert.created,
                metadata_matched: matched,
                attachment: Some(attachment),
                needs_confirmation: false,
                metadata: Some(resolved),
                duplicate_candidates: Vec::new(),
                replaced_attachment_id: None,
            })
        }
        Some(ParsedImportDecision::New) => {
            let (resolved, matched) = resolve_or_use_metadata(
                &original_name,
                pdf_meta.as_ref(),
                metadata,
                metadata_matched,
            )
            .await;
            let source_id = resolved.doi.clone();
            let upsert = service
                .storage()
                .upsert_library_paper_with_options(
                    LibraryPaperInput {
                        metadata: resolved.clone(),
                        source: "pdf".to_owned(),
                        source_id,
                        source_url: String::new(),
                    },
                    true,
                )
                .await
                .map_err(|error| error.to_string())?;
            let attachment =
                store_uploaded_pdf(service, &upsert.paper.id, &path, &original_name, page_count)
                    .await?;
            if let Some(collection_id) = collection_id.as_deref() {
                service
                    .storage()
                    .add_library_paper_to_collection(&upsert.paper.id, collection_id)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
            Ok(LibraryPdfImportResponse {
                ok: true,
                paper_id: upsert.paper.id,
                created: true,
                metadata_matched: matched,
                attachment: Some(attachment),
                needs_confirmation: false,
                metadata: Some(resolved),
                duplicate_candidates: Vec::new(),
                replaced_attachment_id: None,
            })
        }
        Some(ParsedImportDecision::AddToPaper(target_id)) => {
            service
                .storage()
                .paper_pdf_info(&target_id)
                .await
                .map_err(|error| error.to_string())?;
            let attachment =
                store_uploaded_pdf(service, &target_id, &path, &original_name, page_count).await?;
            if let Some(collection_id) = collection_id.as_deref() {
                service
                    .storage()
                    .add_library_paper_to_collection(&target_id, collection_id)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
            Ok(LibraryPdfImportResponse {
                ok: true,
                paper_id: target_id,
                created: false,
                metadata_matched: metadata_matched.unwrap_or(false),
                attachment: Some(attachment),
                needs_confirmation: false,
                metadata,
                duplicate_candidates: Vec::new(),
                replaced_attachment_id: None,
            })
        }
        Some(ParsedImportDecision::ReplaceAttachment(target_id, old_attachment_id)) => {
            service
                .storage()
                .paper_pdf_info(&target_id)
                .await
                .map_err(|error| error.to_string())?;
            let old_file = service
                .storage()
                .library_attachment_file(&old_attachment_id)
                .await
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "要替换的 PDF 附件不存在".to_owned())?;
            if old_file.attachment.paper_id != target_id {
                return Err("要替换的 PDF 附件不属于该论文".to_owned());
            }
            let (resolved, matched) = resolve_or_use_metadata(
                &original_name,
                pdf_meta.as_ref(),
                metadata,
                metadata_matched,
            )
            .await;
            let attachment =
                store_uploaded_pdf(service, &target_id, &path, &original_name, page_count).await?;
            let update_result = service
                .storage()
                .update_library_paper_metadata(
                    &target_id,
                    LibraryPaperInput {
                        metadata: resolved.clone(),
                        source: "pdf".to_owned(),
                        source_id: resolved.doi.clone(),
                        source_url: String::new(),
                    },
                )
                .await;
            if let Err(error) = update_result {
                let _ = remove_attachment_file_and_record(service, &attachment.id).await;
                return Err(error.to_string());
            }
            let old_id = old_file.attachment.id.clone();
            let old_path = resolve_pdf_path(&library_pdf_dir(service), &old_file.file_name).ok();
            if let Err(error) = service.storage().remove_library_attachment(&old_id).await {
                let _ = remove_attachment_file_and_record(service, &attachment.id).await;
                return Err(error.to_string());
            }
            if let Some(old_path) = old_path {
                let _ = fs::remove_file(old_path).await;
            }
            if let Some(collection_id) = collection_id.as_deref() {
                service
                    .storage()
                    .add_library_paper_to_collection(&target_id, collection_id)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            spawn_pdf_index_for_attachment_detached(service, attachment.id.clone());
            Ok(LibraryPdfImportResponse {
                ok: true,
                paper_id: target_id,
                created: false,
                metadata_matched: matched,
                attachment: Some(attachment),
                needs_confirmation: false,
                metadata: Some(resolved),
                duplicate_candidates: Vec::new(),
                replaced_attachment_id: Some(old_id),
            })
        }
    }
}

/// Import a PDF and then refresh the resulting Library paper from Crossref.
/// Lookups are injected so tests can verify the automatic refresh offline.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub async fn import_library_pdf_with_service_and_lookup<D, DFut, Q, QFut>(
    service: &PdfService,
    file_path: String,
    paper_id: Option<String>,
    collection_id: Option<String>,
    decision: Option<LibraryPdfImportDecision>,
    metadata: Option<LibraryPaperMetadata>,
    metadata_matched: Option<bool>,
    lookup_doi: D,
    lookup_query: Q,
) -> Result<LibraryPdfImportResponse, String>
where
    D: FnOnce(String) -> DFut,
    DFut: std::future::Future<Output = MetadataLookup>,
    Q: FnOnce(String) -> QFut,
    QFut: std::future::Future<Output = MetadataLookup>,
{
    // Without caller-supplied metadata the import path already resolves from
    // Crossref (for new/replaced papers); only additions to an existing paper
    // and provided-metadata flows need the post-import refresh.
    let should_refresh = metadata.is_some()
        || paper_id.is_some()
        || decision
            .as_ref()
            .is_some_and(|value| value.action.trim() == "addToPaper");
    let response = import_library_pdf_with_service(
        service,
        file_path,
        paper_id,
        collection_id,
        decision,
        metadata,
        metadata_matched,
    )
    .await?;
    if should_refresh && !response.needs_confirmation && !response.paper_id.is_empty() {
        let _ = refresh_library_paper_metadata_with_lookup(
            service.storage(),
            &response.paper_id,
            lookup_doi,
            lookup_query,
        )
        .await;
    }
    Ok(response)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn library_import_pdf(
    service: State<'_, Arc<PdfService>>,
    file_path: String,
    paper_id: Option<String>,
    collection_id: Option<String>,
    decision: Option<LibraryPdfImportDecision>,
    metadata: Option<LibraryPaperMetadata>,
    metadata_matched: Option<bool>,
) -> Result<LibraryPdfImportResponse, String> {
    import_library_pdf_with_service_and_lookup(
        service.inner().as_ref(),
        file_path,
        paper_id,
        collection_id,
        decision,
        metadata,
        metadata_matched,
        |doi| async move { lookup_metadata_by_doi(&doi).await },
        |query| async move { lookup_metadata_by_query(&query).await },
    )
    .await
}

/// Add a paper by DOI and force-refresh all Library fields from the resolved
/// Crossref metadata. Lookup is injected for offline tests.
#[doc(hidden)]
pub async fn library_add_by_doi_with_service_and_lookup<D, DFut, O, OFut>(
    service: &PdfService,
    doi: String,
    auto_download_pdf: Option<bool>,
    lookup_doi: D,
    lookup_oa: O,
) -> Result<LibraryDoiResponse, String>
where
    D: FnOnce(String) -> DFut,
    DFut: std::future::Future<Output = MetadataLookup>,
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    let normalized = normalize_library_doi(&doi).map_err(|error| error.to_string())?;
    if normalized.is_empty() {
        return Err("请填写 DOI".to_owned());
    }
    let lookup = lookup_doi(normalized.clone()).await;
    if !lookup.ok {
        return Err(lookup.error.unwrap_or_else(|| "元信息查询失败".to_owned()));
    }
    let Some(mut metadata) = lookup.metadata else {
        return Err("未找到该 DOI 的文献元数据".to_owned());
    };
    if metadata.doi.trim().is_empty() {
        metadata.doi = normalized.clone();
    }
    let title = metadata.title.clone();
    let upsert = service
        .storage()
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata.clone(),
            source: "crossref".to_owned(),
            source_id: normalized.clone(),
            source_url: format!("https://api.crossref.org/works/{normalized}"),
        })
        .await
        .map_err(|error| error.to_string())?;
    let paper_id = upsert.paper.id.clone();
    service
        .storage()
        .refresh_library_paper_metadata(&paper_id, metadata)
        .await
        .map_err(|error| error.to_string())?;
    let existing_attachments = service
        .storage()
        .library_attachments_for_paper(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let mut attachment = None;
    let mut download_error = None;
    if auto_download_pdf.unwrap_or(true) && existing_attachments.is_empty() {
        match auto_download_attachment(service, &paper_id, &normalized, &title, lookup_oa).await {
            Ok(downloaded) => attachment = Some(downloaded),
            Err(error) => download_error = Some(error),
        }
    }
    Ok(LibraryDoiResponse {
        ok: true,
        paper_id,
        created: upsert.created,
        attachment,
        download_error,
    })
}

#[tauri::command]
pub async fn library_add_by_doi(
    service: State<'_, Arc<PdfService>>,
    doi: String,
    auto_download_pdf: Option<bool>,
) -> Result<LibraryDoiResponse, String> {
    library_add_by_doi_with_service_and_lookup(
        service.inner().as_ref(),
        doi,
        auto_download_pdf,
        |doi| async move { lookup_metadata_by_doi(&doi).await },
        |doi| async move { lookup_open_access(&doi).await },
    )
    .await
}

/// Send an existing paper to Library and refresh its fields from Crossref.
/// Lookups are injected so tests can verify the automatic refresh offline.
#[doc(hidden)]
pub async fn library_send_paper_with_service_and_lookup<D, DFut, Q, QFut, O, OFut>(
    service: &PdfService,
    paper_id: String,
    collection_id: Option<String>,
    lookup_doi: D,
    lookup_query: Q,
    lookup_oa: O,
) -> Result<LibrarySendResponse, String>
where
    D: FnOnce(String) -> DFut,
    DFut: std::future::Future<Output = MetadataLookup>,
    Q: FnOnce(String) -> QFut,
    QFut: std::future::Future<Output = MetadataLookup>,
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    let mut response = send_paper_to_library(service, paper_id, collection_id).await?;
    let _ = refresh_library_paper_metadata_with_lookup(
        service.storage(),
        &response.paper_id,
        lookup_doi,
        lookup_query,
    )
    .await;
    if response.attachment.is_none() {
        let existing_attachments = service
            .storage()
            .library_attachments_for_paper(&response.paper_id)
            .await
            .map_err(|error| error.to_string())?;
        if existing_attachments.is_empty()
            && let Ok(info) = service.storage().paper_pdf_info(&response.paper_id).await
            && !info.doi.trim().is_empty()
        {
            match auto_download_attachment(
                service,
                &response.paper_id,
                info.doi.trim(),
                &info.title,
                lookup_oa,
            )
            .await
            {
                Ok(downloaded) => {
                    response.attachment = Some(downloaded);
                    response.attachment_error = None;
                }
                Err(error) => {
                    response.attachment_error = Some(match response.attachment_error {
                        Some(previous) if !previous.is_empty() && previous != error => {
                            format!("{previous}；{error}")
                        }
                        _ => error,
                    });
                }
            }
        }
    }
    Ok(response)
}

#[tauri::command]
pub async fn library_send_paper(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    collection_id: Option<String>,
) -> Result<LibrarySendResponse, String> {
    library_send_paper_with_service_and_lookup(
        service.inner().as_ref(),
        paper_id,
        collection_id,
        |doi| async move { lookup_metadata_by_doi(&doi).await },
        |query| async move { lookup_metadata_by_query(&query).await },
        |doi| async move { lookup_open_access(&doi).await },
    )
    .await
}

/// Try downloading a PDF attachment for an active Library paper that has no
/// attachment yet. Lookup is injected so offline tests can exercise the chain.
#[doc(hidden)]
pub async fn library_download_pdf_with_service_and_lookup<O, OFut>(
    service: &PdfService,
    paper_id: String,
    lookup_oa: O,
) -> Result<LibraryPdfDownloadResponse, String>
where
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    library_download_pdf_source_with_service_and_lookup(service, paper_id, None, lookup_oa).await
}

/// Download either the automatic best source or a specific PDF source chosen
/// by the user from the Library details panel. Choosing a source is allowed
/// even when the paper already has attachments, and adds the new PDF as an
/// additional attachment.
#[doc(hidden)]
pub async fn library_download_pdf_source_with_service_and_lookup<O, OFut>(
    service: &PdfService,
    paper_id: String,
    source_url: Option<String>,
    lookup_oa: O,
) -> Result<LibraryPdfDownloadResponse, String>
where
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    let paper_id = clean_paper_id(&paper_id)?;
    let target = service
        .storage()
        .library_refresh_target(&paper_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "论文不在文献库中".to_owned())?;
    let requested_source = source_url
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if requested_source.is_none() {
        let attachments = service
            .storage()
            .library_attachments_for_paper(&paper_id)
            .await
            .map_err(|error| error.to_string())?;
        if !attachments.is_empty() {
            return Err("该论文已有 PDF 附件".to_owned());
        }
    }
    let attachment = auto_download_attachment_with_source(
        service,
        &paper_id,
        target.doi.trim(),
        &target.title,
        requested_source.as_deref(),
        lookup_oa,
    )
    .await?;
    Ok(LibraryPdfDownloadResponse {
        ok: true,
        paper_id,
        attachment,
    })
}

#[tauri::command]
pub async fn library_download_pdf(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    source_url: Option<String>,
) -> Result<LibraryPdfDownloadResponse, String> {
    library_download_pdf_source_with_service_and_lookup(
        service.inner().as_ref(),
        paper_id,
        source_url,
        |doi| async move { lookup_open_access(&doi).await },
    )
    .await
}

#[doc(hidden)]
pub async fn library_pdf_sources_with_service_and_lookup<O, OFut>(
    service: &PdfService,
    paper_id: String,
    lookup_oa: O,
) -> Result<LibraryPdfSourcesResponse, String>
where
    O: FnOnce(String) -> OFut,
    OFut: std::future::Future<Output = OpenAccessLookup>,
{
    let paper_id = clean_paper_id(&paper_id)?;
    let target = service
        .storage()
        .library_refresh_target(&paper_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "论文不在文献库中".to_owned())?;
    let info = service
        .storage()
        .paper_pdf_info(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let sources = service
        .storage()
        .paper_sources(&paper_id)
        .await
        .unwrap_or_default();
    let trimmed_doi = target.doi.trim();
    let oa = if trimmed_doi.is_empty() || trimmed_doi.starts_with("local:") {
        OpenAccessLookup::default()
    } else {
        lookup_oa(trimmed_doi.to_owned()).await
    };
    let candidates = collect_pdf_candidates(&info, &sources, &oa);
    let has_candidates = !candidates.is_empty();
    let sources = candidates.iter().map(library_pdf_source).collect();
    Ok(LibraryPdfSourcesResponse {
        ok: true,
        paper_id,
        sources,
        error: if has_candidates { None } else { oa.error },
    })
}

#[tauri::command]
pub async fn library_pdf_sources(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<LibraryPdfSourcesResponse, String> {
    library_pdf_sources_with_service_and_lookup(
        service.inner().as_ref(),
        paper_id,
        |doi| async move { lookup_open_access(&doi).await },
    )
    .await
}

async fn send_paper_to_library(
    service: &PdfService,
    paper_id: String,
    collection_id: Option<String>,
) -> Result<LibrarySendResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let collection_id = clean_optional_id(collection_id, "分组 ID")?;
    let info = service
        .storage()
        .paper_pdf_info(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    if let Some(collection_id) = collection_id.as_deref() {
        service
            .storage()
            .add_library_paper_to_collection(&paper_id, collection_id)
            .await
            .map_err(|error| error.to_string())?;
    } else {
        service
            .storage()
            .add_library_paper(&paper_id)
            .await
            .map_err(|error| error.to_string())?;
    }
    let existing_attachments = service
        .storage()
        .library_attachments_for_paper(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let mut attachment = None;
    let mut attachment_error = None;
    if existing_attachments.is_empty() {
        match service.local_pdf_for(&paper_id).await {
            Ok(Some(record)) => match service.verified_local_pdf_path(&paper_id).await {
                Ok(path) => {
                    let page_count = extract_pdf_file_metadata(&path)
                        .await
                        .map(|meta| meta.page_count as i64);
                    match store_existing_local_pdf(
                        service,
                        &paper_id,
                        &path,
                        &info.title,
                        &record.source_url,
                        page_count,
                    )
                    .await
                    {
                        Ok(stored) => {
                            spawn_pdf_index_for_attachment_detached(service, stored.id.clone());
                            attachment = Some(stored);
                        }
                        Err(error) => attachment_error = Some(error),
                    }
                }
                Err(error) => attachment_error = Some(error.to_string()),
            },
            Ok(None) => {}
            Err(error) => attachment_error = Some(error.to_string()),
        }
    }
    Ok(LibrarySendResponse {
        ok: true,
        paper_id,
        collection_id,
        attachment,
        attachment_error,
    })
}

#[tauri::command]
pub async fn library_read_attachment(
    service: State<'_, Arc<PdfService>>,
    attachment_id: String,
) -> Result<tauri::ipc::Response, String> {
    let attachment_id = clean_library_id(&attachment_id, "附件 ID")?;
    let file = service
        .storage()
        .library_attachment_file(&attachment_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "PDF 附件不存在".to_owned())?;
    let dir = library_pdf_dir(&service);
    let path = resolve_pdf_path(&dir, &file.file_name).map_err(|error| error.message)?;
    let mut handle = File::open(&path)
        .await
        .map_err(|_| "PDF 附件文件不存在".to_owned())?;
    let mut header = [0u8; 5];
    handle
        .read_exact(&mut header)
        .await
        .map_err(|_| "PDF 附件无法读取".to_owned())?;
    if !validate_pdf_header(&header) {
        return Err("PDF 附件无效".to_owned());
    }
    drop(handle);
    let bytes = fs::read(&path)
        .await
        .map_err(|_| "PDF 附件无法读取".to_owned())?;
    spawn_pdf_index_for_attachment(service.inner(), attachment_id);
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn library_attachment_metadata(
    service: State<'_, Arc<PdfService>>,
    attachment_id: String,
) -> Result<PdfMetadataResponse, String> {
    let attachment_id = clean_library_id(&attachment_id, "附件 ID")?;
    let file = service
        .storage()
        .library_attachment_file(&attachment_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "PDF 附件不存在".to_owned())?;
    let dir = library_pdf_dir(&service);
    let path = resolve_pdf_path(&dir, &file.file_name).map_err(|error| error.message)?;
    let metadata = extract_pdf_file_metadata(&path)
        .await
        .ok_or_else(|| "无法解析 PDF 元信息".to_owned())?;
    let file_size = fs::metadata(&path)
        .await
        .map(|meta| meta.len())
        .unwrap_or(metadata.file_size);
    Ok(PdfMetadataResponse {
        ok: true,
        paper_id: file.attachment.paper_id,
        file_name: file.attachment.display_name,
        file_size,
        page_count: metadata.page_count,
        title: metadata.title,
        author: metadata.author,
        subject: metadata.subject,
        keywords: metadata.keywords,
        creator: metadata.creator,
        producer: metadata.producer,
        creation_date: metadata.creation_date,
        modification_date: metadata.modification_date,
    })
}

#[tauri::command]
pub async fn library_delete_attachment(
    service: State<'_, Arc<PdfService>>,
    attachment_id: String,
) -> Result<LibraryOkResponse, String> {
    let attachment_id = clean_library_id(&attachment_id, "附件 ID")?;
    let Some(file) = service
        .storage()
        .remove_library_attachment(&attachment_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("PDF 附件不存在".to_owned());
    };
    let dir = library_pdf_dir(&service);
    if let Ok(path) = resolve_pdf_path(&dir, &file.file_name) {
        let _ = fs::remove_file(path).await;
    }
    Ok(LibraryOkResponse { ok: true })
}
