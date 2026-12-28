//! Collector state, journal selection and staging files stored under the
//! data directory through `dailypaper-storage`.

use dailypaper_storage::{Storage, StorageError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::time::utc_now;

pub const STATE_PATH: &str = "collector-state.json";
pub const JOURNALS_PATH: &str = "collector-journals.json";
pub const ARXIV_CATEGORIES_PATH: &str = "collector-arxiv-categories.json";
pub const BIORXIV_CATEGORIES_PATH: &str = "collector-biorxiv-categories.json";
pub const STAGING_PATH: &str = "collector/latest.json";
const MAX_SEEN_KEYS: usize = 20_000;

fn default_version() -> u32 {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub last_run_at: Option<String>,
    #[serde(default)]
    pub runs: Vec<Value>,
    #[serde(default)]
    pub seen_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Default for CollectorState {
    fn default() -> Self {
        Self {
            version: 1,
            last_run_at: None,
            runs: Vec::new(),
            seen_keys: Vec::new(),
            last_error: None,
        }
    }
}

pub async fn load_state(storage: &Storage) -> CollectorState {
    let Ok(Some(value)) = storage.read_private_json(STATE_PATH).await else {
        return CollectorState::default();
    };
    serde_json::from_value(value).unwrap_or_default()
}

pub async fn save_state(storage: &Storage, state: &CollectorState) -> Result<(), StorageError> {
    let value = serde_json::to_value(state)?;
    storage.write_private_json(STATE_PATH, &value).await
}

pub async fn write_staging(storage: &Storage, payload: &Value) -> Result<String, StorageError> {
    storage.write_private_json(STAGING_PATH, payload).await?;
    let path = storage.private_file_path(STAGING_PATH)?;
    Ok(path.to_string_lossy().into_owned())
}

pub async fn load_journal_selection(storage: &Storage) -> Option<Vec<String>> {
    let value = storage.read_private_json(JOURNALS_PATH).await.ok()??;
    let journals = value.get("journals")?.as_array()?;
    Some(
        journals
            .iter()
            .map(|item| match item {
                Value::String(text) => text.trim().to_owned(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .filter(|name| !name.is_empty())
            .collect(),
    )
}

pub async fn save_journal_selection(
    storage: &Storage,
    journals: &[String],
) -> Result<(), StorageError> {
    let value = json!({
        "version": 1,
        "updatedAt": utc_now(),
        "journals": journals
            .iter()
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>(),
    });
    storage.write_private_json(JOURNALS_PATH, &value).await
}

async fn load_category_selection(storage: &Storage, path: &str) -> Option<Vec<String>> {
    let value = storage.read_private_json(path).await.ok()??;
    let categories = value.get("categories")?.as_array()?;
    Some(
        categories
            .iter()
            .map(|item| match item {
                Value::String(text) => text.trim().to_owned(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .filter(|category| !category.is_empty())
            .collect(),
    )
}

async fn save_category_selection(
    storage: &Storage,
    path: &str,
    categories: &[String],
) -> Result<(), StorageError> {
    let value = json!({
        "version": 1,
        "updatedAt": utc_now(),
        "categories": categories
            .iter()
            .map(|category| category.trim())
            .filter(|category| !category.is_empty())
            .collect::<Vec<_>>(),
    });
    storage.write_private_json(path, &value).await
}

pub async fn load_arxiv_category_selection(storage: &Storage) -> Option<Vec<String>> {
    load_category_selection(storage, ARXIV_CATEGORIES_PATH).await
}

pub async fn save_arxiv_category_selection(
    storage: &Storage,
    categories: &[String],
) -> Result<(), StorageError> {
    save_category_selection(storage, ARXIV_CATEGORIES_PATH, categories).await
}

pub async fn load_biorxiv_category_selection(storage: &Storage) -> Option<Vec<String>> {
    load_category_selection(storage, BIORXIV_CATEGORIES_PATH).await
}

pub async fn save_biorxiv_category_selection(
    storage: &Storage,
    categories: &[String],
) -> Result<(), StorageError> {
    save_category_selection(storage, BIORXIV_CATEGORIES_PATH, categories).await
}

pub fn merge_seen_keys(state: &mut CollectorState, keys: impl IntoIterator<Item = String>) {
    for key in keys {
        if !state.seen_keys.iter().any(|existing| existing == &key) {
            state.seen_keys.push(key);
        }
    }
    if state.seen_keys.len() > MAX_SEEN_KEYS {
        let overflow = state.seen_keys.len() - MAX_SEEN_KEYS;
        state.seen_keys.drain(..overflow);
    }
}
