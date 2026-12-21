//! Public paper-source collection domain: validated models, normalization
//! helpers and async Europe PMC / PubMed providers built on `reqwest`.
//!
//! Pure metadata normalization and de-duplication stay in `normalize`/`text`;
//! network I/O is isolated in `http` and `providers`.

mod config;
mod http;
mod models;
mod normalize;
mod providers;
mod service;
mod text;
pub mod time;

pub use config::{CollectorConfig, ConfigError, JournalGroups, SourceConfig};
pub use http::{CollectorHttpError, HttpFetcher, HttpOptions};
pub use models::{CollectedPaper, PaperLink, ProviderReport, TagRule};
pub use normalize::{
    auto_tags, dedup_keys, make_paper_id, normalize_doi, normalize_title, parse_date,
    require_abstract,
};
pub use providers::{
    CandidateInput, CollectRequest, EuropePmcProvider, PubMedProvider, build_candidate,
    extra_object, parse_pubmed_date_parts, resolve_journal,
};
pub use service::{
    CollectError, CollectOptions, CollectionWindow, RunReport, collect, deduplicate,
    resolve_window, resolve_window_at,
};
pub use text::{clean_text, html_to_text};
