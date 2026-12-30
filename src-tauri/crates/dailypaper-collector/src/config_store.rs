//! Storage-backed user collector configuration and schedule persistence.

use serde_json::{Map, Value, json};

use dailypaper_storage::{Storage, StorageError};

use crate::config::{
    CollectorConfig, CollectorSchedule, ConfigError, SourceConfig, normalize_schedule_times,
};

pub const USER_CONFIG_PATH: &str = "config/collector.json";
pub const BUNDLED_COLLECTOR_CONFIG: &str = include_str!("../../../../config/collector.json");
const CURRENT_CONFIG_VERSION: u64 = 7;
const V6_ISSN_JOURNALS: [&str; 11] = [
    "Nature Neuroscience",
    "Nature Immunology",
    "Nature Plants",
    "Nature Protocols",
    "Immunity",
    "Neuron",
    "Plant Cell",
    "Annual Review of Genetics",
    "Annual Review of Genomics and Human Genetics",
    "Nature Structural & Molecular Biology",
    "Science Signaling",
];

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

/// Return the bundled source block for `name` so callers can recover when a
/// persisted user configuration predates a newly added source.
pub fn default_source_config(name: &str) -> Option<SourceConfig> {
    let value = bundled_config_value().ok()?;
    let source = value.get("sources")?.get(name)?.clone();
    serde_json::from_value(source).ok()
}

fn upgrade_config_value(value: &mut Value) -> Result<bool, ConfigError> {
    if !value.is_object() {
        return Ok(false);
    }
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(1);
    if version >= CURRENT_CONFIG_VERSION {
        return Ok(false);
    }
    let default_sources = bundled_config_value()?
        .get("sources")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let root = value
        .as_object_mut()
        .ok_or_else(|| ConfigError("collector 配置必须是 JSON 对象".to_owned()))?;
    let mut changed = false;
    match root.get_mut("sources") {
        Some(Value::Object(sources)) => {
            if version < 2
                && let Some(source) = default_sources.get("biorxiv")
                && !sources.contains_key("biorxiv")
            {
                sources.insert("biorxiv".to_owned(), source.clone());
                changed = true;
            }
            if version < 4 {
                for name in ["arxiv", "biorxiv"] {
                    let Some(default_source) = default_sources.get(name) else {
                        continue;
                    };
                    match sources.get_mut(name) {
                        Some(Value::Object(existing)) => {
                            if !existing.contains_key("categories")
                                && let Some(categories) = default_source.get("categories")
                            {
                                existing.insert("categories".to_owned(), categories.clone());
                                changed = true;
                            }
                        }
                        Some(_) => {}
                        None => {
                            sources.insert(name.to_owned(), default_source.clone());
                            changed = true;
                        }
                    }
                }
            }
            if version < 7 {
                for name in ["openalex", "frontiers", "mdpi"] {
                    let Some(default_source) = default_sources.get(name) else {
                        continue;
                    };
                    let fields: &[&str] = if name == "openalex" {
                        &["baseUrl", "journals"]
                    } else {
                        &["baseUrl", "journalUrls", "maxPages"]
                    };
                    match sources.get_mut(name) {
                        Some(Value::Object(existing)) => {
                            if let Some(object) = default_source.as_object() {
                                for field in fields {
                                    if !existing.contains_key(*field)
                                        && let Some(value) = object.get(*field)
                                    {
                                        existing.insert((*field).to_owned(), value.clone());
                                        changed = true;
                                    }
                                }
                            }
                        }
                        Some(_) => {}
                        None => {
                            sources.insert(name.to_owned(), default_source.clone());
                            changed = true;
                        }
                    }
                }
            }
        }
        Some(_) => return Ok(false),
        None => {
            root.insert("sources".to_owned(), Value::Object(default_sources));
            changed = true;
        }
    }
    if version < 5 {
        let bundled = bundled_config_value()?;
        let default_extended: Vec<String> = bundled
            .pointer("/journals/extended")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let default_issns = bundled
            .get("journalIssns")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let known: Vec<String> = ["core", "extended"]
            .into_iter()
            .filter_map(|key| {
                root.get("journals")
                    .and_then(Value::as_object)
                    .and_then(|journals| journals.get(key))
                    .and_then(Value::as_array)
            })
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let added: Vec<String> = default_extended
            .into_iter()
            .filter(|name| !known.contains(name))
            .collect();
        if !added.is_empty() {
            let mut added_journals = false;
            if let Some(extended) = root
                .get_mut("journals")
                .and_then(Value::as_object_mut)
                .and_then(|journals| journals.get_mut("extended"))
                .and_then(Value::as_array_mut)
            {
                for name in &added {
                    extended.push(Value::String(name.clone()));
                    changed = true;
                }
                added_journals = true;
            }
            if added_journals
                && let Some(issns) = root.get_mut("journalIssns").and_then(Value::as_object_mut)
            {
                for name in &added {
                    if let Some(value) = default_issns.get(name)
                        && !issns.contains_key(name)
                    {
                        issns.insert(name.clone(), value.clone());
                        changed = true;
                    }
                }
            }
        }
    }
    if version < 7 {
        let bundled = bundled_config_value()?;
        let default_issns = bundled
            .get("journalIssns")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let tracked: Vec<String> = ["core", "extended"]
            .into_iter()
            .filter_map(|key| {
                root.get("journals")
                    .and_then(Value::as_object)
                    .and_then(|journals| journals.get(key))
                    .and_then(Value::as_array)
            })
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let issns = root
            .entry("journalIssns")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(issns) = issns.as_object_mut() {
            for name in V6_ISSN_JOURNALS {
                if !tracked.iter().any(|tracked| tracked == name) && !issns.contains_key(name) {
                    continue;
                }
                if let Some(correct) = default_issns.get(name)
                    && issns.get(name) != Some(correct)
                {
                    issns.insert(name.to_owned(), correct.clone());
                    changed = true;
                }
            }
        }
    }
    if root.get("version").and_then(Value::as_u64) != Some(CURRENT_CONFIG_VERSION) {
        root.insert("version".to_owned(), json!(CURRENT_CONFIG_VERSION));
        changed = true;
    }
    Ok(changed)
}

