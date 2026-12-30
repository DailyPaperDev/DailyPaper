//! Public paper-source collection domain: validated models, normalization
//! helpers and async Europe PMC / PubMed / bioRxiv / arXiv / OpenAlex providers
//! built on `reqwest`.
//!
//! Pure metadata normalization and de-duplication stay in `normalize`/`text`;
//! network I/O is isolated in `http` and `providers`.

mod arxiv_categories;
mod arxiv_selection;
mod biorxiv_categories;
mod biorxiv_selection;
mod browser;
mod category_selection;
mod config;
mod config_store;
mod http;
mod journal_selection;
mod models;
mod normalize;
mod progress;
mod providers;
mod scheduler;
mod service;
mod state;
mod text;
pub mod time;

pub use arxiv_categories::{
    ArxivCategoryGroup, DEFAULT_ARXIV_CATEGORIES, MAX_SELECTED_ARXIV_CATEGORIES,
    all_arxiv_categories, arxiv_category_groups, default_arxiv_categories,
    normalize_arxiv_categories,
};
pub use arxiv_selection::{
    ArxivCategorySelectionError, CollectorArxivCategories, get_arxiv_categories,
    save_arxiv_categories,
};
pub use biorxiv_categories::{
    BIORXIV_CATEGORIES, DEFAULT_BIORXIV_CATEGORIES, MAX_SELECTED_BIORXIV_CATEGORIES,
    all_biorxiv_categories, biorxiv_category_groups, default_biorxiv_categories,
    normalize_biorxiv_categories,
};
pub use biorxiv_selection::{
    BiorxivCategorySelectionError, CollectorBiorxivCategories, get_biorxiv_categories,
    save_biorxiv_categories,
};
pub use browser::{
    BrowserPageFetcher, BrowserPageRequest, BrowserPageResult, DEFAULT_BROWSER_PAGES,
    MAX_BROWSER_PAGES,
};
pub use category_selection::{CollectorCategoryGroup, CollectorCategorySelection};
pub use config::{
    CollectorConfig, CollectorSchedule, ConfigError, DEFAULT_OPENALEX_JOURNALS, JournalGroups,
    MAX_SCHEDULE_TIMES, SourceConfig, default_openalex_journals, normalize_schedule_times,
};
pub use config_store::{
    BUNDLED_COLLECTOR_CONFIG, USER_CONFIG_PATH, default_source_config, ensure_user_config,
    load_config, save_collector_preferences_config, save_schedule_config,
};
pub use dailypaper_storage::PaperLink;
pub use http::{CollectorHttpError, HttpFetcher, HttpOptions};
pub use journal_selection::{
    CollectorJournalGroups, CollectorJournals, JournalSelectionError, get_journals, save_journals,
};
pub use models::{CollectedPaper, ProviderReport, TagRule};
pub use normalize::{
    auto_tags, dedup_keys, make_paper_id, normalize_doi, normalize_title, parse_date,
    require_abstract,
};
pub use progress::{
    COLLECTOR_PROGRESS_EVENT, CollectionProgress, ProgressListener, ProgressSnapshot,
    SourceProgress,
};
pub use providers::{
    ArxivProvider, BioRxivProvider, BrowserProvider, CandidateInput, CollectRequest,
    EuropePmcProvider, OpenAlexProvider, PubMedProvider, build_candidate,
    build_supplemental_candidate, extra_object, parse_pubmed_date_parts, resolve_journal,
};
pub use scheduler::{
    CollectorManager, CollectorScheduleResponse, CollectorScheduleStatus, CollectorStatus,
    SchedulerError, TriggerResult, is_due, latest_due_slot, next_run_at, schedule_state,
};
pub use service::{
    CollectError, CollectOptions, CollectRange, CollectionWindow, KNOWN_SOURCE_IDS, KNOWN_SOURCES,
    MAX_COLLECT_RANGE_DAYS, ResolvedCollectRange, RunReport, collect, collect_with_progress,
    collect_with_progress_and_browser, is_known_source, resolve_window, resolve_window_at,
};
pub use state::{
    ARXIV_CATEGORIES_PATH, BIORXIV_CATEGORIES_PATH, CollectorState, JOURNALS_PATH, STAGING_PATH,
    STATE_PATH, load_arxiv_category_selection, load_biorxiv_category_selection,
    load_journal_selection, load_state, merge_seen_keys, save_arxiv_category_selection,
    save_biorxiv_category_selection, save_journal_selection, save_state, write_staging,
};
pub use text::{clean_text, html_to_text};
