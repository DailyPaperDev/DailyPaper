//! Local PDF capability: safe open-access URL policy, local file naming/path
//! validation, PDF header checks, async `reqwest` download and `pdf_oxide`
//! metadata / full-text Markdown parsing.

mod download;
mod fulltext;
mod fulltext_service;
mod index;
mod jats;
mod local;
mod lookup;
pub(crate) mod metadata;
mod paper_metadata;
mod resolver;
mod service;
mod sources;
mod url_policy;

pub use download::redirect_allowed;
pub use download::{DOWNLOAD_TIMEOUT_SECONDS, DownloadedPdf, download_pdf};
#[doc(hidden)]
pub use download::{download_pdf_with_policy, download_pdf_with_policy_and_referrer};
pub use fulltext::{ParsedPdf, PdfParseOptions, parse_pdf_to_markdown};
pub use fulltext_service::{
    CachedMarkdown, EuropePmcEndpoints, FULL_TEXT_UNAVAILABLE_MESSAGE, FullTextError,
    FullTextResult, FullTextService, MIN_FULL_TEXT_CHARS,
};
pub use index::{
    PDF_INDEX_DIRNAME, PdfImageRef, PdfIndexManifest, PdfIndexStore, PdfPageDocument, PdfPageIndex,
    PdfPassageMatch, PdfRegionContext, PdfSearchHit, PdfTextSpan, element_quads, page_v1_quad,
    page_v1_quads_for_region, pdf_rect_to_page_v1,
};
pub use jats::extract_jats_text;
pub use local::{
    AUTO_DOWNLOAD_SETTING, DEFAULT_AUTO_DOWNLOAD, is_safe_file_name, resolve_pdf_path,
    safe_file_name, validate_pdf_header,
};
pub use lookup::{
    OpenAccessEndpoints, OpenAccessLookup, lookup_open_access, lookup_open_access_with_endpoints,
};
pub use metadata::{PdfFileMetadata, extract_pdf_metadata};
pub use paper_metadata::{
    CrossrefEndpoints, MetadataLookup, encode_doi_path, extract_doi, lookup_metadata_by_doi,
    lookup_metadata_by_doi_with_endpoints, lookup_metadata_by_query,
    lookup_metadata_by_query_with_endpoints,
};
pub use resolver::{LandingPageResolution, looks_like_pdf_url, resolve_landing_page};
pub use service::{
    DownloadResponse, EnsureDownloadResult, FavoritePdfAutoOutcome, FavoritePdfProgress,
    FavoritePdfResponse, PdfService, PdfServiceError,
};
#[doc(hidden)]
pub use sources::deterministic_pdf_urls;
pub use sources::{
    PdfSourceCandidate, collect_auto_pdf_candidates, collect_pdf_candidates, dedupe_pdf_candidates,
};
pub use url_policy::{MAX_REDIRECTS, MAX_URL_LENGTH, is_safe_url};

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PdfErrorCategory {
    Url,
    Redirect,
    ContentType,
    Content,
    Timeout,
    Io,
    Path,
    NotFound,
    Parse,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfError {
    pub message: String,
    pub category: PdfErrorCategory,
}

impl PdfError {
    pub fn new(message: impl Into<String>, category: PdfErrorCategory) -> Self {
        Self {
            message: message.into(),
            category,
        }
    }
}

impl fmt::Display for PdfError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PdfError {}
