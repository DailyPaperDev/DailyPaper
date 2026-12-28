use serde_json::json;
use tempfile::tempdir;

use dailypaper_collector::{
    ARXIV_CATEGORIES_PATH, BIORXIV_CATEGORIES_PATH, CollectorState, JOURNALS_PATH, STAGING_PATH,
    STATE_PATH, load_arxiv_category_selection, load_biorxiv_category_selection,
    load_journal_selection, load_state, merge_seen_keys, save_arxiv_category_selection,
    save_biorxiv_category_selection, save_journal_selection, save_state, write_staging,
};
use dailypaper_storage::Storage;

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

#[tokio::test]
async fn round_trips_state_and_falls_back_on_missing_or_corrupt_files() {
    let (temp, storage) = new_storage().await;
    let state = load_state(&storage).await;
    assert_eq!(state, CollectorState::default());
    assert_eq!(state.version, 1);

    let mut saved = CollectorState {
        version: 1,
        last_run_at: Some("2026-12-21T06:00:00Z".to_owned()),
        runs: vec![json!({"dryRun": true, "newCount": 2})],
        seen_keys: vec!["doi:10.1000/a".to_owned()],
        last_error: Some("上次失败".to_owned()),
    };
    save_state(&storage, &saved).await.unwrap();
    assert!(temp.path().join(STATE_PATH).is_file());
    assert_eq!(load_state(&storage).await, saved);

    let raw = storage
        .read_private_json(STATE_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["lastRunAt"], json!("2026-12-21T06:00:00Z"));
    assert_eq!(raw["seenKeys"], json!(["doi:10.1000/a"]));
    assert_eq!(raw["lastError"], json!("上次失败"));

    // Unknown keys and missing optional fields are tolerated.
    storage
        .write_private_json(STATE_PATH, &json!({"version": 2, "futureField": true}))
        .await
        .unwrap();
    let loaded = load_state(&storage).await;
    assert_eq!(loaded.version, 2);
    assert!(loaded.seen_keys.is_empty());
    assert!(loaded.last_run_at.is_none());

    std::fs::write(storage.data_dir().join(STATE_PATH), "{not json").unwrap();
    assert_eq!(load_state(&storage).await, CollectorState::default());

    storage
        .write_private_json(STATE_PATH, &json!({"runs": "broken"}))
        .await
        .unwrap();
    assert_eq!(load_state(&storage).await, CollectorState::default());

    saved.last_error = None;
    let serialized = serde_json::to_value(&saved).unwrap();
    assert!(serialized.get("lastError").is_none());
}

#[test]
fn merges_seen_keys_without_duplicates_and_caps_history() {
    let mut state = CollectorState::default();
    merge_seen_keys(&mut state, ["a".to_owned(), "b".to_owned(), "a".to_owned()]);
    assert_eq!(state.seen_keys, vec!["a", "b"]);
    merge_seen_keys(&mut state, ["b".to_owned(), "c".to_owned()]);
    assert_eq!(state.seen_keys, vec!["a", "b", "c"]);

    let mut large = CollectorState {
        seen_keys: (0..20_001).map(|index| format!("k-{index}")).collect(),
        ..Default::default()
    };
    merge_seen_keys(&mut large, ["new".to_owned()]);
    assert_eq!(large.seen_keys.len(), 20_000);
    assert_eq!(large.seen_keys.first().map(String::as_str), Some("k-2"));
    assert_eq!(large.seen_keys.last().map(String::as_str), Some("new"));
}

#[tokio::test]
async fn writes_staging_payload_and_respects_journal_selection_state() {
    let (temp, storage) = new_storage().await;
    let payload = json!({"dryRun": true, "candidates": [{"id": "pool-1"}]});
    let path = write_staging(&storage, &payload).await.unwrap();
    assert!(path.ends_with("collector/latest.json"));
    assert_eq!(
        temp.path().join(STAGING_PATH),
        temp.path().join("collector").join("latest.json")
    );
    assert_eq!(
        storage.read_private_json(STAGING_PATH).await.unwrap(),
        Some(payload)
    );

    assert_eq!(load_journal_selection(&storage).await, None);
    save_journal_selection(
        &storage,
        &[
            " Nature ".to_owned(),
            "".to_owned(),
            "Cell".to_owned(),
            "  ".to_owned(),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        load_journal_selection(&storage).await,
        Some(vec!["Nature".to_owned(), "Cell".to_owned()])
    );
    let raw = storage
        .read_private_json(JOURNALS_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["journals"], json!(["Nature", "Cell"]));
    assert_eq!(raw["version"], json!(1));
    assert!(raw["updatedAt"].as_str().unwrap().ends_with('Z'));

    save_journal_selection(&storage, &[]).await.unwrap();
    assert_eq!(load_journal_selection(&storage).await, Some(Vec::new()));

    std::fs::write(storage.data_dir().join(JOURNALS_PATH), "broken").unwrap();
    assert_eq!(load_journal_selection(&storage).await, None);
    storage
        .write_private_json(JOURNALS_PATH, &json!({"journals": "bad"}))
        .await
        .unwrap();
    assert_eq!(load_journal_selection(&storage).await, None);

    assert_eq!(load_arxiv_category_selection(&storage).await, None);
    save_arxiv_category_selection(
        &storage,
        &[" cs.LG ".to_owned(), "".to_owned(), "q-bio.GN".to_owned()],
    )
    .await
    .unwrap();
    assert_eq!(
        load_arxiv_category_selection(&storage).await,
        Some(vec!["cs.LG".to_owned(), "q-bio.GN".to_owned()])
    );
    let raw = storage
        .read_private_json(ARXIV_CATEGORIES_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["categories"], json!(["cs.LG", "q-bio.GN"]));
    assert_eq!(raw["version"], json!(1));
    assert!(raw["updatedAt"].as_str().unwrap().ends_with('Z'));

    std::fs::write(storage.data_dir().join(ARXIV_CATEGORIES_PATH), "broken").unwrap();
    assert_eq!(load_arxiv_category_selection(&storage).await, None);
    storage
        .write_private_json(ARXIV_CATEGORIES_PATH, &json!({"categories": "bad"}))
        .await
        .unwrap();
    assert_eq!(load_arxiv_category_selection(&storage).await, None);

    assert_eq!(load_biorxiv_category_selection(&storage).await, None);
    save_biorxiv_category_selection(
        &storage,
        &[
            " Genomics ".to_owned(),
            "".to_owned(),
            "Cell Biology".to_owned(),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        load_biorxiv_category_selection(&storage).await,
        Some(vec!["Genomics".to_owned(), "Cell Biology".to_owned()])
    );
    let raw = storage
        .read_private_json(BIORXIV_CATEGORIES_PATH)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw["categories"], json!(["Genomics", "Cell Biology"]));
    assert_eq!(raw["version"], json!(1));
    assert!(raw["updatedAt"].as_str().unwrap().ends_with('Z'));

    std::fs::write(storage.data_dir().join(BIORXIV_CATEGORIES_PATH), "broken").unwrap();
    assert_eq!(load_biorxiv_category_selection(&storage).await, None);
    storage
        .write_private_json(BIORXIV_CATEGORIES_PATH, &json!({"categories": "bad"}))
        .await
        .unwrap();
    assert_eq!(load_biorxiv_category_selection(&storage).await, None);
}