pub async fn ensure_user_config(storage: &Storage) -> Result<(), ConfigError> {
    let path = storage
        .private_file_path(USER_CONFIG_PATH)
        .map_err(|_| ConfigError("无法读取采集配置".to_owned()))?;
    let exists = tokio::fs::try_exists(&path)
        .await
        .map_err(|_| ConfigError("无法读取采集配置".to_owned()))?;
    if exists {
        if let Ok(Some(mut value)) = storage.read_private_json(USER_CONFIG_PATH).await
            && upgrade_config_value(&mut value)?
        {
            storage
                .write_private_json(USER_CONFIG_PATH, &value)
                .await
                .map_err(|_| ConfigError("保存采集配置失败".to_owned()))?;
        }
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
        Ok(Some(mut value)) => {
            upgrade_config_value(&mut value)?;
            CollectorConfig::from_value(value)
        }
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

/// Persist collector orchestration preferences (concurrency, per-source limit
/// and enabled source switches) without disturbing the rest of the user config.
pub async fn save_collector_preferences_config(
    storage: &Storage,
    concurrency: usize,
    max_per_source: usize,
    enabled_sources: &std::collections::BTreeMap<String, bool>,
) -> Result<(), ConfigError> {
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
    root.insert("concurrency".to_owned(), json!(concurrency));
    root.insert("maxPerSource".to_owned(), json!(max_per_source));
    let sources = root
        .entry("sources")
        .or_insert_with(|| Value::Object(Map::new()));
    if !sources.is_object() {
        *sources = Value::Object(Map::new());
    }
    let sources = sources
        .as_object_mut()
        .ok_or_else(|| ConfigError("无法读取采集配置".to_owned()))?;
    let default_sources = bundled_config_value()
        .ok()
        .and_then(|value| value.get("sources").cloned())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for (name, enabled) in enabled_sources {
        let entry = sources.entry(name.clone()).or_insert_with(|| {
            let mut source = default_sources
                .get(name)
                .cloned()
                .unwrap_or_else(|| json!({ "enabled": *enabled, "baseUrl": "" }));
            if let Some(object) = source.as_object_mut() {
                object.insert("enabled".to_owned(), json!(*enabled));
            }
            source
        });
        if let Some(object) = entry.as_object_mut() {
            object.insert("enabled".to_owned(), json!(*enabled));
        }
    }
    storage
        .write_private_json(USER_CONFIG_PATH, &data)
        .await
        .map_err(|_| ConfigError("保存采集配置失败".to_owned()))?;
    Ok(())
}
