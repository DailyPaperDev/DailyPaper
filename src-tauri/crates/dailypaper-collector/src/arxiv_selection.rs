//! Persisted arXiv subject-category selection shared by settings, onboarding
//! and collection runs.

use dailypaper_storage::Storage;

use crate::{
    arxiv_categories::{
        MAX_SELECTED_ARXIV_CATEGORIES, all_arxiv_categories, arxiv_category_groups,
        default_arxiv_categories, normalize_arxiv_categories,
    },
    category_selection::{CollectorCategorySelection, configured_or_default, sanitize_saved},
    config::CollectorConfig,
    state,
};

pub use crate::category_selection::CategorySelectionError as ArxivCategorySelectionError;
pub type CollectorArxivCategories = CollectorCategorySelection;

pub async fn get_arxiv_categories(
    storage: &Storage,
    config: &CollectorConfig,
) -> CollectorArxivCategories {
    let available = all_arxiv_categories();
    let groups = arxiv_category_groups();
    let defaults = default_arxiv_categories();
    let saved = state::load_arxiv_category_selection(storage).await;
    let modified = saved.is_some();
    let selected = match saved {
        Some(values) => {
            let sanitized = sanitize_saved(&values, &available, MAX_SELECTED_ARXIV_CATEGORIES);
            if sanitized.is_empty() {
                configured_or_default(
                    config.arxiv_categories(),
                    &available,
                    &defaults,
                    MAX_SELECTED_ARXIV_CATEGORIES,
                )
            } else {
                sanitized
            }
        }
        None => configured_or_default(
            config.arxiv_categories(),
            &available,
            &defaults,
            MAX_SELECTED_ARXIV_CATEGORIES,
        ),
    };
    CollectorArxivCategories {
        ok: true,
        available,
        groups,
        defaults,
        selected,
        max_selected: MAX_SELECTED_ARXIV_CATEGORIES,
        modified,
    }
}

pub async fn save_arxiv_categories(
    storage: &Storage,
    categories: &[String],
) -> Result<CollectorArxivCategories, ArxivCategorySelectionError> {
    let selected = normalize_arxiv_categories(categories)
        .map_err(|error| ArxivCategorySelectionError::Validation(error.to_string()))?;
    if selected.is_empty() {
        return Err(ArxivCategorySelectionError::Validation(
            "至少选择一个 arXiv 分区".to_owned(),
        ));
    }
    state::save_arxiv_category_selection(storage, &selected).await?;
    Ok(CollectorArxivCategories {
        ok: true,
        available: all_arxiv_categories(),
        groups: arxiv_category_groups(),
        defaults: default_arxiv_categories(),
        selected,
        max_selected: MAX_SELECTED_ARXIV_CATEGORIES,
        modified: true,
    })
}
