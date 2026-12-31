use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use dailypaper_paths::{set_private_directory_permissions, set_private_file_permissions};
use dailypaper_pdf::{
    OpenAccessEndpoints, OpenAccessLookup, PdfImageRef, PdfIndexManifest, PdfIndexStore,
    PdfPageDocument, PdfService, PdfSourceCandidate, collect_auto_pdf_candidates,
    download_pdf_with_policy_and_referrer, lookup_metadata_by_doi, lookup_metadata_by_query,
    lookup_open_access_with_endpoints, resolve_landing_page,
};
use dailypaper_storage::{
    LibraryDuplicateCandidate, LibraryPaperMetadata, LibraryReference, PaperLink, PaperPdfInfo,
    PaperSourceRecord, Storage, normalize_dedup_doi, normalize_title_key,
};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::{
    error::AgentError,
    protocol::AgentRunContext,
    util::{safe_component, sha1_hex, unique_id, utc_now_rfc3339},
};

#[derive(Clone, Debug)]
pub struct IndexedPdf {
    pub source_id: String,
    pub pdf_sha1: String,
    pub manifest: PdfIndexManifest,
    pub index_store: PdfIndexStore,
    pub paper_id: Option<String>,
    pub attachment_id: Option<String>,
    pub title: Option<String>,
    pub doi: Option<String>,
    pub in_library: bool,
    pub cached: bool,
}

impl IndexedPdf {
    pub fn page_count(&self) -> usize {
        self.manifest.page_count
    }

    pub fn page_document(&self, page_index: usize) -> Result<PdfPageDocument, AgentError> {
        Ok(self
            .index_store
            .load_page(&self.source_id, &self.pdf_sha1, page_index)?)
    }

    pub fn check_page(&self, page_index: usize) -> Result<(), AgentError> {
        if page_index >= self.page_count() {
            return Err(AgentError::validation(format!(
                "页码超出范围：第 {} 页（共 {} 页）",
                page_index + 1,
                self.page_count()
            )));
        }
        Ok(())
    }

    pub async fn image_bytes(&self, image: &PdfImageRef) -> Result<Vec<u8>, AgentError> {
        let path = self
            .index_store
            .asset_path(&self.source_id, &self.pdf_sha1, &image.path)?;
        tokio::fs::read(path).await.map_err(AgentError::Io)
    }

    pub fn display_title(&self) -> String {
        self.title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| {
                if let Some(attachment_id) = &self.attachment_id {
                    format!("PDF 附件 {attachment_id}")
                } else {
                    "当前论文".to_owned()
                }
            })
    }
}

fn clean_optional_id(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn validate_id(value: &str, label: &str) -> Result<String, AgentError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return Err(AgentError::validation(format!("{label}无效")));
    }
    Ok(trimmed.to_owned())
}

pub(crate) async fn index_attachment(
    pdf: &PdfService,
    storage: &Storage,
    attachment_id: &str,
    expected_paper_id: Option<&str>,
) -> Result<IndexedPdf, AgentError> {
    let attachment_id = validate_id(attachment_id, "PDF 附件 ID")?;
    let file = storage
        .library_attachment_file(&attachment_id)
        .await?
        .ok_or_else(|| AgentError::not_found("PDF 附件不存在"))?;
    if let Some(expected) = expected_paper_id
        && !expected.trim().is_empty()
        && file.attachment.paper_id != expected.trim()
    {
        return Err(AgentError::validation("PDF 附件不属于当前论文"));
    }
    let manifest = pdf.ensure_index_for_attachment(&attachment_id).await?;
    let source_id = format!("attachment:{attachment_id}");
    let in_library = storage
        .library_refresh_target(&file.attachment.paper_id)
        .await?
        .is_some();
    Ok(IndexedPdf {
        source_id,
        pdf_sha1: manifest.pdf_sha1.clone(),
        manifest,
        index_store: pdf.index_store(),
        paper_id: Some(file.attachment.paper_id),
        attachment_id: Some(attachment_id),
        title: Some(file.attachment.display_name),
        doi: None,
        in_library,
        cached: true,
    })
}

