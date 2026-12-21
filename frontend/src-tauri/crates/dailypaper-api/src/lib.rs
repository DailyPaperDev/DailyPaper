//! Typed Tauri IPC commands exposed to the Vue frontend.
//!
//! Commands in this crate are thin adapters: they validate/serialize inputs,
//! call the stable runtime/storage/feature APIs and map errors to safe strings.

mod collector;
mod import;
mod runtime;
mod storage;

pub use collector::{
    get_collector_history, get_collector_journals, get_collector_schedule, get_collector_status,
    save_collector_journals, trigger_collect, update_collector_schedule,
};
pub use import::{import_legacy_data, inspect_legacy_data};
pub use runtime::get_runtime_info;
pub use storage::get_bootstrap;
