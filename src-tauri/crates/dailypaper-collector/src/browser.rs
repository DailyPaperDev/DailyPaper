//! Browser-backed page fetching abstraction.
//!
//! `dailypaper-collector` stays independent from Tauri. Publisher page
//! rendering is provided by the Tauri WebView bridge in `dailypaper-api`,
//! while tests can inject a deterministic in-memory fetcher.

use std::{future::Future, pin::Pin};

use dailypaper_browser::{PageExtraction, PageMode, PublisherId};

pub const DEFAULT_BROWSER_PAGES: u32 = 2;
pub const MAX_BROWSER_PAGES: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserPageRequest {
    pub publisher: PublisherId,
    pub mode: PageMode,
    pub url: String,
    pub force_refresh: bool,
    pub max_pages: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserPageResult {
    pub publisher: PublisherId,
    pub mode: PageMode,
    pub url: String,
    pub final_url: String,
    pub extraction: PageExtraction,
}

pub trait BrowserPageFetcher: Send + Sync {
    fn fetch_page<'a>(
        &'a self,
        request: BrowserPageRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrowserPageResult, String>> + Send + 'a>>;
}
