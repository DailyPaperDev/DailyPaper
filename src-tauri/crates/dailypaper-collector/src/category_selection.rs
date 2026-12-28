//! Shared models and helpers for persisted source subject-category selections.

use dailypaper_storage::StorageError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorCategoryGroup {
    pub id: String,
    pub categories: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorCategorySelection {
    pub ok: bool,
    pub available: Vec<String>,
    pub groups: Vec<CollectorCategoryGroup>,
    pub defaults: Vec<String>,
    pub selected: Vec<String>,
    pub max_selected: usize,
    pub modified: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CategorySelectionError {
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

pub fn sanitize_saved(values: &[String], available: &[String], max_selected: usize) -> Vec<String> {
    let mut selected = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        let Some(canonical) = available
            .iter()
            .find(|category| category.eq_ignore_ascii_case(value))
        else {
            continue;
        };
        if !selected.iter().any(|existing| existing == canonical) {
            selected.push(canonical.clone());
            if selected.len() >= max_selected {
                break;
            }
        }
    }
    selected
}

pub fn configured_or_default(
    configured: &[String],
    available: &[String],
    defaults: &[String],
    max_selected: usize,
) -> Vec<String> {
    let selected = sanitize_saved(configured, available, max_selected);
    if selected.is_empty() {
        sanitize_saved(defaults, available, max_selected)
    } else {
        selected
    }
}