pub async fn resolve_active_pdf(
    pdf: &PdfService,
    storage: &Storage,
    context: &AgentRunContext,
) -> Result<IndexedPdf, AgentError> {
    let attachment_id = clean_optional_id(context.attachment_id.as_deref());
    let paper_id = clean_optional_id(context.paper_id.as_deref());
    if attachment_id.is_none() && paper_id.is_none() {
        return Err(AgentError::validation(
            "缺少论文或 PDF 上下文，无法打开阅读 Agent",
        ));
    }

    if let Some(attachment_id) = attachment_id {
        return index_attachment(pdf, storage, &attachment_id, paper_id.as_deref()).await;
    }

    let paper_id = paper_id.expect("paper id checked above");
    let paper_id = validate_id(&paper_id, "论文 ID")?;
    let paper_error = match pdf.ensure_index_for_paper(&paper_id).await {
        Ok(manifest) => {
            let info = storage.paper_pdf_info(&paper_id).await.ok();
            let in_library = storage.library_refresh_target(&paper_id).await?.is_some();
            return Ok(IndexedPdf {
                source_id: paper_id.clone(),
                pdf_sha1: manifest.pdf_sha1.clone(),
                manifest,
                index_store: pdf.index_store(),
                paper_id: Some(paper_id),
                attachment_id: None,
                title: info.as_ref().map(|item| item.title.clone()),
                doi: info.map(|item| item.doi),
                in_library,
                cached: true,
            });
        }
        Err(error) => AgentError::Pdf(error),
    };

    let attachments = storage.library_attachments_for_paper(&paper_id).await?;
    let mut attachment_error: Option<AgentError> = None;
    for attachment in &attachments {
        match index_attachment(pdf, storage, &attachment.id, Some(&paper_id)).await {
            Ok(indexed) => return Ok(indexed),
            Err(error) => {
                let replace = match attachment_error.as_ref() {
                    None => true,
                    Some(current) => error_rank(&error) > error_rank(current),
                };
                if replace {
                    attachment_error = Some(error);
                }
            }
        }
    }
    match attachment_error {
        Some(error) if error_rank(&error) > error_rank(&paper_error) => Err(error),
        _ => Err(paper_error),
    }
}

fn error_rank(error: &AgentError) -> u8 {
    match error {
        AgentError::NotFound(_) => 0,
        AgentError::Pdf(dailypaper_pdf::PdfServiceError::NotFound(_)) => 0,
        _ => 1,
    }
}

pub async fn paper_references(
    storage: &Storage,
    paper_id: Option<&str>,
) -> Result<Vec<LibraryReference>, AgentError> {
    let Some(paper_id) = paper_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(Vec::new());
    };
    let sources = storage.paper_sources(paper_id).await?;
    let mut references = Vec::new();
    let mut seen = HashSet::new();
    for source in &sources {
        let Some(values) = source
            .extra
            .get("references")
            .and_then(serde_json::Value::as_array)
        else {
            continue;
        };
        for value in values {
            let Ok(reference) = serde_json::from_value::<LibraryReference>(value.clone()) else {
                continue;
            };
            if reference.display_text().trim().is_empty() {
                continue;
            }
            let key = if !normalize_dedup_doi(&reference.doi).is_empty() {
                format!("doi:{}", normalize_dedup_doi(&reference.doi))
            } else {
                format!("title:{}", normalize_title_key(&reference.title))
            };
            if key == "title:" || !seen.insert(key) {
                continue;
            }
            references.push(reference);
        }
    }
    Ok(references)
}

trait LibraryReferenceDisplay {
    fn display_text(&self) -> String;
}

impl LibraryReferenceDisplay for LibraryReference {
    fn display_text(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_owned();
        }
        if !self.unstructured.trim().is_empty() {
            return self.unstructured.trim().to_owned();
        }
        self.doi.trim().to_owned()
    }
}

