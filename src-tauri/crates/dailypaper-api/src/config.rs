//! Configuration-center IPC commands backed by `config/app.json`.

use std::sync::Arc;

use dailypaper_collector::CollectorManager;
use dailypaper_core::{AppConfig, ConfigCenter};
use dailypaper_storage::Storage;
use tauri::State;

pub const APP_CONFIG_PATH: &str = "config/app.json";

/// Load the persisted configuration, falling back to defaults when missing or
/// unusable. Invalid stored values are normalized by the configuration center.
pub async fn load_app_config(storage: &Storage) -> AppConfig {
    match storage.read_private_json(APP_CONFIG_PATH).await {
        Ok(Some(value)) => serde_json::from_value::<AppConfig>(value)
            .ok()
            .and_then(|config| config.normalized().ok())
            .unwrap_or_default(),
        _ => AppConfig::default(),
    }
}

#[tauri::command]
pub fn get_app_config(center: State<'_, ConfigCenter>) -> AppConfig {
    center.snapshot()
}

#[tauri::command]
pub async fn save_app_config(
    storage: State<'_, Storage>,
    center: State<'_, ConfigCenter>,
    collector: State<'_, Arc<CollectorManager>>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let normalized = config.normalized().map_err(|error| error.to_string())?;
    collector
        .apply_preferences(
            normalized.collector.concurrency,
            normalized.collector.max_per_source,
            &normalized.collector.sources,
        )
        .await
        .map_err(|error| error.to_string())?;
    let value =
        serde_json::to_value(&normalized).map_err(|error| format!("序列化配置失败：{error}"))?;
    storage
        .write_private_json(APP_CONFIG_PATH, &value)
        .await
        .map_err(|error| format!("保存配置失败：{error}"))?;
    center
        .replace(normalized)
        .map_err(|error| error.to_string())
}
