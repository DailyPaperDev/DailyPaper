use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use dailypaper_net::SharedClient;
use reqwest::{
    Client,
    header::{CONTENT_TYPE, REFERER},
    redirect::Policy,
};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::{MAX_REDIRECTS, PdfError, PdfErrorCategory, is_safe_url};

pub const DOWNLOAD_TIMEOUT_SECONDS: u64 = 12;
const USER_AGENT: &str = "DailyPaper/0.5.0 (open-access PDF downloader)";
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedPdf {
    pub size: u64,
    pub content_type: String,
}

/// Download an open-access PDF to `destination` atomically.
///
/// The temporary file lives next to the destination and is removed on any
/// failure, so a failed attempt never damages an existing local PDF.
pub async fn download_pdf(url: &str, destination: &Path) -> Result<DownloadedPdf, PdfError> {
    if !is_safe_url(url) {
        return Err(PdfError::new(
            "仅支持 http/https 的开放获取链接",
            PdfErrorCategory::Url,
        ));
    }
    download_pdf_with_policy(url, destination, true).await
}

pub async fn download_pdf_with_policy(
    url: &str,
    destination: &Path,
    enforce_url_policy: bool,
) -> Result<DownloadedPdf, PdfError> {
    download_pdf_with_policy_and_referrer(url, destination, enforce_url_policy, None).await
}

pub async fn download_pdf_with_policy_and_referrer(
    url: &str,
    destination: &Path,
    enforce_url_policy: bool,
    referrer: Option<&str>,
) -> Result<DownloadedPdf, PdfError> {
    if enforce_url_policy && !is_safe_url(url) {
        return Err(PdfError::new(
            "仅支持 http/https 的开放获取链接",
            PdfErrorCategory::Url,
        ));
    }
    let client = build_client(enforce_url_policy)?;
    let mut request = client.get(url.trim());
    if let Some(referrer) = safe_referrer(referrer) {
        request = request.header(REFERER, referrer);
    }
    let response = request.send().await.map_err(map_request_error)?;
    if !response.status().is_success() {
        return Err(PdfError::new(
            "下载失败，请稍后重试",
            PdfErrorCategory::Unknown,
        ));
    }
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if !content_type.is_empty()
        && !["pdf", "octet-stream", "binary"]
            .iter()
            .any(|token| content_type.contains(token))
    {
        return Err(PdfError::new(
            "响应不是 PDF 文件",
            PdfErrorCategory::ContentType,
        ));
    }
    if let Some(parent) = destination.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .await
            .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
    }
    let (temp_path, mut temp_file) = create_temp_file(destination).await?;
    let result = stream_to_file(response, &temp_path, &mut temp_file, destination).await;
    if result.is_err() {
        drop(temp_file);
        let _ = fs::remove_file(&temp_path).await;
    }
    result.map(|(size, content_type)| DownloadedPdf {
        size,
        content_type: if content_type.is_empty() {
            "application/pdf".to_owned()
        } else {
            content_type
        },
    })
}

fn build_client(enforce_url_policy: bool) -> Result<Client, PdfError> {
    Ok(SharedClient::new(move |builder| {
        let policy = Policy::custom(move |attempt| {
            if !redirect_allowed(
                attempt.previous().len(),
                attempt.url().as_str(),
                enforce_url_policy,
            ) {
                return attempt.error("redirect rejected");
            }
            attempt.follow()
        });
        builder
            .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECONDS))
            .redirect(policy)
            .user_agent(USER_AGENT)
    })
    .client())
}

fn safe_referrer(referrer: Option<&str>) -> Option<String> {
    let trimmed = referrer?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some(parsed.to_string())
}

pub fn redirect_allowed(previous_len: usize, next_url: &str, enforce_url_policy: bool) -> bool {
    previous_len <= MAX_REDIRECTS as usize && (!enforce_url_policy || is_safe_url(next_url))
}

fn map_request_error(error: reqwest::Error) -> PdfError {
    if error.is_timeout() {
        return PdfError::new("下载超时或网络不可用", PdfErrorCategory::Timeout);
    }
    if error.is_redirect() {
        return PdfError::new("重定向次数过多或目标不安全", PdfErrorCategory::Redirect);
    }
    PdfError::new("下载失败，请稍后重试", PdfErrorCategory::Unknown)
}

async fn create_temp_file(destination: &Path) -> Result<(PathBuf, fs::File), PdfError> {
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for _ in 0..32 {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".download-{}-{sequence}.part", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .await
        {
            Ok(file) => return Ok((temp_path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(PdfError::new("本地写入失败", PdfErrorCategory::Io));
            }
        }
    }
    Err(PdfError::new("本地写入失败", PdfErrorCategory::Io))
}

async fn stream_to_file(
    mut response: reqwest::Response,
    temp_path: &Path,
    temp_file: &mut fs::File,
    destination: &Path,
) -> Result<(u64, String), PdfError> {
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let mut total = 0u64;
    let mut header = Vec::with_capacity(5);
    let mut header_checked = false;
    while let Some(chunk) = response.chunk().await.map_err(map_request_error)? {
        if chunk.is_empty() {
            continue;
        }
        if !header_checked {
            let remaining = 5usize.saturating_sub(header.len());
            header.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            if header.len() >= 5 {
                if !crate::validate_pdf_header(&header) {
                    return Err(PdfError::new(
                        "下载内容不是有效 PDF",
                        PdfErrorCategory::Content,
                    ));
                }
                header_checked = true;
            }
        }
        temp_file
            .write_all(&chunk)
            .await
            .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
        total += chunk.len() as u64;
    }
    if total == 0 {
        return Err(PdfError::new("下载内容为空", PdfErrorCategory::Content));
    }
    if !header_checked && !crate::validate_pdf_header(&header) {
        return Err(PdfError::new(
            "下载内容不是有效 PDF",
            PdfErrorCategory::Content,
        ));
    }
    temp_file
        .flush()
        .await
        .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
    temp_file
        .sync_all()
        .await
        .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
    dailypaper_paths::set_private_file_permissions(temp_path)
        .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
    fs::rename(temp_path, destination)
        .await
        .map_err(|_| PdfError::new("本地写入失败", PdfErrorCategory::Io))?;
    Ok((total, content_type))
}
