//! Collector journal filter selection shared by settings and collection runs.

use std::collections::BTreeSet;

use dailypaper_storage::{Storage, StorageError};
use serde::{Deserialize, Serialize};

use crate::{config::CollectorConfig, state};

const MAX_SELECTED_JOURNALS: usize = 200;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorJournalGroups {
    pub core: Vec<String>,
    pub extended: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorJournals {
    pub ok: bool,
    pub available: Vec<String>,
    pub groups: CollectorJournalGroups,
    pub selected: Vec<String>,
    pub modified: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalSelectionError {
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

fn groups(config: &CollectorConfig) -> CollectorJournalGroups {
    CollectorJournalGroups {
        core: config.journals.core.clone(),
        extended: config.journals.extended.clone(),
    }
}

pub async fn get_journals(storage: &Storage, config: &CollectorConfig) -> CollectorJournals {
    let available = config.all_journals();
    let saved = state::load_journal_selection(storage).await;
    let modified = saved.is_some();
    let selected = match saved {
        None => available.clone(),
        Some(saved) => saved
            .into_iter()
            .filter(|name| available.contains(name))
            .collect(),
    };
    CollectorJournals {
        ok: true,
        available,
        groups: groups(config),
        selected,
        modified,
    }
}

pub async fn save_journals(
    storage: &Storage,
    config: &CollectorConfig,
    journals: &[String],
) -> Result<CollectorJournals, JournalSelectionError> {
    let available = config.all_journals();
    let available_set: BTreeSet<&str> = available.iter().map(String::as_str).collect();
    let mut cleaned: Vec<String> = Vec::new();
    for raw in journals {
        let name = raw.trim();
        if !name.is_empty() && !cleaned.iter().any(|existing| existing == name) {
            cleaned.push(name.to_owned());
        }
    }
    let unknown = cleaned
        .iter()
        .filter(|name| !available_set.contains(name.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if !unknown.is_empty() {
        return Err(JournalSelectionError::Validation(format!(
            "未知期刊：{}",
            unknown.join(", ")
        )));
    }
    if cleaned.len() > MAX_SELECTED_JOURNALS {
        return Err(JournalSelectionError::Validation(format!(
            "期刊数量不能超过 {MAX_SELECTED_JOURNALS}"
        )));
    }
    state::save_journal_selection(storage, &cleaned).await?;
    Ok(CollectorJournals {
        ok: true,
        available,
        groups: groups(config),
        selected: cleaned,
        modified: true,
    })
}