#[derive(Clone, Debug, Default)]
pub struct CitedPaperQuery {
    pub paper_id: Option<String>,
    pub doi: Option<String>,
    pub title: Option<String>,
    pub query: Option<String>,
}

impl CitedPaperQuery {
    pub fn cache_key(&self) -> String {
        let doi = normalize_dedup_doi(self.doi.as_deref().unwrap_or_default());
        if !doi.is_empty() {
            return format!("doi-{}", &sha1_hex(doi.as_bytes())[..20]);
        }
        let title = normalize_title_key(
            self.title
                .as_deref()
                .or(self.query.as_deref())
                .unwrap_or_default(),
        );
        if !title.is_empty() {
            return format!("title-{}", &sha1_hex(title.as_bytes())[..20]);
        }
        if let Some(paper_id) = self
            .paper_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return format!("paper-{}", safe_component(paper_id, 48));
        }
        "unknown".to_owned()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CitationRecord {
    source_id: String,
    pdf_sha1: String,
    file_name: String,
    title: String,
    doi: String,
    paper_id: Option<String>,
    in_library: bool,
    updated_at: String,
}

#[derive(Clone)]
pub struct CitationCache {
    storage: Arc<Storage>,
    pdf: Arc<PdfService>,
}

impl CitationCache {
    pub fn new(storage: Arc<Storage>, pdf: Arc<PdfService>) -> Self {
        Self { storage, pdf }
    }

    fn root(&self) -> PathBuf {
        let pdf_dir = self.pdf.pdf_dir();
        pdf_dir.parent().unwrap_or(&pdf_dir).join("agent-citations")
    }

    pub async fn open(&self, query: &CitedPaperQuery) -> Result<IndexedPdf, AgentError> {
        if let Some(source_id) = query
            .paper_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && let Ok(indexed) = self.try_index_library_paper(source_id).await
        {
            return Ok(indexed);
        }

        let mut metadata = LibraryPaperMetadata::default();
        if let Some(doi) = query.doi.as_deref().map(normalize_dedup_doi)
            && !doi.is_empty()
        {
            metadata.doi = doi.clone();
            let lookup = lookup_metadata_by_doi(&doi).await;
            if let Some(found) = lookup.metadata {
                metadata = found;
            }
        }
        if metadata.title.trim().is_empty() {
            let lookup_query = query
                .title
                .as_deref()
                .or(query.query.as_deref())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned);
            if let Some(text) = lookup_query {
                if metadata.title.trim().is_empty() {
                    metadata.title = text.clone();
                }
                let lookup = lookup_metadata_by_query(&text).await;
                if let Some(found) = lookup.metadata {
                    metadata = merge_metadata(metadata, found);
                }
            }
        }

        if !metadata.doi.trim().is_empty() || !metadata.title.trim().is_empty() {
            let duplicates = self.storage.find_library_duplicates(&metadata).await?;
            for candidate in duplicates {
                if let Ok(Some(indexed)) = self.try_index_library_candidate(&candidate).await {
                    return Ok(indexed);
                }
            }
        }

        let key = query.cache_key();
        if key == "unknown" {
            return Err(AgentError::validation(
                "缺少可定位被引论文的 DOI、标题或论文 ID",
            ));
        }
        if let Some(indexed) = self.load_cached(&key).await? {
            return Ok(indexed);
        }

        let doi = metadata.doi.trim().to_owned();
        let title = if metadata.title.trim().is_empty() {
            query
                .title
                .clone()
                .or_else(|| query.query.clone())
                .unwrap_or_default()
        } else {
            metadata.title.clone()
        };
        let indexed = self
            .download_and_index(&key, &metadata, &title, &doi)
            .await?;
        self.write_record(&key, &indexed).await?;
        Ok(indexed)
    }

