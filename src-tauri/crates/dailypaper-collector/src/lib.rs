//! Public paper-source collection domain: validated models, normalization
//! helpers and async Europe PMC / PubMed providers built on `reqwest`.
//!
//! Pure metadata normalization and de-duplication stay in `normalize`/`text`;
//! network I/O is isolated in `http` and `providers`.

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

pub use config::{
    CollectorConfig, CollectorSchedule, ConfigError, JournalGroups, MAX_SCHEDULE_TIMES,
    SourceConfig, normalize_schedule_times,
};
pub use config_store::{
    BUNDLED_COLLECTOR_CONFIG, USER_CONFIG_PATH, ensure_user_config, load_config,
    save_collector_preferences_config, save_schedule_config,
};
pub use http::{CollectorHttpError, HttpFetcher, HttpOptions};
pub use journal_selection::{
    CollectorJournalGroups, CollectorJournals, JournalSelectionError, get_journals, save_journals,
};
pub use models::{CollectedPaper, PaperLink, ProviderReport, TagRule};
pub use normalize::{
    auto_tags, dedup_keys, make_paper_id, normalize_doi, normalize_title, parse_date,
    require_abstract,
};
pub use progress::{
    COLLECTOR_PROGRESS_EVENT, CollectionProgress, ProgressListener, ProgressSnapshot,
    SourceProgress,
};
pub use providers::{
    BioRxivProvider, CandidateInput, CollectRequest, EuropePmcProvider, PubMedProvider,
    build_candidate, extra_object, parse_pubmed_date_parts, resolve_journal,
};
pub use scheduler::{
    CollectorManager, CollectorScheduleResponse, CollectorScheduleStatus, CollectorStatus,
    SchedulerError, TriggerResult, is_due, latest_due_slot, next_run_at, schedule_state,
};
pub use service::{
    CollectError, CollectOptions, CollectRange, CollectionWindow, MAX_COLLECT_RANGE_DAYS,
    ResolvedCollectRange, RunReport, collect, collect_with_progress, deduplicate, resolve_window,
    resolve_window_at,
};
pub use state::{
    CollectorHistory, CollectorState, JOURNALS_PATH, STAGING_PATH, STATE_PATH, history,
    load_journal_selection, load_state, merge_seen_keys, save_journal_selection, save_state,
    write_staging,
};
pub use text::{clean_text, html_to_text};
