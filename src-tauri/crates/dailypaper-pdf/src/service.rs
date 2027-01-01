//! PDF library orchestration: idempotent downloads, local PDF records,
//! favorite PDF lookup with optional auto-download and per-paper locks.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};

use dailypaper_storage::{
    FavoritePdfAttemptState, LocalPdfRecord, LocalPdfUpdate, Storage, StorageError,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::{
    PdfError, PdfErrorCategory,
    download::download_pdf_with_policy,
    index::{PDF_INDEX_DIRNAME, PdfIndexManifest, PdfIndexStore},
    is_safe_url,
    local::{resolve_pdf_path, safe_file_name},
    lookup::{OpenAccessEndpoints, lookup_open_access_with_endpoints},
    sources::deterministic_pdf_urls,
};

#[derive(Debug, thiserror::Error)]
pub enum PdfServiceError {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Unavailable(String),
    #[error(transparent)]
    Download(#[from] PdfError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnsureDownloadResult {
    pub ok: bool,
    pub cached: bool,
    pub local_pdf: LocalPdfRecord,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResponse {
    pub ok: bool,
    pub cached: bool,
    pub paper_id: String,
    pub local_pdf: Option<LocalPdfRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritePdfResponse {
    pub ok: bool,
    pub found: bool,
    pub cached: bool,
    pub paper_id: String,
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub message: String,
    pub download_error: Option<String>,
    pub pdf_checked_at: Option<String>,
    pub local_pdf: Option<LocalPdfRecord>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub auto_exhausted: bool,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritePdfProgress {
    pub paper_id: String,
    /// One of `started`, `attempting`, `retrying`, `ready`, `failed`, `cancelled`.
    pub phase: String,
    pub attempt: u32,
    pub max_attempts: u32,
    pub message: String,
    pub response: Option<FavoritePdfResponse>,
    pub state: FavoritePdfAttemptState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoritePdfAutoOutcome {
    Downloaded(FavoritePdfResponse),
    Exhausted(FavoritePdfResponse),
    Cancelled,
    AutoDisabled,
}

#[allow(clippy::too_many_arguments)]
fn favorite_response(
    paper_id: &str,
    found: bool,
    cached: bool,
    pdf_url: Option<String>,
    oa_url: Option<String>,
    message: impl Into<String>,
    download_error: Option<String>,
    pdf_checked_at: Option<String>,
    local_pdf: Option<LocalPdfRecord>,
    state: &FavoritePdfAttemptState,
) -> FavoritePdfResponse {
    FavoritePdfResponse {
        ok: true,
        found,
        cached,
        paper_id: paper_id.to_owned(),
        pdf_url,
        oa_url,
        message: message.into(),
        download_error,
        pdf_checked_at,
        local_pdf,
        attempts: state.attempts,
        max_attempts: state.max_attempts,
        auto_exhausted: state.auto_exhausted,
        last_error: state.last_error.clone(),
        last_attempt_at: state.last_attempt_at.clone(),
    }
}

fn apply_attempt_state(response: &mut FavoritePdfResponse, state: &FavoritePdfAttemptState) {
    response.attempts = state.attempts;
    response.max_attempts = state.max_attempts;
    response.auto_exhausted = state.auto_exhausted;
    response.last_error = state.last_error.clone();
    response.last_attempt_at = state.last_attempt_at.clone();
}

fn trimmed_value(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

async fn wait_retry_delay<F>(delay: Duration, is_cancelled: &F)
where
    F: Fn() -> bool + Send + Sync,
{
    let mut remaining = delay;
    let step = Duration::from_millis(100);
    while !remaining.is_zero() {
        if is_cancelled() {
            return;
        }
        let chunk = remaining.min(step);
        tokio::time::sleep(chunk).await;
        remaining = remaining.saturating_sub(chunk);
    }
}

pub struct PdfService {
    storage: Arc<Storage>,
    pdf_dir: RwLock<PathBuf>,
    index_dir: RwLock<PathBuf>,
    enforce_url_policy: bool,
    page_discovery: bool,
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl PdfService {
    pub fn new(storage: Arc<Storage>, pdf_dir: impl Into<PathBuf>) -> Self {
        Self::new_with_policy(storage, pdf_dir, true).with_page_discovery(true)
    }

    #[doc(hidden)]
    pub fn new_with_policy(
        storage: Arc<Storage>,
        pdf_dir: impl Into<PathBuf>,
        enforce_url_policy: bool,
    ) -> Self {
        let pdf_dir = pdf_dir.into();
        let index_dir = pdf_dir.parent().unwrap_or(&pdf_dir).join(PDF_INDEX_DIRNAME);
        Self {
            storage,
            pdf_dir: RwLock::new(pdf_dir),
            index_dir: RwLock::new(index_dir),
            enforce_url_policy,
            page_discovery: false,
            locks: Mutex::new(HashMap::new()),
        }
    }

    #[doc(hidden)]
    pub fn with_page_discovery(mut self, enabled: bool) -> Self {
        self.page_discovery = enabled;
        self
    }

    #[doc(hidden)]
    pub fn page_discovery_enabled(&self) -> bool {
        self.page_discovery
    }

    #[doc(hidden)]
    pub fn enforces_url_policy(&self) -> bool {
        self.enforce_url_policy
    }

    pub fn storage(&self) -> &Arc<Storage> {
        &self.storage
    }

    pub fn pdf_dir(&self) -> PathBuf {
        self.pdf_dir
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn set_pdf_dir(&self, directory: PathBuf) {
        let index_dir = directory
            .parent()
            .unwrap_or(&directory)
            .join(PDF_INDEX_DIRNAME);
        *self
            .pdf_dir
            .write()
            .unwrap_or_else(|error| error.into_inner()) = directory;
        *self
            .index_dir
            .write()
            .unwrap_or_else(|error| error.into_inner()) = index_dir;
    }

    pub fn with_index_dir(mut self, directory: PathBuf) -> Self {
        self.index_dir = RwLock::new(directory);
        self
    }

    pub fn index_dir(&self) -> PathBuf {
        self.index_dir
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn index_store(&self) -> PdfIndexStore {
        PdfIndexStore::new(self.index_dir())
    }

    pub(crate) fn allows_url(&self, url: &str) -> bool {
        if self.enforce_url_policy {
            is_safe_url(url)
        } else {
            url.starts_with("http://") || url.starts_with("https://")
        }
    }

    async fn paper_lock(&self, paper_id: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self
                .locks
                .lock()
                .expect("PDF lock map should not be poisoned");
            locks.retain(|_, value| Arc::strong_count(value) > 1);
            Arc::clone(
                locks
                    .entry(paper_id.to_owned())
                    .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
            )
        };
        lock.lock_owned().await
    }

    async fn local_pdf_from_record(&self, record: LocalPdfRecord) -> Option<LocalPdfRecord> {
        if record.status != "ready" {
            return None;
        }
        let pdf_dir = self.pdf_dir();
        let path = resolve_pdf_path(&pdf_dir, &record.file_name).ok()?;
        let metadata = tokio::fs::metadata(path).await.ok()?;
        if metadata.is_file() && metadata.len() > 0 {
            Some(record)
        } else {
            None
        }
    }

    pub async fn local_pdf_for(
        &self,
        paper_id: &str,
    ) -> Result<Option<LocalPdfRecord>, PdfServiceError> {
        let Some(record) = self.storage.local_pdf_record(paper_id).await? else {
            return Ok(None);
        };
        Ok(self.local_pdf_from_record(record).await)
    }

    pub async fn local_pdfs_state(
        &self,
    ) -> Result<BTreeMap<String, LocalPdfRecord>, PdfServiceError> {
        let mut state = BTreeMap::new();
        for record in self.storage.local_pdf_records().await? {
            let paper_id = record.paper_id.clone();
            if let Some(ready) = self.local_pdf_from_record(record).await {
                state.insert(paper_id, ready);
            }
        }
        Ok(state)
    }

    async fn record(
        &self,
        paper_id: &str,
        file_name: &str,
        url: &str,
        size: u64,
        status: &str,
        error: Option<String>,
    ) -> Result<LocalPdfRecord, PdfServiceError> {
        Ok(self
            .storage
            .upsert_local_pdf(LocalPdfUpdate {
                paper_id: paper_id.to_owned(),
                file_name: file_name.to_owned(),
                source_url: url.to_owned(),
                size_bytes: size as i64,
                status: status.to_owned(),
                error,
            })
            .await?)
    }

    async fn ensure_paper_exists(&self, paper_id: &str) -> Result<(), PdfServiceError> {
        match self.storage.paper_pdf_info(paper_id).await {
            Ok(_) => Ok(()),
            Err(StorageError::InvalidValue(_)) => {
                Err(PdfServiceError::NotFound("论文不存在".to_owned()))
            }
            Err(error) => Err(PdfServiceError::Storage(error)),
        }
    }

    pub async fn ensure_download(
        &self,
        paper_id: &str,
        url: &str,
        force: bool,
    ) -> Result<EnsureDownloadResult, PdfServiceError> {
        let _guard = self.paper_lock(paper_id).await;
        self.ensure_paper_exists(paper_id).await?;
        let existing = self.local_pdf_for(paper_id).await?;
        if let Some(existing) = &existing
            && !force
        {
            return Ok(EnsureDownloadResult {
                ok: true,
                cached: true,
                local_pdf: existing.clone(),
            });
        }
        let file_name = safe_file_name(paper_id);
        let pdf_dir = self.pdf_dir();
        let destination = resolve_pdf_path(&pdf_dir, &file_name)?;
        if self.enforce_url_policy && !is_safe_url(url) {
            let error = PdfError::new("仅支持 http/https 的开放获取链接", PdfErrorCategory::Url);
            if existing.is_none() {
                let _ = self
                    .record(
                        paper_id,
                        &file_name,
                        url,
                        0,
                        "failed",
                        Some(error.message.clone()),
                    )
                    .await;
            }
            return Err(PdfServiceError::Download(error));
        }
        match download_pdf_with_policy(url, &destination, self.enforce_url_policy).await {
            Ok(downloaded) => {
                let record = self
                    .record(paper_id, &file_name, url, downloaded.size, "ready", None)
                    .await?;
                Ok(EnsureDownloadResult {
                    ok: true,
                    cached: false,
                    local_pdf: record,
                })
            }
            Err(error) => {
                if existing.is_none() {
                    let _ = self
                        .record(
                            paper_id,
                            &file_name,
                            url,
                            0,
                            "failed",
                            Some(error.message.clone()),
                        )
                        .await;
                }
                Err(PdfServiceError::Download(error))
            }
        }
    }

    pub async fn verified_local_pdf_path(
        &self,
        paper_id: &str,
    ) -> Result<PathBuf, PdfServiceError> {
        use tokio::io::AsyncReadExt;
        let Some(record) = self.local_pdf_for(paper_id).await? else {
            return Err(PdfServiceError::NotFound(
                "本地还没有这篇论文的 PDF".to_owned(),
            ));
        };
        let pdf_dir = self.pdf_dir();
        let path = resolve_pdf_path(&pdf_dir, &record.file_name)
            .map_err(|error| PdfServiceError::Validation(error.message))?;
        let mut file = match tokio::fs::File::open(&path).await {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(PdfServiceError::NotFound("本地 PDF 文件不存在".to_owned()));
            }
            Err(_) => {
                return Err(PdfServiceError::NotFound("本地 PDF 无法读取".to_owned()));
            }
        };
        let mut header = [0u8; 5];
        if file.read_exact(&mut header).await.is_err() || !crate::validate_pdf_header(&header) {
            return Err(PdfServiceError::Validation(
                "本地文件不是有效 PDF".to_owned(),
            ));
        }
        Ok(path)
    }

    pub async fn verified_library_attachment_path(
        &self,
        attachment_id: &str,
    ) -> Result<PathBuf, PdfServiceError> {
        use tokio::io::AsyncReadExt;

        let Some(file) = self.storage.library_attachment_file(attachment_id).await? else {
            return Err(PdfServiceError::NotFound("PDF 附件不存在".to_owned()));
        };
        let library_dir = self.pdf_dir().join("library");
        let path = resolve_pdf_path(&library_dir, &file.file_name)
            .map_err(|error| PdfServiceError::Validation(error.message))?;
        let mut pdf_file = match tokio::fs::File::open(&path).await {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(PdfServiceError::NotFound("PDF 附件文件不存在".to_owned()));
            }
            Err(_) => return Err(PdfServiceError::NotFound("PDF 附件无法读取".to_owned())),
        };
        let mut header = [0u8; 5];
        if pdf_file.read_exact(&mut header).await.is_err() || !crate::validate_pdf_header(&header) {
            return Err(PdfServiceError::Validation("附件不是有效 PDF".to_owned()));
        }
        Ok(path)
    }

    pub async fn read_local_pdf(&self, paper_id: &str) -> Result<Vec<u8>, PdfServiceError> {
        let path = self.verified_local_pdf_path(paper_id).await?;
        tokio::fs::read(path)
            .await
            .map_err(|_| PdfServiceError::NotFound("本地 PDF 无法读取".to_owned()))
    }

    pub async fn ensure_index_for_paper(
        &self,
        paper_id: &str,
    ) -> Result<PdfIndexManifest, PdfServiceError> {
        let path = self.verified_local_pdf_path(paper_id).await?;
        let source_id = paper_id.to_owned();
        let _guard = self.paper_lock(&format!("pdf-index:{source_id}")).await;
        self.ensure_index_blocking(source_id, path).await
    }

    pub async fn ensure_index_for_attachment(
        &self,
        attachment_id: &str,
    ) -> Result<PdfIndexManifest, PdfServiceError> {
        let path = self.verified_library_attachment_path(attachment_id).await?;
        let source_id = format!("attachment:{attachment_id}");
        let _guard = self.paper_lock(&format!("pdf-index:{source_id}")).await;
        self.ensure_index_blocking(source_id, path).await
    }

    async fn ensure_index_blocking(
        &self,
        source_id: String,
        pdf_path: PathBuf,
    ) -> Result<PdfIndexManifest, PdfServiceError> {
        let store = self.index_store();
        tokio::task::spawn_blocking(move || store.ensure_index(&source_id, &pdf_path))
            .await
            .map_err(|_| PdfServiceError::Unavailable("PDF 索引构建失败".to_owned()))?
            .map_err(|error| match error.category {
                PdfErrorCategory::NotFound => PdfServiceError::NotFound(error.message),
                PdfErrorCategory::Content | PdfErrorCategory::Path => {
                    PdfServiceError::Validation(error.message)
                }
                _ => PdfServiceError::Unavailable(error.message),
            })
    }

    pub async fn pdf_file_metadata(
        &self,
        paper_id: &str,
    ) -> Result<(LocalPdfRecord, crate::PdfFileMetadata), PdfServiceError> {
        let record = self
            .local_pdf_for(paper_id)
            .await?
            .ok_or_else(|| PdfServiceError::NotFound("本地还没有这篇论文的 PDF".to_owned()))?;
        let path = self.verified_local_pdf_path(paper_id).await?;
        let metadata = tokio::task::spawn_blocking(move || crate::extract_pdf_metadata(&path))
            .await
            .map_err(|error| PdfServiceError::Unavailable(format!("PDF 元信息解析失败：{error}")))?
            .map_err(|error| PdfServiceError::Unavailable(error.message))?;
        Ok((record, metadata))
    }

    pub async fn download_paper_pdf(
        &self,
        paper_id: &str,
        url_override: Option<&str>,
    ) -> Result<DownloadResponse, PdfServiceError> {
        let info = match self.storage.paper_pdf_info(paper_id).await {
            Ok(info) => info,
            Err(StorageError::InvalidValue(_)) => {
                return Err(PdfServiceError::NotFound("论文不存在".to_owned()));
            }
            Err(error) => return Err(PdfServiceError::Storage(error)),
        };
        let explicit = url_override
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let url = explicit.or_else(|| {
            info.pdf_url
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        });
        let Some(url) = url else {
            return Err(PdfServiceError::Validation(
                "尚未找到开放获取 PDF，请先在收藏夹查找".to_owned(),
            ));
        };
        if !self.allows_url(&url) {
            return Err(PdfServiceError::Validation(
                "仅支持 http/https 的开放获取链接".to_owned(),
            ));
        }
        let ensured = self.ensure_download(paper_id, &url, false).await?;
        Ok(DownloadResponse {
            ok: true,
            cached: ensured.cached,
            paper_id: paper_id.to_owned(),
            local_pdf: Some(ensured.local_pdf),
        })
    }

    async fn auto_download(&self, paper_id: &str, pdf_url: Option<&str>) -> Option<String> {
        let pdf_url = pdf_url.map(str::trim).filter(|value| !value.is_empty())?;
        if !self
            .storage
            .pdf_auto_download_enabled()
            .await
            .unwrap_or(true)
        {
            return None;
        }
        self.ensure_download(paper_id, pdf_url, false)
            .await
            .err()
            .map(|error| error.to_string())
    }

    async fn cached_favorite_response(
        &self,
        paper_id: &str,
        pdf_url: Option<String>,
        oa_url: Option<String>,
        pdf_checked_at: Option<String>,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        let found = pdf_url.is_some() || oa_url.is_some();
        let message = if pdf_url.is_some() {
            "已找到 PDF"
        } else if oa_url.is_some() {
            "已找到开放获取全文"
        } else {
            "未找到开放获取 PDF"
        }
        .to_owned();
        let download_error = self.auto_download(paper_id, pdf_url.as_deref()).await;
        let local_pdf = self.local_pdf_for(paper_id).await?;
        let state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
        Ok(favorite_response(
            paper_id,
            found,
            true,
            pdf_url,
            oa_url,
            message,
            download_error,
            pdf_checked_at,
            local_pdf,
            &state,
        ))
    }

    pub async fn favorite_pdf(
        &self,
        paper_id: &str,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        self.favorite_pdf_with_endpoints(paper_id, &OpenAccessEndpoints::default())
            .await
    }

    pub async fn favorite_pdf_with_endpoints(
        &self,
        paper_id: &str,
        endpoints: &OpenAccessEndpoints,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        let info = match self.storage.paper_pdf_info(paper_id).await {
            Ok(info) => info,
            Err(StorageError::InvalidValue(_)) => {
                return Err(PdfServiceError::Validation(format!(
                    "未知的论文 id：'{paper_id}'"
                )));
            }
            Err(error) => return Err(PdfServiceError::Storage(error)),
        };
        if let Some(checked_at) = info
            .pdf_checked_at
            .clone()
            .filter(|value| !value.is_empty())
        {
            return self
                .cached_favorite_response(paper_id, info.pdf_url, info.oa_url, Some(checked_at))
                .await;
        }
        let result = lookup_open_access_with_endpoints(&info.doi, endpoints).await;
        if !result.ok {
            return Err(PdfServiceError::Unavailable(result.error.unwrap_or_else(
                || "开放获取服务暂时不可用，请稍后重试".to_owned(),
            )));
        }
        let pdf_url = result.pdf_url.clone();
        let oa_url = result.oa_url.clone();
        let cache = self
            .storage
            .set_paper_pdf_cache(paper_id, pdf_url.as_deref(), oa_url.as_deref())
            .await?;
        let mut response = self
            .cached_favorite_response(paper_id, pdf_url, oa_url, Some(cache.pdf_checked_at))
            .await?;
        response.cached = false;
        Ok(response)
    }

    async fn acquire_favorite_pdf_once(
        &self,
        paper_id: &str,
        endpoints: &OpenAccessEndpoints,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        let info = match self.storage.paper_pdf_info(paper_id).await {
            Ok(info) => info,
            Err(StorageError::InvalidValue(_)) => {
                return Err(PdfServiceError::Validation(format!(
                    "未知的论文 id：'{paper_id}'"
                )));
            }
            Err(error) => return Err(PdfServiceError::Storage(error)),
        };
        let mut state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
        if let Some(existing) = self.local_pdf_for(paper_id).await? {
            return Ok(favorite_response(
                paper_id,
                true,
                true,
                trimmed_value(info.pdf_url.as_deref()),
                trimmed_value(info.oa_url.as_deref()),
                "已找到 PDF",
                None,
                info.pdf_checked_at.clone(),
                Some(existing),
                &state,
            ));
        }
        let sources = self.storage.paper_sources(paper_id).await?;
        let candidates = deterministic_pdf_urls(&info, &sources);
        let mut tried_errors: Vec<(String, String)> = Vec::new();
        for url in candidates {
            if tried_errors.iter().any(|(tried, _)| tried == &url) {
                continue;
            }
            if !self.allows_url(&url) {
                tried_errors.push((url, "仅支持 http/https 的开放获取链接".to_owned()));
                continue;
            }
            match self.ensure_download(paper_id, &url, false).await {
                Ok(ensured) => {
                    let cache = self
                        .storage
                        .set_paper_pdf_cache(paper_id, Some(&url), info.oa_url.as_deref())
                        .await?;
                    state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                    return Ok(favorite_response(
                        paper_id,
                        true,
                        ensured.cached,
                        Some(url),
                        trimmed_value(info.oa_url.as_deref()),
                        "已找到 PDF",
                        None,
                        Some(cache.pdf_checked_at),
                        Some(ensured.local_pdf),
                        &state,
                    ));
                }
                Err(error) => {
                    tried_errors.push((url, error.to_string()));
                }
            }
        }
        let lookup = lookup_open_access_with_endpoints(&info.doi, endpoints).await;
        if !lookup.ok {
            let lookup_error = lookup
                .error
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "开放获取服务暂时不可用，请稍后重试".to_owned());
            let message = match tried_errors.last().map(|(_, error)| error.as_str()) {
                Some(candidate_error)
                    if !candidate_error.is_empty() && candidate_error != lookup_error =>
                {
                    format!("{candidate_error}；{lookup_error}")
                }
                Some(candidate_error) if !candidate_error.is_empty() => candidate_error.to_owned(),
                _ => lookup_error,
            };
            state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
            let pdf_url = trimmed_value(info.pdf_url.as_deref());
            let oa_url = trimmed_value(info.oa_url.as_deref());
            let found = pdf_url.is_some() || oa_url.is_some();
            return Ok(favorite_response(
                paper_id,
                found,
                false,
                pdf_url,
                oa_url,
                message.clone(),
                Some(message),
                info.pdf_checked_at,
                None,
                &state,
            ));
        }
        let pdf_url = trimmed_value(lookup.pdf_url.as_deref());
        let oa_url = trimmed_value(lookup.oa_url.as_deref())
            .or_else(|| trimmed_value(info.oa_url.as_deref()));
        let cache = self
            .storage
            .set_paper_pdf_cache(paper_id, pdf_url.as_deref(), oa_url.as_deref())
            .await?;
        if let Some(url) = pdf_url {
            if let Some((_, error)) = tried_errors.iter().find(|(tried, _)| tried == &url) {
                state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                return Ok(favorite_response(
                    paper_id,
                    true,
                    false,
                    Some(url),
                    oa_url,
                    "已找到 PDF",
                    Some(error.clone()),
                    Some(cache.pdf_checked_at),
                    None,
                    &state,
                ));
            }
            if !self.allows_url(&url) {
                state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                return Ok(favorite_response(
                    paper_id,
                    true,
                    false,
                    Some(url),
                    oa_url,
                    "已找到 PDF",
                    Some("仅支持 http/https 的开放获取链接".to_owned()),
                    Some(cache.pdf_checked_at),
                    None,
                    &state,
                ));
            }
            match self.ensure_download(paper_id, &url, false).await {
                Ok(ensured) => {
                    state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                    return Ok(favorite_response(
                        paper_id,
                        true,
                        false,
                        Some(url),
                        oa_url,
                        "已找到 PDF",
                        None,
                        Some(cache.pdf_checked_at),
                        Some(ensured.local_pdf),
                        &state,
                    ));
                }
                Err(error) => {
                    state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                    return Ok(favorite_response(
                        paper_id,
                        true,
                        false,
                        Some(url),
                        oa_url,
                        "已找到 PDF",
                        Some(error.to_string()),
                        Some(cache.pdf_checked_at),
                        None,
                        &state,
                    ));
                }
            }
        }
        state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
        let found = oa_url.is_some();
        let (message, download_error) = if found {
            (
                "已找到开放获取全文",
                "已找到开放获取全文，但未找到可下载的 PDF",
            )
        } else {
            ("未找到开放获取 PDF", "未找到开放获取 PDF")
        };
        Ok(favorite_response(
            paper_id,
            found,
            false,
            None,
            oa_url,
            message,
            Some(download_error.to_owned()),
            Some(cache.pdf_checked_at),
            None,
            &state,
        ))
    }

    /// Re-run the complete PDF acquisition chain once for a favorite paper
    /// and record the latest error without spending an automatic attempt.
    pub async fn retry_favorite_pdf_with_endpoints(
        &self,
        paper_id: &str,
        endpoints: &OpenAccessEndpoints,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        let mut response = self.acquire_favorite_pdf_once(paper_id, endpoints).await?;
        if response.local_pdf.is_some() {
            self.storage.clear_favorite_pdf_attempts(paper_id).await?;
            let state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
            apply_attempt_state(&mut response, &state);
            return Ok(response);
        }
        let error_message = response
            .download_error
            .clone()
            .unwrap_or_else(|| response.message.clone());
        let state = self
            .storage
            .record_favorite_pdf_attempt_failure(paper_id, false, &error_message)
            .await?;
        apply_attempt_state(&mut response, &state);
        Ok(response)
    }

    pub async fn retry_favorite_pdf(
        &self,
        paper_id: &str,
    ) -> Result<FavoritePdfResponse, PdfServiceError> {
        self.retry_favorite_pdf_with_endpoints(paper_id, &OpenAccessEndpoints::default())
            .await
    }

    /// Automatically fetch a favorite paper's PDF, retrying up to three times
    /// in total. Once exhausted, the state stays marked so the UI can offer a
    /// manual per-click retry.
    pub async fn auto_fetch_favorite_pdf_with_endpoints<F, P>(
        &self,
        paper_id: &str,
        endpoints: &OpenAccessEndpoints,
        retry_delay: Duration,
        is_cancelled: F,
        on_progress: P,
    ) -> Result<FavoritePdfAutoOutcome, PdfServiceError>
    where
        F: Fn() -> bool + Send + Sync,
        P: Fn(FavoritePdfProgress) + Send + Sync,
    {
        if !self
            .storage
            .pdf_auto_download_enabled()
            .await
            .unwrap_or(true)
        {
            return Ok(FavoritePdfAutoOutcome::AutoDisabled);
        }
        if is_cancelled() || !self.storage.is_favorite(paper_id).await? {
            return Ok(FavoritePdfAutoOutcome::Cancelled);
        }
        let info = match self.storage.paper_pdf_info(paper_id).await {
            Ok(info) => info,
            Err(StorageError::InvalidValue(_)) => {
                return Err(PdfServiceError::Validation(format!(
                    "未知的论文 id：'{paper_id}'"
                )));
            }
            Err(error) => return Err(PdfServiceError::Storage(error)),
        };
        let mut state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
        if let Some(existing) = self.local_pdf_for(paper_id).await? {
            self.storage.clear_favorite_pdf_attempts(paper_id).await?;
            state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
            return Ok(FavoritePdfAutoOutcome::Downloaded(favorite_response(
                paper_id,
                true,
                true,
                trimmed_value(info.pdf_url.as_deref()),
                trimmed_value(info.oa_url.as_deref()),
                "已找到 PDF",
                None,
                info.pdf_checked_at.clone(),
                Some(existing),
                &state,
            )));
        }
        if state.auto_exhausted {
            let response = favorite_response(
                paper_id,
                false,
                false,
                trimmed_value(info.pdf_url.as_deref()),
                trimmed_value(info.oa_url.as_deref()),
                "已自动尝试 3 次仍未能获取 PDF，可点击重试",
                state.last_error.clone(),
                info.pdf_checked_at.clone(),
                None,
                &state,
            );
            return Ok(FavoritePdfAutoOutcome::Exhausted(response));
        }
        on_progress(FavoritePdfProgress {
            paper_id: paper_id.to_owned(),
            phase: "started".to_owned(),
            attempt: state.attempts,
            max_attempts: state.max_attempts,
            message: "正在自动获取 PDF…".to_owned(),
            response: None,
            state: state.clone(),
        });
        while !state.auto_exhausted {
            if is_cancelled() || !self.storage.is_favorite(paper_id).await? {
                on_progress(FavoritePdfProgress {
                    paper_id: paper_id.to_owned(),
                    phase: "cancelled".to_owned(),
                    attempt: state.attempts,
                    max_attempts: state.max_attempts,
                    message: "已取消收藏，停止自动获取 PDF".to_owned(),
                    response: None,
                    state: state.clone(),
                });
                return Ok(FavoritePdfAutoOutcome::Cancelled);
            }
            let attempt_number = state.attempts + 1;
            on_progress(FavoritePdfProgress {
                paper_id: paper_id.to_owned(),
                phase: "attempting".to_owned(),
                attempt: attempt_number,
                max_attempts: state.max_attempts,
                message: format!(
                    "正在自动获取 PDF（第 {attempt_number}/{} 次）",
                    state.max_attempts
                ),
                response: None,
                state: state.clone(),
            });
            let result = self.acquire_favorite_pdf_once(paper_id, endpoints).await;
            if is_cancelled() || !self.storage.is_favorite(paper_id).await? {
                on_progress(FavoritePdfProgress {
                    paper_id: paper_id.to_owned(),
                    phase: "cancelled".to_owned(),
                    attempt: state.attempts,
                    max_attempts: state.max_attempts,
                    message: "已取消收藏，停止自动获取 PDF".to_owned(),
                    response: None,
                    state: state.clone(),
                });
                return Ok(FavoritePdfAutoOutcome::Cancelled);
            }
            let (mut response, error_message) = match result {
                Ok(response) if response.local_pdf.is_some() => {
                    self.storage.clear_favorite_pdf_attempts(paper_id).await?;
                    let new_state = self.storage.favorite_pdf_attempt_state(paper_id).await?;
                    let mut response = response;
                    apply_attempt_state(&mut response, &new_state);
                    on_progress(FavoritePdfProgress {
                        paper_id: paper_id.to_owned(),
                        phase: "ready".to_owned(),
                        attempt: attempt_number,
                        max_attempts: new_state.max_attempts,
                        message: "PDF 已自动下载到本地".to_owned(),
                        response: Some(response.clone()),
                        state: new_state,
                    });
                    return Ok(FavoritePdfAutoOutcome::Downloaded(response));
                }
                Ok(response) => {
                    let error_message = response
                        .download_error
                        .clone()
                        .unwrap_or_else(|| response.message.clone());
                    (response, error_message)
                }
                Err(error) => {
                    let error_message = error.to_string();
                    let fallback = favorite_response(
                        paper_id,
                        false,
                        false,
                        trimmed_value(info.pdf_url.as_deref()),
                        trimmed_value(info.oa_url.as_deref()),
                        error_message.clone(),
                        Some(error_message.clone()),
                        info.pdf_checked_at.clone(),
                        None,
                        &state,
                    );
                    (fallback, error_message)
                }
            };
            state = self
                .storage
                .record_favorite_pdf_attempt_failure(paper_id, true, &error_message)
                .await?;
            apply_attempt_state(&mut response, &state);
            if state.auto_exhausted {
                let message = format!(
                    "自动获取 PDF 失败（已尝试 {} 次）：{error_message}",
                    state.attempts
                );
                on_progress(FavoritePdfProgress {
                    paper_id: paper_id.to_owned(),
                    phase: "failed".to_owned(),
                    attempt: state.attempts,
                    max_attempts: state.max_attempts,
                    message: message.clone(),
                    response: Some(response.clone()),
                    state: state.clone(),
                });
                let mut response = response;
                response.message = message;
                return Ok(FavoritePdfAutoOutcome::Exhausted(response));
            }
            on_progress(FavoritePdfProgress {
                paper_id: paper_id.to_owned(),
                phase: "retrying".to_owned(),
                attempt: state.attempts,
                max_attempts: state.max_attempts,
                message: format!(
                    "第 {} 次获取失败，正在重试：{error_message}",
                    state.attempts
                ),
                response: None,
                state: state.clone(),
            });
            if !retry_delay.is_zero() {
                wait_retry_delay(retry_delay, &is_cancelled).await;
            }
        }
        unreachable!("loop returns when auto attempts are exhausted")
    }

    pub async fn auto_fetch_favorite_pdf<F, P>(
        &self,
        paper_id: &str,
        retry_delay: Duration,
        is_cancelled: F,
        on_progress: P,
    ) -> Result<FavoritePdfAutoOutcome, PdfServiceError>
    where
        F: Fn() -> bool + Send + Sync,
        P: Fn(FavoritePdfProgress) + Send + Sync,
    {
        self.auto_fetch_favorite_pdf_with_endpoints(
            paper_id,
            &OpenAccessEndpoints::default(),
            retry_delay,
            is_cancelled,
            on_progress,
        )
        .await
    }
}