    async fn try_index_library_paper(&self, paper_id: &str) -> Result<IndexedPdf, AgentError> {
        let paper_id = validate_id(paper_id, "论文 ID")?;
        let in_library = self
            .storage
            .library_refresh_target(&paper_id)
            .await?
            .is_some();
        let attachments = self
            .storage
            .library_attachments_for_paper(&paper_id)
            .await?;
        for attachment in &attachments {
            if let Ok(indexed) =
                index_attachment(&self.pdf, &self.storage, &attachment.id, Some(&paper_id)).await
            {
                return Ok(indexed);
            }
        }
        match self.pdf.ensure_index_for_paper(&paper_id).await {
            Ok(manifest) => {
                let info = self.storage.paper_pdf_info(&paper_id).await.ok();
                Ok(IndexedPdf {
                    source_id: paper_id.clone(),
                    pdf_sha1: manifest.pdf_sha1.clone(),
                    manifest,
                    index_store: self.pdf.index_store(),
                    paper_id: Some(paper_id),
                    attachment_id: None,
                    title: info.as_ref().map(|item| item.title.clone()),
                    doi: info.map(|item| item.doi),
                    in_library,
                    cached: true,
                })
            }
            Err(error) => Err(AgentError::Pdf(error)),
        }
    }

    async fn try_index_library_candidate(
        &self,
        candidate: &LibraryDuplicateCandidate,
    ) -> Result<Option<IndexedPdf>, AgentError> {
        let paper_id = candidate.paper.paper.id.clone();
        for attachment in &candidate.paper.attachments {
            if let Ok(indexed) =
                index_attachment(&self.pdf, &self.storage, &attachment.id, Some(&paper_id)).await
            {
                return Ok(Some(indexed));
            }
        }
        match self.pdf.ensure_index_for_paper(&paper_id).await {
            Ok(manifest) => Ok(Some(IndexedPdf {
                source_id: paper_id.clone(),
                pdf_sha1: manifest.pdf_sha1.clone(),
                manifest,
                index_store: self.pdf.index_store(),
                paper_id: Some(paper_id),
                attachment_id: None,
                title: Some(candidate.paper.paper.title.clone()),
                doi: Some(candidate.paper.paper.doi.clone()),
                in_library: true,
                cached: true,
            })),
            Err(_) => Ok(None),
        }
    }

