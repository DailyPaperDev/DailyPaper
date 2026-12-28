//! Persisted bioRxiv subject-area selection shared by settings, onboarding
//! and collection runs.

use dailypaper_storage::Storage;

use crate::{
    biorxiv_categories::{
        MAX_SELECTED_BIORXIV_CATEGORIES, all_biorxiv_categories, biorxiv_category_groups,
        default_biorxiv_categories, normalize_biorxiv_categories,
    },
    category_selection::{CollectorCategorySelection, configured_or_default, sanitize_saved},
    config::CollectorConfig,
    state,
};

pub use crate::category_selection::CategorySelectionError as BiorxivCategorySelectionError;
pub type CollectorBiorxivCategories = CollectorCategorySelection;

pub async fn get_biorxiv_categories(
    storage: &Storage,
    config: &CollectorConfig,
) -> CollectorBiorxivCategories {
    let available = all_biorxiv_categories();
    let groups = biorxiv_category_groups();
    let defaults = default_biorxiv_categories();
    let saved = state::load_biorxiv_category_selection(storage).await;
    let modified = saved.is_some();
    let selected = match saved {
        Some(values) => {
            let sanitized = sanitize_saved(&values, &available, MAX_SELECTED_BIORXIV_CATEGORIES);
            if sanitized.is_empty() {
                configured_or_default(
                    config.biorxiv_categories(),
                    &available,
                    &defaults,
                    MAX_SELECTED_BIORXIV_CATEGORIES,
                )
            } else {
                sanitized
            }
        }
        None => configured_or_default(
            config.biorxiv_categories(),
            &available,
            &defaults,
            MAX_SELECTED_BIORXIV_CATEGORIES,
        ),
    };
    CollectorBiorxivCategories {
        ok: true,
        available,
        groups,
        defaults,
        selected,
        max_selected: MAX_SELECTED_BIORXIV_CATEGORIES,
        modified,
    }
}

pub async fn save_biorxiv_categories(
    storage: &Storage,
    categories: &[String],
) -> Result<CollectorBiorxivCategories, BiorxivCategorySelectionError> {
    let selected = normalize_biorxiv_categories(categories)
        .map_err(|error| BiorxivCategorySelectionError::Validation(error.to_string()))?;
    if selected.is_empty() {
        return Err(BiorxivCategorySelectionError::Validation(
            "至少选择一个 bioRxiv 分区".to_owned(),
        ));
    }
    state::save_biorxiv_category_selection(storage, &selected).await?;
    Ok(CollectorBiorxivCategories {
        ok: true,
        available: all_biorxiv_categories(),
        groups: biorxiv_category_groups(),
        defaults: default_biorxiv_categories(),
        selected,
        max_selected: MAX_SELECTED_BIORXIV_CATEGORIES,
        modified: true,
    })
}
