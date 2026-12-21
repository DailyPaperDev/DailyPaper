//! Typed Tauri IPC commands exposed to the Vue frontend.
//!
//! Commands in this crate are thin adapters: they validate/serialize inputs,
//! call the stable runtime/storage/feature APIs and map errors to safe strings.

mod ai;
mod collector;
mod import;
mod runtime;
mod storage;

pub use ai::{
    AiOperationLocks, create_ai_provider, delete_ai_provider, get_ai_features, get_ai_providers,
    get_ai_settings, save_ai_features, save_ai_settings, set_default_ai_provider, test_ai_provider,
    translate_paper, update_ai_provider,
};
pub use collector::{
    get_collector_history, get_collector_journals, get_collector_schedule, get_collector_status,
    save_collector_journals, trigger_collect, update_collector_schedule,
};
pub use import::{import_legacy_data, inspect_legacy_data};
pub use runtime::get_runtime_info;
pub use storage::get_bootstrap;
