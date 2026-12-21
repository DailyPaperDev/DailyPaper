//! Storage-backed user collector configuration and schedule persistence.

use serde_json::{Map, Value, json};

use dailypaper_storage::{Storage, StorageError};

use crate::config::{CollectorConfig, CollectorSchedule, ConfigError, normalize_schedule_times};

pub const USER_CONFIG_PATH: &str = "config/collector.json";
pub const BUNDLED_COLLECTOR_CONFIG: &str = include_str!("../../../../../config/collector.json");

fn storage_read_error(error: StorageError) -> ConfigError {
    match error {
        StorageError::InvalidStoredData(_) => {
            ConfigError("collector 配置必须是合法 JSON".to_owned())
        }
        _ => ConfigError("无法读取采集配置".to_owned()),
    }
}

fn bundled_config_value() -> Result<Value, ConfigError> {
    serde_json::from_str(BUNDLED_COLLECTOR_CONFIG)
        .map_err(|_| ConfigError("collector 配置必须是合法 JSON".to_owned()))
}

pub async fn ensure_user_config(storage: &Storage) -> Result<(), ConfigError> {
    let path = storage
        .private_file_path(USER_CONFIG_PATH)
        .map_err(|_| ConfigError("无法读取采集配置".to_owned()))?;
    let exists = tokio::fs::try_exists(&path)
        .await
        .map_err(|_| ConfigError("无法读取采集配置".to_owned()))?;
    if exists {
        return Ok(());
    }
    let value = bundled_config_value()?;
    storage
        .write_private_json(USER_CONFIG_PATH, &value)
        .await
        .map_err(|_| ConfigError("无法读取采集配置".to_owned()))
}

pub async fn load_config(storage: &Storage) -> Result<CollectorConfig, ConfigError> {
    match storage.read_private_json(USER_CONFIG_PATH).await {
        Ok(Some(value)) => CollectorConfig::from_value(value),
        Ok(None) => CollectorConfig::from_json_str(BUNDLED_COLLECTOR_CONFIG),
        Err(error) => Err(storage_read_error(error)),
    }
}

pub async fn save_schedule_config(
    storage: &Storage,
    times: &[String],
    enabled: Option<bool>,
) -> Result<CollectorSchedule, ConfigError> {
    let normalized = normalize_schedule_times(times)?;
    let mut data = match storage.read_private_json(USER_CONFIG_PATH).await {
        Ok(Some(value)) if value.is_object() => value,
        Ok(Some(_)) => {
            return Err(ConfigError("collector 配置必须是 JSON 对象".to_owned()));
        }
        Ok(None) => bundled_config_value()?,
        Err(StorageError::InvalidStoredData(_)) => {
            return Err(ConfigError("无法读取采集配置".to_owned()));
        }
        Err(_) => return Err(ConfigError("无法读取采集配置".to_owned())),
    };
    let root = data
        .as_object_mut()
        .ok_or_else(|| ConfigError("collector 配置必须是 JSON 对象".to_owned()))?;
    let schedule = root
        .entry("schedule")
        .or_insert_with(|| Value::Object(Map::new()));
    if !schedule.is_object() {
        *schedule = Value::Object(Map::new());
    }
    let schedule = schedule
        .as_object_mut()
        .ok_or_else(|| ConfigError("无法读取采集配置".to_owned()))?;
    let enabled = enabled.unwrap_or_else(|| {
        schedule
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    });
    let hour = normalized
        .first()
        .and_then(|value| value.split(':').next())
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(6);
    schedule.insert("times".to_owned(), json!(normalized));
    schedule.insert("hour".to_owned(), json!(hour));
    schedule.insert("enabled".to_owned(), json!(enabled));
    storage
        .write_private_json(USER_CONFIG_PATH, &data)
        .await
        .map_err(|_| ConfigError("保存采集配置失败".to_owned()))?;
    Ok(CollectorSchedule {
        enabled,
        times: normalized,
        hour,
    })
}
