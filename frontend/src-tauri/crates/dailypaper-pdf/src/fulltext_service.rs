//! Full-text retrieval for AI insights: local PDFs parsed with `pdf4rag` (with
//! a validated per-paper Markdown/image cache), discovered open-access PDFs and
//! Europe PMC JATS XML as a last fallback.

use std::{
    collections::HashMap,
    fmt, fs, io,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use dailypaper_storage::{LocalPdfRecord, StorageError};
use reqwest::{Client, header::ACCEPT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use url::form_urlencoded;

use crate::{
    OpenAccessEndpoints, PdfParseOptions, PdfService, lookup_open_access_with_endpoints,
    parse_pdf_to_markdown,
};

pub const FULLTEXT_CACHE_DIRNAME: &str = "fulltext-cache";
pub const CACHE_SCHEMA_VERSION: u32 = 1;
pub const MIN_FULL_TEXT_CHARS: usize = 200;
pub const FETCH_TIMEOUT_SECONDS: u64 = 20;
const FULLTEXT_PARSER: &str = "pdf4rag";
const FULLTEXT_PARSER_VERSION: &str = "0.5.1";
const USER_AGENT: &str = "DailyPaper/0.5.0 (full-text retrieval)";
const DEFAULT_EUROPE_PMC_SEARCH: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/search";
const DEFAULT_EUROPE_PMC_XML: &str =
    "https://www.ebi.ac.uk/europepmc/webservices/rest/{pmcid}/fullTextXML";

pub const FULL_TEXT_UNAVAILABLE_MESSAGE: &str =
    "无法获取论文全文，暂时无法生成方法与贡献解读。请在收藏夹中下载开放获取 PDF 或稍后重试。";

static STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FullTextError {
    pub message: String,
    pub category: String,
}

impl FullTextError {
    pub fn new(category: &str, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            category: category.to_owned(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not-found", message)
    }

    pub fn extract(message: impl Into<String>) -> Self {
        Self::new("extract", message)
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new("unavailable", message)
    }
}

impl fmt::Display for FullTextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for FullTextError {}

#[derive(Clone, Debug)]
pub struct EuropePmcEndpoints {
    pub search: String,
    /// Full-text XML URL template containing `{pmcid}`.
    pub full_text_xml: String,
}

impl Default for EuropePmcEndpoints {
    fn default() -> Self {
        Self {
            search: DEFAULT_EUROPE_PMC_SEARCH.to_owned(),
            full_text_xml: DEFAULT_EUROPE_PMC_XML.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedMarkdown {
    pub text: String,
    pub images: Vec<String>,
    pub cache_hit: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FullTextResult {
    pub text: String,
    pub source: String,
    pub local_pdf: Option<LocalPdfRecord>,
    pub cache_hit: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct FullTextCacheMeta {
    schema_version: u32,
    paper_id: String,
    parser: String,
    parser_version: String,
    pdf_file: String,
    pdf_size: u64,
    pdf_mtime_ns: u64,
    markdown_file: String,
    markdown_chars: usize,
    images: Vec<String>,
    image_count: usize,
    created_at: String,
}

pub struct FullTextService {
    pdf_service: Arc<PdfService>,
    cache_root: PathBuf,
    open_access: OpenAccessEndpoints,
    europepmc: EuropePmcEndpoints,
    client: Client,
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl FullTextService {
    pub fn new(pdf_service: Arc<PdfService>) -> Self {
        let cache_root = pdf_service
            .storage()
            .data_dir()
            .join(FULLTEXT_CACHE_DIRNAME);
        Self::with_options(
            pdf_service,
            cache_root,
            OpenAccessEndpoints::default(),
            EuropePmcEndpoints::default(),
        )
    }

    #[doc(hidden)]
    pub fn with_endpoints(
        pdf_service: Arc<PdfService>,
        open_access: OpenAccessEndpoints,
        europepmc: EuropePmcEndpoints,
    ) -> Self {
        let cache_root = pdf_service
            .storage()
            .data_dir()
            .join(FULLTEXT_CACHE_DIRNAME);
        Self::with_options(pdf_service, cache_root, open_access, europepmc)
    }

    fn with_options(
        pdf_service: Arc<PdfService>,
        cache_root: PathBuf,
        open_access: OpenAccessEndpoints,
        europepmc: EuropePmcEndpoints,
    ) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(FETCH_TIMEOUT_SECONDS))
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            pdf_service,
            cache_root,
            open_access,
            europepmc,
            client,
            locks: Mutex::new(HashMap::new()),
        }
    }

    pub fn pdf_service(&self) -> &Arc<PdfService> {
        &self.pdf_service
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    pub fn cache_dir_for(&self, paper_id: &str) -> PathBuf {
        let digest = Sha1::digest(paper_id.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        self.cache_root.join(&digest[..24])
    }

    async fn markdown_lock(&self, paper_id: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self
                .locks
                .lock()
                .expect("fulltext lock map should not be poisoned");
            locks.retain(|_, value| Arc::strong_count(value) > 1);
            Arc::clone(
                locks
                    .entry(paper_id.to_owned())
                    .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
            )
        };
        lock.lock_owned().await
    }

    pub async fn load_pdf_markdown(
        &self,
        paper_id: &str,
        pdf_path: &Path,
    ) -> Result<CachedMarkdown, FullTextError> {
        let _guard = self.markdown_lock(paper_id).await;
        let cache_dir = self.cache_dir_for(paper_id);
        if let Some(cached) = read_markdown_cache(&cache_dir, pdf_path).await {
            return Ok(cached);
        }
        rebuild_markdown_cache(paper_id, pdf_path, &cache_dir).await
    }

    pub async fn fetch_europepmc_full_text(&self, doi: &str) -> Option<String> {
        let doi = doi.trim();
        if doi.is_empty() {
            return None;
        }
        let search_query = {
            let mut query = form_urlencoded::Serializer::new(String::new());
            query.append_pair("query", &format!("DOI:\"{doi}\""));
            query.append_pair("format", "json");
            query.append_pair("resultType", "core");
            query.append_pair("pageSize", "1");
            query.finish()
        };
        let search_url = format!(
            "{}?{}",
            self.europepmc.search.trim_end_matches('?'),
            search_query
        );
        let search_response = self
            .client
            .get(search_url)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .ok()?;
        if !search_response.status().is_success() {
            return None;
        }
        let search_bytes = search_response.bytes().await.ok()?;
        let payload: Value = serde_json::from_slice(&search_bytes).ok()?;
        let results = payload
            .get("resultList")
            .and_then(|value| value.get("result"))
            .and_then(Value::as_array)?;
        let pmcid = results
            .iter()
            .find_map(|item| {
                item.as_object()
                    .and_then(|object| object.get("pmcid"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            })?
            .to_owned();
        if !is_valid_pmcid(&pmcid) {
            return None;
        }
        let xml_url = self.europepmc.full_text_xml.replace("{pmcid}", &pmcid);
        let xml_response = self
            .client
            .get(xml_url)
            .header(ACCEPT, "application/xml, text/xml, */*")
            .send()
            .await
            .ok()?;
        if !xml_response.status().is_success() {
            return None;
        }
        let xml_bytes = xml_response.bytes().await.ok()?;
        let xml = String::from_utf8(xml_bytes.to_vec()).ok()?;
        let text = crate::extract_jats_text(&xml);
        (text.chars().count() >= MIN_FULL_TEXT_CHARS).then_some(text)
    }

    async fn local_pdf_markdown(&self, paper_id: &str) -> Option<(CachedMarkdown, LocalPdfRecord)> {
        let record = self.pdf_service.local_pdf_for(paper_id).await.ok()??;
        let path = crate::resolve_pdf_path(self.pdf_service.pdf_dir(), &record.file_name).ok()?;
        let cached = self.load_pdf_markdown(paper_id, &path).await.ok()?;
        Some((cached, record))
    }

    pub async fn load_full_text(&self, paper_id: &str) -> Result<FullTextResult, FullTextError> {
        if let Some((cached, record)) = self.local_pdf_markdown(paper_id).await {
            return Ok(FullTextResult {
                text: cached.text,
                source: "local_pdf".to_owned(),
                local_pdf: Some(record),
                cache_hit: cached.cache_hit,
            });
        }
        let storage = self.pdf_service.storage();
        let info = match storage.paper_pdf_info(paper_id).await {
            Ok(info) => info,
            Err(StorageError::InvalidValue(_)) => {
                return Err(FullTextError::not_found("论文不存在"));
            }
            Err(_) => {
                return Err(FullTextError::unavailable(
                    "获取论文全文失败，暂时无法生成方法与贡献解读",
                ));
            }
        };
        let doi = info.doi.trim().to_owned();
        let mut pdf_url = info
            .pdf_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty() && self.pdf_service.allows_url(url))
            .map(str::to_owned);
        if pdf_url.is_none() && !doi.is_empty() {
            let found = lookup_open_access_with_endpoints(&doi, &self.open_access).await;
            if found.ok {
                let new_pdf = found.pdf_url.filter(|url| !url.trim().is_empty());
                let new_oa = found.oa_url.filter(|url| !url.trim().is_empty());
                let _ = storage
                    .set_paper_pdf_cache(paper_id, new_pdf.as_deref(), new_oa.as_deref())
                    .await;
                if new_pdf.is_some() {
                    pdf_url = new_pdf;
                }
            }
        }
        if let Some(url) = pdf_url {
            if self
                .pdf_service
                .ensure_download(paper_id, &url, false)
                .await
                .is_ok()
                && let Some((cached, record)) = self.local_pdf_markdown(paper_id).await
            {
                return Ok(FullTextResult {
                    text: cached.text,
                    source: "open_access_pdf".to_owned(),
                    local_pdf: Some(record),
                    cache_hit: cached.cache_hit,
                });
            }
        }
        if let Some(text) = self.fetch_europepmc_full_text(&doi).await {
            return Ok(FullTextResult {
                text,
                source: "europepmc_xml".to_owned(),
                local_pdf: None,
                cache_hit: false,
            });
        }
        Err(FullTextError::unavailable(FULL_TEXT_UNAVAILABLE_MESSAGE))
    }
}

fn is_valid_pmcid(value: &str) -> bool {
    let Some(digits) = value.strip_prefix("PMC") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn mtime_ns(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0)
}

fn markdown_file_name(pdf_path: &Path) -> String {
    let stem = pdf_path
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("doc");
    format!("{stem}.md")
}

fn safe_cache_child(cache_dir: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() || relative.contains('\0') || relative.contains('\\') {
        return None;
    }
    let relative_path = Path::new(relative);
    if relative_path.is_absolute() {
        return None;
    }
    let mut cleaned = PathBuf::new();
    for component in relative_path.components() {
        match component {
            Component::Normal(part) => cleaned.push(part),
            _ => return None,
        }
    }
    if cleaned.as_os_str().is_empty() {
        return None;
    }
    let candidate = cache_dir.join(cleaned);
    let cache_canonical = fs::canonicalize(cache_dir).ok()?;
    let candidate_canonical = fs::canonicalize(candidate).ok()?;
    candidate_canonical
        .starts_with(cache_canonical)
        .then_some(candidate_canonical)
}

async fn read_markdown_cache(cache_dir: &Path, pdf_path: &Path) -> Option<CachedMarkdown> {
    let pdf_metadata = tokio::fs::metadata(pdf_path).await.ok()?;
    if !pdf_metadata.is_file() {
        return None;
    }
    let meta_text = tokio::fs::read_to_string(cache_dir.join("meta.json"))
        .await
        .ok()?;
    let meta: FullTextCacheMeta = serde_json::from_str(&meta_text).ok()?;
    if meta.schema_version != CACHE_SCHEMA_VERSION
        || meta.parser != FULLTEXT_PARSER
        || meta.parser_version != FULLTEXT_PARSER_VERSION
        || meta.pdf_size != pdf_metadata.len()
        || meta.pdf_mtime_ns != mtime_ns(&pdf_metadata)
    {
        return None;
    }
    let expected_markdown = markdown_file_name(pdf_path);
    if meta.markdown_file != expected_markdown {
        return None;
    }
    let text = tokio::fs::read_to_string(cache_dir.join(&meta.markdown_file))
        .await
        .ok()?;
    if text.trim().chars().count() < MIN_FULL_TEXT_CHARS {
        return None;
    }
    if meta.images.len() != meta.image_count {
        return None;
    }
    for image in &meta.images {
        let path = safe_cache_child(cache_dir, image)?;
        let metadata = tokio::fs::metadata(&path).await.ok()?;
        if !metadata.is_file() || metadata.len() == 0 {
            return None;
        }
    }
    Some(CachedMarkdown {
        text,
        images: meta.images,
        cache_hit: true,
    })
}

fn set_private_dir_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn set_private_file_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn collect_asset_files(root: &Path, directory: &Path, images: &mut Vec<String>) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_asset_files(root, &path, images)?;
        } else if file_type.is_file() && entry.metadata()?.len() > 0 {
            let relative = path
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_string_lossy()
                .replace('\\', "/");
            images.push(relative);
        }
    }
    Ok(())
}

fn utc_now_iso8601() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds_of_day / 3_600,
        (seconds_of_day % 3_600) / 60,
        seconds_of_day % 60
    )
}

fn parse_in_staging(
    paper_id: &str,
    pdf_path: &Path,
    staging: &Path,
) -> Result<(String, Vec<String>, FullTextCacheMeta), FullTextError> {
    let parsed = parse_pdf_to_markdown(
        pdf_path,
        staging,
        &PdfParseOptions {
            plain: false,
            include_blocks: false,
        },
    )
    .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
    let text = parsed.markdown;
    if text.trim().chars().count() < MIN_FULL_TEXT_CHARS {
        return Err(FullTextError::extract(
            "本地 PDF 未提取到足够的正文文本，可能是扫描版",
        ));
    }
    let mut images = Vec::new();
    let assets_dir = staging.join("extracted_assets");
    if assets_dir.is_dir() {
        collect_asset_files(staging, &assets_dir, &mut images)
            .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
        images.sort();
    }
    let metadata = fs::metadata(pdf_path)
        .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
    let meta = FullTextCacheMeta {
        schema_version: CACHE_SCHEMA_VERSION,
        paper_id: paper_id.to_owned(),
        parser: FULLTEXT_PARSER.to_owned(),
        parser_version: FULLTEXT_PARSER_VERSION.to_owned(),
        pdf_file: pdf_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned(),
        pdf_size: metadata.len(),
        pdf_mtime_ns: mtime_ns(&metadata),
        markdown_file: markdown_file_name(pdf_path),
        markdown_chars: text.chars().count(),
        image_count: images.len(),
        images: images.clone(),
        created_at: utc_now_iso8601(),
    };
    let payload = serde_json::to_string_pretty(&meta)
        .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
    let meta_path = staging.join("meta.json");
    fs::write(&meta_path, format!("{payload}\n"))
        .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
    set_private_file_permissions(&meta_path);
    Ok((text, images, meta))
}

fn remove_path(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            fs::remove_dir_all(path)
        }
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

async fn rebuild_markdown_cache(
    paper_id: &str,
    pdf_path: &Path,
    cache_dir: &Path,
) -> Result<CachedMarkdown, FullTextError> {
    let cache_parent = cache_dir
        .parent()
        .ok_or_else(|| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?
        .to_path_buf();
    let cache_name = cache_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("fulltext")
        .to_owned();
    let staging = cache_parent.join(format!(
        ".{cache_name}.{}.{}.tmp",
        std::process::id(),
        STAGING_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let paper_id = paper_id.to_owned();
    let pdf_path = pdf_path.to_path_buf();
    let cache_dir = cache_dir.to_path_buf();
    let rebuild = tokio::task::spawn_blocking(move || -> Result<CachedMarkdown, FullTextError> {
        fs::create_dir_all(&cache_parent)
            .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
        set_private_dir_permissions(&cache_parent);
        let _ = remove_path(&staging);
        fs::create_dir_all(&staging)
            .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
        set_private_dir_permissions(&staging);
        let result = (|| -> Result<CachedMarkdown, FullTextError> {
            let (text, images, _meta) = parse_in_staging(&paper_id, &pdf_path, &staging)?;
            remove_path(&cache_dir)
                .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
            fs::rename(&staging, &cache_dir)
                .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
            set_private_dir_permissions(&cache_dir);
            Ok(CachedMarkdown {
                text,
                images,
                cache_hit: false,
            })
        })();
        if result.is_err() {
            let _ = remove_path(&staging);
        }
        result
    })
    .await
    .map_err(|_| FullTextError::extract("PDF 全文解析失败，无法获取论文全文"))?;
    rebuild
}
