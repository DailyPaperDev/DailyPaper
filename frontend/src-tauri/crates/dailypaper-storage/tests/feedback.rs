mod support;

use dailypaper_storage::{Storage, StorageError};
use serde_json::json;
use tempfile::tempdir;

async fn seeded_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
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
    for (index, id) in ["paper-1", "paper-2", "paper-3"].iter().enumerate() {
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
             VALUES (?, '2026-12-20', ?, '2026-12-19', 'Nature', 'core', 'Paper', ?, '', '', '', 'verified', '[]', '[]', '', 0)",
        )
        .bind(id)
        .bind(index as i64 + 1)
        .bind(format!("10.1000/{id}"))
        .execute(&pool)
        .await
        .unwrap();
    }
    (temp, storage, pool)
}

#[tokio::test]
async fn saves_updates_cancels_and_bulk_writes_ratings() {
    let (_temp, storage, pool) = seeded_storage().await;
    assert_eq!(
        storage
            .set_feedback("paper-1", Some(5))
            .await
            .unwrap()
            .rating,
        Some(5)
    );
    let ratings: Vec<(String, i64)> =
        sqlx::query_as("SELECT paper_id, rating FROM feedback ORDER BY paper_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(ratings, vec![("paper-1".to_owned(), 5)]);
    assert_eq!(
        storage
            .set_feedback("paper-1", Some(3))
            .await
            .unwrap()
            .rating,
        Some(3)
    );
    assert_eq!(
        storage
            .set_feedback("paper-1", Some(6))
            .await
            .unwrap_err()
            .to_string(),
        "rating 必须是 1–5 的整数"
    );
    assert_eq!(
        storage
            .set_feedback("missing", Some(2))
            .await
            .unwrap_err()
            .to_string(),
        "未知的论文 id：\"missing\""
    );
    assert_eq!(
        storage.set_feedback("paper-1", None).await.unwrap().rating,
        None
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM feedback")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    let bulk = storage
        .set_feedback_many(
            &json!({
                "paper-1": 4,
                "paper-2": "2",
                "paper-3": 9,
                "unknown": 5,
                "paper-x": true
            }),
            true,
        )
        .await
        .unwrap();
    assert_eq!(bulk.updated, 2);
    let ratings: Vec<(String, i64)> =
        sqlx::query_as("SELECT paper_id, rating FROM feedback ORDER BY paper_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        ratings,
        vec![("paper-1".to_owned(), 4), ("paper-2".to_owned(), 2)]
    );

    let merged = storage
        .set_feedback_many(&json!({"paper-3": 1}), false)
        .await
        .unwrap();
    assert_eq!(merged.updated, 1);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM feedback")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3);
    assert!(matches!(
        storage.set_feedback_many(&json!([1, 2]), true).await,
        Err(StorageError::InvalidValue(message)) if message == "ratings 必须是对象"
    ));
}

#[tokio::test]
async fn archives_lists_restores_and_deletes_rating_snapshots() {
    let (_temp, storage, _pool) = seeded_storage().await;
    storage.set_feedback("paper-1", Some(5)).await.unwrap();
    storage.set_feedback("paper-2", Some(3)).await.unwrap();
    storage.set_feedback("paper-3", Some(1)).await.unwrap();

    let archived = storage
        .archive_feedback(Some("  阶段   一  "), true)
        .await
        .unwrap()
        .archive;
    assert!(archived.id.starts_with("arch-"));
    assert_eq!(archived.id.len(), 17);
    assert_eq!(archived.label, "阶段 一");
    assert_eq!(archived.source, "manual");
    assert_eq!(archived.count, 3);
    assert_eq!(archived.stats.positive, 1);
    assert_eq!(archived.stats.neutral, 1);
    assert_eq!(archived.stats.negative, 1);
    assert_eq!(archived.ratings.get("paper-1"), Some(&5));
    assert!(!archived.created_at.is_empty());

    let empty = storage
        .archive_feedback(None, true)
        .await
        .err()
        .expect("empty archive should fail");
    assert_eq!(empty.to_string(), "当前没有可归档的评分");

    storage.set_feedback("paper-2", Some(4)).await.unwrap();
    let restored = storage
        .restore_feedback_archive(&archived.id)
        .await
        .unwrap();
    assert_eq!(restored.restored_archive.id, archived.id);
    assert_eq!(restored.restored_archive.ratings, archived.ratings);
    let auto = restored
        .archived_current
        .expect("current ratings archived first");
    assert_eq!(auto.label, "启用前自动归档");
    assert_eq!(auto.source, "auto");
    assert_eq!(auto.ratings.get("paper-2"), Some(&4));
    assert_eq!(storage.list_feedback_archives().await.unwrap().len(), 2);

    let unchanged = storage
        .restore_feedback_archive(&archived.id)
        .await
        .unwrap();
    assert!(unchanged.archived_current.is_none());

    let cleared = storage.clear_feedback().await.unwrap().archive.unwrap();
    assert_eq!(cleared.source, "reset");
    assert_eq!(cleared.ratings.len(), 3);
    assert!(!cleared.label.is_empty());
    assert!(storage.clear_feedback().await.unwrap().archive.is_none());

    storage.set_feedback("paper-1", Some(2)).await.unwrap();
    let auto_label = storage.archive_feedback(None, false).await.unwrap().archive;
    assert!(auto_label.label.starts_with("评分档案 "));
    assert!(matches!(
        storage.archive_feedback(Some(&"x".repeat(81)), true).await,
        Err(StorageError::InvalidValue(message)) if message == "档案名称不能超过 80 个字符"
    ));
    assert_eq!(
        storage
            .restore_feedback_archive("arch-missing")
            .await
            .unwrap_err()
            .to_string(),
        "评分档案不存在"
    );
    let deleted = storage
        .delete_feedback_archive(&auto_label.id)
        .await
        .unwrap();
    assert_eq!(deleted.deleted_id, auto_label.id);
    assert_eq!(
        storage
            .delete_feedback_archive(&auto_label.id)
            .await
            .unwrap_err()
            .to_string(),
        "评分档案不存在"
    );
    assert_eq!(
        storage
            .restore_feedback_archive("  ")
            .await
            .unwrap_err()
            .to_string(),
        "缺少评分档案 id"
    );
}

#[tokio::test]
async fn restore_skips_ratings_for_removed_papers() {
    let (_temp, storage, pool) = seeded_storage().await;
    storage.set_feedback("paper-1", Some(5)).await.unwrap();
    let archived = storage
        .archive_feedback(Some("one"), true)
        .await
        .unwrap()
        .archive;
    sqlx::query("DELETE FROM papers WHERE id = 'paper-1'")
        .execute(&pool)
        .await
        .unwrap();
    let error = storage
        .restore_feedback_archive(&archived.id)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "该评分档案没有可恢复的有效评分");
}
