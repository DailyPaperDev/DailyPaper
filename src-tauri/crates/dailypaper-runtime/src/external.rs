//! Safe external URL validation and system browser launching.

use dailypaper_core::{AppError, AppResult};
use url::Url;

const MAX_URL_LENGTH: usize = 4096;

/// A validated external URL that only allows credential-free HTTP(S) links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalUrl(String);

impl ExternalUrl {
    pub fn parse(raw: &str) -> AppResult<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.len() > MAX_URL_LENGTH
            || trimmed.chars().any(char::is_control)
        {
            return Err(AppError::InvalidInput);
        }
        let parsed = Url::parse(trimmed).map_err(|_| AppError::InvalidInput)?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err(AppError::InvalidInput);
        }
        Ok(Self(parsed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Opens a validated URL with the system default browser without waiting.
pub fn open_external_url(url: &ExternalUrl) -> AppResult<()> {
    open::that_detached(url.as_str()).map_err(|_| AppError::Unavailable)
}
