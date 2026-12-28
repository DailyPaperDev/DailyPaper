use serde_json::json;
use tempfile::tempdir;

use dailypaper_collector::{
    ARXIV_CATEGORIES_PATH, ArxivCategorySelectionError, CollectorConfig,
    MAX_SELECTED_ARXIV_CATEGORIES, all_arxiv_categories, default_arxiv_categories,
    get_arxiv_categories, save_arxiv_categories,
};
use dailypaper_storage::Storage;

fn config(categories: &[&str]) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {
                "arxiv": {"enabled": true, "categories": categories}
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
async fn lists_groups_and_falls_back_to_config_or_default_categories() {
    let (_temp, storage) = new_storage().await;
    let default_config = config(&[]);
    let initial = get_arxiv_categories(&storage, &default_config).await;
    assert!(initial.ok);
    assert_eq!(initial.available.len(), 155);
    assert_eq!(initial.groups.len(), 8);
    assert_eq!(initial.defaults, default_arxiv_categories());
    assert_eq!(initial.selected, default_arxiv_categories());
    assert_eq!(initial.max_selected, MAX_SELECTED_ARXIV_CATEGORIES);
    assert!(!initial.modified);

    let configured = config(&["cs.CV", "q-bio.BM"]);
    let selected = get_arxiv_categories(&storage, &configured).await;
    assert_eq!(selected.selected, vec!["cs.CV", "q-bio.BM"]);
    assert!(!selected.modified);
}

#[tokio::test]
async fn saves_normalized_selection_and_validates_bounds() {
    let (_temp, storage) = new_storage().await;
    let cfg = config(&[]);
    let saved = save_arxiv_categories(
        &storage,
        &[
            " cs.lg ".to_owned(),
            "q-bio.GN".to_owned(),
            "CS.LG".to_owned(),
            "".to_owned(),
        ],
    )
    .await
    .unwrap();
    assert!(saved.modified);
    assert_eq!(saved.selected, vec!["cs.LG", "q-bio.GN"]);
    assert_eq!(
        get_arxiv_categories(&storage, &cfg).await.selected,
        saved.selected
    );
    let raw = storage
        .read_private_json(ARXIV_CATEGORIES_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["categories"], json!(["cs.LG", "q-bio.GN"]));

    let error = save_arxiv_categories(&storage, &[]).await.unwrap_err();
    assert!(matches!(
        error,
        ArxivCategorySelectionError::Validation(message) if message == "至少选择一个 arXiv 分区"
    ));
    let error = save_arxiv_categories(&storage, &["cs.UNKNOWN".to_owned()])
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ArxivCategorySelectionError::Validation(message) if message == "未知 arXiv 分区：cs.UNKNOWN"
    ));
    assert_eq!(
        get_arxiv_categories(&storage, &cfg).await.selected,
        vec!["cs.LG", "q-bio.GN"],
        "validation failures keep the persisted selection"
    );

    let too_many = all_arxiv_categories()
        .into_iter()
        .take(MAX_SELECTED_ARXIV_CATEGORIES + 1)
        .collect::<Vec<_>>();
    let error = save_arxiv_categories(&storage, &too_many)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ArxivCategorySelectionError::Validation(message) if message == "arXiv 分区最多选择 20 个"
    ));
}

#[tokio::test]
async fn filters_unknown_saved_categories_and_caps_saved_selection() {
    let (_temp, storage) = new_storage().await;
    let cfg = config(&["cs.CV"]);
    storage
        .write_private_json(
            ARXIV_CATEGORIES_PATH,
            &json!({
                "version": 1,
                "categories": ["cs.LG", "cs.UNKNOWN", "q-bio.GN", "CS.LG"]
            }),
        )
        .await
        .unwrap();
    let listed = get_arxiv_categories(&storage, &cfg).await;
    assert_eq!(listed.selected, vec!["cs.LG", "q-bio.GN"]);
    assert!(listed.modified);

    let many = all_arxiv_categories()
        .into_iter()
        .take(MAX_SELECTED_ARXIV_CATEGORIES + 5)
        .collect::<Vec<_>>();
    storage
        .write_private_json(
            ARXIV_CATEGORIES_PATH,
            &json!({"version": 1, "categories": many}),
        )
        .await
        .unwrap();
    let capped = get_arxiv_categories(&storage, &cfg).await;
    assert_eq!(capped.selected.len(), MAX_SELECTED_ARXIV_CATEGORIES);
}
