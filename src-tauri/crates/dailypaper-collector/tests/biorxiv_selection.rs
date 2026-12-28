use serde_json::json;
use tempfile::tempdir;

use dailypaper_collector::{
    BIORXIV_CATEGORIES_PATH, BiorxivCategorySelectionError, CollectorConfig,
    MAX_SELECTED_BIORXIV_CATEGORIES, all_biorxiv_categories, default_biorxiv_categories,
    get_biorxiv_categories, save_biorxiv_categories,
};
use dailypaper_storage::Storage;

fn config(categories: &[&str]) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {
                "biorxiv": {"enabled": true, "categories": categories}
            }
        })
        .to_string(),
    )
    .unwrap()
}

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

#[tokio::test]
async fn lists_subject_areas_and_falls_back_to_config_or_defaults() {
    let (_temp, storage) = new_storage().await;
    let default_config = config(&[]);
    let initial = get_biorxiv_categories(&storage, &default_config).await;
    assert!(initial.ok);
    assert_eq!(initial.available.len(), 27);
    assert_eq!(initial.groups.len(), 1);
    assert_eq!(initial.groups[0].id, "all");
    assert_eq!(initial.groups[0].categories.len(), 27);
    assert_eq!(initial.defaults, default_biorxiv_categories());
    assert_eq!(initial.selected, default_biorxiv_categories());
    assert_eq!(initial.max_selected, MAX_SELECTED_BIORXIV_CATEGORIES);
    assert!(!initial.modified);

    let configured = config(&["Genomics", "Cell Biology"]);
    let selected = get_biorxiv_categories(&storage, &configured).await;
    assert_eq!(selected.selected, vec!["Genomics", "Cell Biology"]);
    assert!(!selected.modified);
}

#[tokio::test]
async fn saves_normalized_selection_and_validates_bounds() {
    let (_temp, storage) = new_storage().await;
    let cfg = config(&[]);
    let saved = save_biorxiv_categories(
        &storage,
        &[
            " genomics ".to_owned(),
            "Cell Biology".to_owned(),
            "cell biology".to_owned(),
            "".to_owned(),
        ],
    )
    .await
    .unwrap();
    assert!(saved.modified);
    assert_eq!(saved.selected, vec!["Genomics", "Cell Biology"]);
    assert_eq!(
        get_biorxiv_categories(&storage, &cfg).await.selected,
        saved.selected
    );
    let raw = storage
        .read_private_json(BIORXIV_CATEGORIES_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["categories"], json!(["Genomics", "Cell Biology"]));

    let error = save_biorxiv_categories(&storage, &[]).await.unwrap_err();
    assert!(matches!(
        error,
        BiorxivCategorySelectionError::Validation(message) if message == "至少选择一个 bioRxiv 分区"
    ));
    let error = save_biorxiv_categories(&storage, &["Unknown Subject".to_owned()])
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        BiorxivCategorySelectionError::Validation(message) if message == "未知 bioRxiv 分区：Unknown Subject"
    ));
    assert_eq!(
        get_biorxiv_categories(&storage, &cfg).await.selected,
        vec!["Genomics", "Cell Biology"],
        "validation failures keep the persisted selection"
    );

    let all = all_biorxiv_categories();
    let saved_all = save_biorxiv_categories(&storage, &all).await.unwrap();
    assert_eq!(saved_all.selected.len(), MAX_SELECTED_BIORXIV_CATEGORIES);
}

#[tokio::test]
async fn filters_unknown_saved_categories_and_deduplicates_values() {
    let (_temp, storage) = new_storage().await;
    let cfg = config(&["Genomics"]);
    storage
        .write_private_json(
            BIORXIV_CATEGORIES_PATH,
            &json!({
                "version": 1,
                "categories": ["Genomics", "Unknown Subject", "Cell Biology", "genomics"]
            }),
        )
        .await
        .unwrap();
    let listed = get_biorxiv_categories(&storage, &cfg).await;
    assert_eq!(listed.selected, vec!["Genomics", "Cell Biology"]);
    assert!(listed.modified);
}