    async fn load_cached(&self, key: &str) -> Result<Option<IndexedPdf>, AgentError> {
        let record_path = self
            .root()
            .join(safe_component(key, 80))
            .join("citation.json");
        let content = match tokio::fs::read_to_string(&record_path).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(AgentError::Io(error)),
        };
        let Ok(record) = serde_json::from_str::<CitationRecord>(&content) else {
            return Ok(None);
        };
        let pdf_path = self.root().join(&record.file_name);
        if !pdf_path.is_file() {
            return Ok(None);
        }
        let source_id = record.source_id.clone();
        let pdf_path_clone = pdf_path.clone();
        let store = self.pdf.index_store();
        let manifest =
            tokio::task::spawn_blocking(move || store.ensure_index(&source_id, &pdf_path_clone))
                .await
                .map_err(|_| AgentError::internal("PDF 索引任务失败"))??;
        Ok(Some(IndexedPdf {
            source_id: record.source_id,
            pdf_sha1: manifest.pdf_sha1.clone(),
            manifest,
            index_store: self.pdf.index_store(),
            paper_id: record.paper_id,
            attachment_id: None,
            title: Some(record.title),
            doi: Some(record.doi),
            in_library: record.in_library,
            cached: true,
        }))
    }

    async fn write_record(&self, key: &str, indexed: &IndexedPdf) -> Result<(), AgentError> {
        let dir = self.root().join(safe_component(key, 80));
        ensure_private_dir(&dir)?;
        let record = CitationRecord {
            source_id: indexed.source_id.clone(),
            pdf_sha1: indexed.pdf_sha1.clone(),
            file_name: format!("by-sha1/{}.pdf", indexed.pdf_sha1),
            title: indexed.title.clone().unwrap_or_default(),
            doi: indexed.doi.clone().unwrap_or_default(),
            paper_id: indexed.paper_id.clone(),
            in_library: indexed.in_library,
            updated_at: utc_now_rfc3339(),
        };
        let payload = serde_json::to_vec_pretty(&record)?;
        let path = dir.join("citation.json");
        let staging = dir.join(format!(".citation.{}.tmp", unique_id("citation")));
        let mut file = tokio::fs::File::create(&staging).await?;
        file.write_all(&payload).await?;
        file.flush().await?;
        drop(file);
        set_private_file_permissions(&staging)?;
        tokio::fs::rename(&staging, &path).await?;
        set_private_file_permissions(&path)?;
        Ok(())
    }

    async fn download_and_index(
        &self,
        key: &str,
        metadata: &LibraryPaperMetadata,
        title: &str,
        doi: &str,
    ) -> Result<IndexedPdf, AgentError> {
        let oa = if doi.trim().is_empty() {
            OpenAccessLookup::default()
        } else {
            lookup_open_access_with_endpoints(doi.trim(), &OpenAccessEndpoints::default()).await
        };
        let sources: Vec<PaperSourceRecord> = Vec::new();
        let mut links = Vec::new();
        if let Some(url) = metadata
            .url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            links.push(PaperLink {
                label: "Article".to_owned(),
                url: url.to_owned(),
            });
        }
        let info = PaperPdfInfo {
            id: key.to_owned(),
            title: title.to_owned(),
            doi: doi.to_owned(),
            journal: metadata.journal.clone(),
            links,
            pdf_url: oa.pdf_url.clone(),
            oa_url: oa.oa_url.clone(),
            pdf_checked_at: None,
        };
        let candidates = collect_auto_pdf_candidates(&info, &sources, &oa);
        if candidates.is_empty() {
            return Err(AgentError::not_found("未找到可下载的被引论文 PDF 来源"));
        }

        let root = self.root();
        let by_sha1 = root.join("by-sha1");
        ensure_private_dir(&by_sha1)?;
        let temp = by_sha1.join(format!(".download-{}.tmp", unique_id("citation")));
        let downloaded = download_best_candidate(&candidates, &temp).await?;
        let sha1 = downloaded.sha1;
        let canonical = by_sha1.join(format!("{sha1}.pdf"));
        if canonical.exists() {
            let _ = tokio::fs::remove_file(&temp).await;
        } else {
            tokio::fs::rename(&temp, &canonical).await?;
            set_private_file_permissions(&canonical)?;
        }

        let source_id = format!("citation:{sha1}");
        let store = self.pdf.index_store();
        let canonical_clone = canonical.clone();
        let source_clone = source_id.clone();
        let manifest = tokio::task::spawn_blocking(move || {
            store.ensure_index(&source_clone, &canonical_clone)
        })
        .await
        .map_err(|_| AgentError::internal("PDF 索引任务失败"))??;
        Ok(IndexedPdf {
            source_id,
            pdf_sha1: manifest.pdf_sha1.clone(),
            manifest,
            index_store: self.pdf.index_store(),
            paper_id: None,
            attachment_id: None,
            title: (!title.trim().is_empty()).then_some(title.trim().to_owned()),
            doi: (!doi.trim().is_empty()).then_some(doi.trim().to_owned()),
            in_library: false,
            cached: false,
        })
    }
}

fn merge_metadata(
    mut base: LibraryPaperMetadata,
    found: LibraryPaperMetadata,
) -> LibraryPaperMetadata {
    if !found.doi.trim().is_empty() {
        base.doi = found.doi;
    }
    if !found.title.trim().is_empty() {
        base.title = found.title;
    }
    if !found.authors.is_empty() {
        base.authors = found.authors;
    }
    if !found.journal.trim().is_empty() {
        base.journal = found.journal;
    }
    if !found.published.trim().is_empty() {
        base.published = found.published;
    }
    if found.abstract_text.is_some() {
        base.abstract_text = found.abstract_text;
    }
    if found.url.is_some() {
        base.url = found.url;
    }
    if !found.keywords.is_empty() {
        base.keywords = found.keywords;
    }
    if !found.volume.trim().is_empty() {
        base.volume = found.volume;
    }
    if !found.issue.trim().is_empty() {
        base.issue = found.issue;
    }
    if !found.pages.trim().is_empty() {
        base.pages = found.pages;
    }
    if !found.issn.trim().is_empty() {
        base.issn = found.issn;
    }
    if !found.publisher.trim().is_empty() {
        base.publisher = found.publisher;
    }
    if !found.article_type.trim().is_empty() {
        base.article_type = found.article_type;
    }
    if !found.language.trim().is_empty() {
        base.language = found.language;
    }
    if !found.published_online.trim().is_empty() {
        base.published_online = found.published_online;
    }
    if !found.published_print.trim().is_empty() {
        base.published_print = found.published_print;
    }
    if !found.author_links.is_empty() {
        base.author_links = found.author_links;
    }
    if !found.references.is_empty() {
        base.references = found.references;
    }
    base
}

