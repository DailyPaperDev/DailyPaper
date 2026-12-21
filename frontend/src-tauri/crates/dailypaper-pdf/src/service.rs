//! PDF library orchestration: idempotent downloads, local PDF records,
//! favorite PDF lookup with optional auto-download and per-paper locks.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};

use dailypaper_storage::{LocalPdfRecord, LocalPdfUpdate, Storage, StorageError};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::{
    PdfError, PdfErrorCategory,
    download::download_pdf_with_policy,
    is_safe_url,
    local::{resolve_pdf_path, safe_file_name},
    lookup::{OpenAccessEndpoints, lookup_open_access_with_endpoints},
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
}

pub struct PdfService {
    storage: Arc<Storage>,
    pdf_dir: RwLock<PathBuf>,
    enforce_url_policy: bool,
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl PdfService {
    pub fn new(storage: Arc<Storage>, pdf_dir: impl Into<PathBuf>) -> Self {
        Self::new_with_policy(storage, pdf_dir, true)
    }

    #[doc(hidden)]
    pub fn new_with_policy(
        storage: Arc<Storage>,
        pdf_dir: impl Into<PathBuf>,
        enforce_url_policy: bool,
    ) -> Self {
        Self {
            storage,
            pdf_dir: RwLock::new(pdf_dir.into()),
            enforce_url_policy,
            locks: Mutex::new(HashMap::new()),
        }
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
        *self
            .pdf_dir
            .write()
            .unwrap_or_else(|error| error.into_inner()) = directory;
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

    pub async fn read_local_pdf(&self, paper_id: &str) -> Result<Vec<u8>, PdfServiceError> {
        let path = self.verified_local_pdf_path(paper_id).await?;
        tokio::fs::read(path)
            .await
            .map_err(|_| PdfServiceError::NotFound("本地 PDF 无法读取".to_owned()))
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
        Ok(FavoritePdfResponse {
            ok: true,
            found,
            cached: true,
            paper_id: paper_id.to_owned(),
            pdf_url,
            oa_url,
            message,
            download_error,
            pdf_checked_at,
            local_pdf,
        })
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
}
