use serde_json::json;
use tempfile::tempdir;

use dailypaper_collector::{
    CollectorConfig, JournalSelectionError, get_journals, load_journal_selection, save_journals,
};
use dailypaper_storage::Storage;

fn config_with_extended(extended: Vec<String>) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "journals": {"core": ["Nature"], "extended": extended},
            "sources": {"pubmed": {"enabled": true}}
        })
        .to_string(),
    )
    .unwrap()
}

fn config() -> CollectorConfig {
    config_with_extended(vec!["Cell".to_owned(), "Science".to_owned()])
}

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

#[tokio::test]
async fn lists_and_saves_journal_selections_with_validation() {
    let (_temp, storage) = new_storage().await;
    let cfg = config();
    let initial = get_journals(&storage, &cfg).await;
    assert!(initial.ok);
    assert_eq!(initial.available, vec!["Nature", "Cell", "Science"]);
    assert_eq!(
        initial.groups,
        dailypaper_collector::CollectorJournalGroups {
            core: vec!["Nature".to_owned()],
            extended: vec!["Cell".to_owned(), "Science".to_owned()],
        }
    );
    assert_eq!(initial.selected, initial.available);
    assert!(!initial.modified);

    let saved = save_journals(
        &storage,
        &cfg,
        &[
            " Science ".to_owned(),
            "Nature".to_owned(),
            "Science".to_owned(),
            "".to_owned(),
        ],
    )
    .await
    .unwrap();
    assert!(saved.ok);
    assert_eq!(saved.selected, vec!["Science", "Nature"]);
    assert!(saved.modified);
    assert_eq!(saved.available, vec!["Nature", "Cell", "Science"]);

    let listed = get_journals(&storage, &cfg).await;
    assert_eq!(listed.selected, vec!["Science", "Nature"]);
    assert!(listed.modified);
    assert_eq!(
        load_journal_selection(&storage).await,
        Some(vec!["Science".to_owned(), "Nature".to_owned()])
    );

    assert!(matches!(
        save_journals(&storage, &cfg, &["Nature".to_owned(), "Unknown".to_owned()]).await,
        Err(JournalSelectionError::Validation(message)) if message == "未知期刊：Unknown"
    ));
    assert_eq!(
        get_journals(&storage, &cfg).await.selected,
        vec!["Science", "Nature"],
        "validation failure leaves the previous selection intact"
    );

    let empty = save_journals(&storage, &cfg, &[]).await.unwrap();
    assert!(empty.selected.is_empty());
    let listed = get_journals(&storage, &cfg).await;
    assert!(listed.selected.is_empty());
    assert!(listed.modified);
}

#[tokio::test]
async fn filters_saved_names_and_caps_selection_size() {
    let (_temp, storage) = new_storage().await;
    let cfg = config();
    storage
        .write_private_json(
            dailypaper_collector::JOURNALS_PATH,
            &json!({"version": 1, "journals": ["Cell", "Removed Journal", "Nature"]}),
        )
        .await
        .unwrap();
    let listed = get_journals(&storage, &cfg).await;
    assert_eq!(listed.selected, vec!["Cell", "Nature"]);
    assert!(listed.modified);

    let many = (0..201)
        .map(|index| format!("Journal {index}"))
        .collect::<Vec<_>>();
    let large_cfg = config_with_extended(many.clone());
    let error = save_journals(&storage, &large_cfg, &many)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        JournalSelectionError::Validation(message) if message == "期刊数量不能超过 200"
    ));
}