struct DownloadedCandidate {
    sha1: String,
}

async fn download_best_candidate(
    candidates: &[PdfSourceCandidate],
    temp: &Path,
) -> Result<DownloadedCandidate, AgentError> {
    let mut visited = HashSet::new();
    let mut last_error = String::new();
    for candidate in candidates {
        let mut direct_urls = Vec::new();
        let mut landing_urls = Vec::new();
        if candidate.kind == "landing" {
            landing_urls.push(candidate.url.clone());
        } else {
            direct_urls.push(candidate.url.clone());
            if let Some(landing) = candidate.landing_page_url.as_deref() {
                landing_urls.push(landing.to_owned());
            }
        }
        for url in direct_urls {
            if !visited.insert(url.clone()) {
                continue;
            }
            match tried_download(&url, None, temp).await {
                Ok(sha1) => return Ok(DownloadedCandidate { sha1 }),
                Err(error) => last_error = error,
            }
        }
        for landing in landing_urls {
            if !visited.insert(format!("landing:{landing}")) {
                continue;
            }
            let Ok(resolution) = resolve_landing_page(&landing, true).await else {
                continue;
            };
            for pdf_url in resolution.pdf_urls.into_iter().take(4) {
                if !visited.insert(pdf_url.clone()) {
                    continue;
                }
                match tried_download(&pdf_url, Some(&landing), temp).await {
                    Ok(sha1) => return Ok(DownloadedCandidate { sha1 }),
                    Err(error) => last_error = error,
                }
            }
        }
    }
    Err(AgentError::not_found(if last_error.is_empty() {
        "未能下载被引论文 PDF".to_owned()
    } else {
        format!("未能下载被引论文 PDF：{last_error}")
    }))
}

async fn tried_download(url: &str, referrer: Option<&str>, temp: &Path) -> Result<String, String> {
    if let Some(parent) = temp.parent() {
        ensure_private_dir(parent).map_err(|error| error.to_string())?;
    }
    let _ = tokio::fs::remove_file(temp).await;
    match download_pdf_with_policy_and_referrer(url, temp, true, referrer).await {
        Ok(_) => {
            let bytes = tokio::fs::read(temp)
                .await
                .map_err(|error| error.to_string())?;
            Ok(sha1_hex(&bytes))
        }
        Err(error) => {
            let _ = tokio::fs::remove_file(temp).await;
            Err(error.message)
        }
    }
}

fn ensure_private_dir(path: &Path) -> Result<(), AgentError> {
    std::fs::create_dir_all(path)?;
    set_private_directory_permissions(path)?;
    Ok(())
}

pub fn references_for_context(references: &[LibraryReference]) -> Vec<serde_json::Value> {
    references
        .iter()
        .enumerate()
        .map(|(index, reference)| {
            serde_json::json!({
                "index": index,
                "key": reference.key,
                "doi": reference.doi,
                "title": reference.title,
                "unstructured": reference.unstructured,
                "author": reference.author,
                "journal": reference.journal,
                "year": reference.year,
                "volume": reference.volume,
                "issue": reference.issue,
                "pages": reference.pages,
                "url": reference.url,
            })
        })
        .collect()
}
