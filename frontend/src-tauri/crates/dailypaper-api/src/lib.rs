//! Typed Tauri IPC commands exposed to the Vue frontend.
//!
//! Commands in this crate are thin adapters: they validate/serialize inputs,
//! call the stable runtime/storage/feature APIs and map errors to safe strings.

mod import;
mod runtime;
mod storage;

pub use import::{import_legacy_data, inspect_legacy_data};
pub use runtime::get_runtime_info;
pub use storage::get_bootstrap;
