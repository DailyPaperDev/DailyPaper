//! Official bioRxiv subject areas available for targeted collection.

use crate::{category_selection::CollectorCategoryGroup, config::ConfigError};

pub const BIORXIV_CATEGORIES: [&str; 27] = [
    "Animal Behavior and Cognition",
    "Biochemistry",
    "Bioengineering",
    "Bioinformatics",
    "Biophysics",
    "Cancer Biology",
    "Cell Biology",
    "Clinical Trials",
    "Developmental Biology",
    "Ecology",
    "Epidemiology",
    "Evolutionary Biology",
    "Genetics",
    "Genomics",
    "Immunology",
    "Microbiology",
    "Molecular Biology",
    "Neuroscience",
    "Paleontology",
    "Pathology",
    "Pharmacology and Toxicology",
    "Physiology",
    "Plant Biology",
    "Scientific Communication and Education",
    "Synthetic Biology",
    "Systems Biology",
    "Zoology",
];

pub const MAX_SELECTED_BIORXIV_CATEGORIES: usize = BIORXIV_CATEGORIES.len();

pub const DEFAULT_BIORXIV_CATEGORIES: [&str; 5] = [
    "Bioinformatics",
    "Genomics",
    "Genetics",
    "Molecular Biology",
    "Cell Biology",
];

pub fn all_biorxiv_categories() -> Vec<String> {
    BIORXIV_CATEGORIES
        .iter()
        .map(|category| (*category).to_owned())
        .collect()
}

pub fn default_biorxiv_categories() -> Vec<String> {
    DEFAULT_BIORXIV_CATEGORIES
        .iter()
        .map(|category| (*category).to_owned())
        .collect()
}

pub fn biorxiv_category_groups() -> Vec<CollectorCategoryGroup> {
    vec![CollectorCategoryGroup {
        id: "all".to_owned(),
        categories: all_biorxiv_categories(),
    }]
}

pub fn normalize_biorxiv_categories(values: &[String]) -> Result<Vec<String>, ConfigError> {
    let mut normalized = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        let Some(canonical) = BIORXIV_CATEGORIES
            .iter()
            .find(|category| category.eq_ignore_ascii_case(value))
        else {
            return Err(ConfigError(format!("未知 bioRxiv 分区：{value}")));
        };
        if !normalized.iter().any(|existing| existing == canonical) {
            normalized.push((*canonical).to_owned());
        }
    }
    if normalized.len() > MAX_SELECTED_BIORXIV_CATEGORIES {
        return Err(ConfigError(format!(
            "bioRxiv 分区最多选择 {MAX_SELECTED_BIORXIV_CATEGORIES} 个"
        )));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_unique_and_defaults_are_known() {
        let available = all_biorxiv_categories();
        let unique: std::collections::BTreeSet<_> = available.iter().collect();
        assert_eq!(unique.len(), available.len());
        assert_eq!(available.len(), 27);
        for category in DEFAULT_BIORXIV_CATEGORIES {
            assert!(available.iter().any(|item| item == category));
        }
        let groups = biorxiv_category_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].id, "all");
        assert_eq!(groups[0].categories.len(), 27);
    }

    #[test]
    fn normalizes_known_categories_and_rejects_invalid_values() {
        let normalized = normalize_biorxiv_categories(&[
            " genomics ".to_owned(),
            "Cell Biology".to_owned(),
            "cell biology".to_owned(),
            "".to_owned(),
        ])
        .unwrap();
        assert_eq!(normalized, vec!["Genomics", "Cell Biology"]);
        assert!(normalize_biorxiv_categories(&["Unknown Subject".to_owned()]).is_err());
    }
}
