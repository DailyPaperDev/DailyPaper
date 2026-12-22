mod support;

use dailypaper_storage::{Storage, StorageError};
use tempfile::tempdir;

async fn seeded_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Recent', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         VALUES ('paper-1', '2026-12-20', 1, '2026-12-19', 'Nature', 'core', 'Paper', '10.1000/paper-1', '', '', '', 'verified', '[]', '[]', '', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    (temp, storage)
}

#[tokio::test]
async fn toggles_favorites_and_updates_notes() {
    let (_temp, storage) = seeded_storage().await;
    let created = storage.set_favorite("paper-1", true).await.unwrap();
    assert!(created.favorite);
    let record = created.favorite_record.clone().expect("favorite record");
    assert_eq!(record.paper_id, "paper-1");
    assert_eq!(record.folder, "待精读");
    assert_eq!(record.note, "");
    assert!(!record.created_at.is_empty());
    assert_eq!(record.created_at, record.updated_at);

    let saved = storage
        .set_favorite_note("paper-1", "  keep this note  ")
        .await
        .unwrap();
    let record = saved.favorite_record.expect("favorite record");
    assert_eq!(record.note, "keep this note");
    assert_eq!(
        record.created_at,
        created.favorite_record.as_ref().unwrap().created_at
    );

    let removed = storage.set_favorite("paper-1", false).await.unwrap();
    assert!(!removed.favorite);
    assert_eq!(removed.favorite_record, None);
    assert_eq!(
        storage
            .set_favorite_note("paper-1", "orphan")
            .await
            .unwrap_err()
            .to_string(),
        "只能给收藏夹中的论文保存笔记"
    );
    let too_long = "a".repeat(10_001);
    assert!(matches!(
        storage.set_favorite_note("paper-1", &too_long).await,
        Err(StorageError::InvalidValue(message)) if message == "笔记必须是最多 10000 字符的文本"
    ));
    assert_eq!(
        storage
            .set_favorite("missing", true)
            .await
            .unwrap_err()
            .to_string(),
        "未知的论文 id：\"missing\""
    );
}

#[tokio::test]
async fn tracks_favorite_pdf_attempts_and_resets_on_new_favorite() {
    let (_temp, storage) = seeded_storage().await;
    storage.set_favorite("paper-1", true).await.unwrap();
    assert!(storage.is_favorite("paper-1").await.unwrap());
    let initial = storage.favorite_pdf_attempt_state("paper-1").await.unwrap();
    assert_eq!(initial.attempts, 0);
    assert_eq!(initial.max_attempts, 3);
    assert!(!initial.auto_exhausted);

    let first = storage
        .record_favorite_pdf_attempt_failure("paper-1", true, "timeout")
        .await
        .unwrap();
    assert_eq!(first.attempts, 1);
    assert_eq!(first.last_error.as_deref(), Some("timeout"));
    let exhausted = storage
        .record_favorite_pdf_attempt_failure("paper-1", true, "bad gateway")
        .await
        .unwrap();
    assert_eq!(exhausted.attempts, 2);
    let exhausted = storage
        .record_favorite_pdf_attempt_failure("paper-1", true, "not found")
        .await
        .unwrap();
    assert_eq!(exhausted.attempts, 3);
    assert!(exhausted.auto_exhausted);
    let manual = storage
        .record_favorite_pdf_attempt_failure("paper-1", false, "manual failed")
        .await
        .unwrap();
    assert_eq!(manual.attempts, 3);
    assert!(manual.auto_exhausted);
    assert_eq!(manual.last_error.as_deref(), Some("manual failed"));
    assert!(
        storage
            .favorite_pdf_attempt_states()
            .await
            .unwrap()
            .contains_key("paper-1")
    );

    storage.set_favorite("paper-1", false).await.unwrap();
    assert!(!storage.is_favorite("paper-1").await.unwrap());
    let reset = storage.favorite_pdf_attempt_state("paper-1").await.unwrap();
    assert_eq!(reset.attempts, 0);

    storage
        .record_favorite_pdf_attempt_failure("paper-1", true, "before refavorite")
        .await
        .unwrap();
    storage.set_favorite("paper-1", true).await.unwrap();
    let refavorited = storage.favorite_pdf_attempt_state("paper-1").await.unwrap();
    assert_eq!(refavorited.attempts, 0);
    storage
        .clear_favorite_pdf_attempts("paper-1")
        .await
        .unwrap();
    assert!(
        !storage
            .favorite_pdf_attempt_states()
            .await
            .unwrap()
            .contains_key("paper-1")
    );
}
