mod support;

use sqlx::SqlitePool;
use tempfile::tempdir;

use dailypaper_storage::{Storage, StorageError, StorageHealth};

#[tokio::test]
async fn opens_new_database_with_compatible_schema_and_default_metadata() {
    let temp = tempdir().expect("temporary directory should be available");
    let database = temp.path().join("nested/radar.db");

    let storage = Storage::open(&database)
        .await
        .expect("new database should initialize");

    assert_eq!(
        storage.health().await.expect("health query should work"),
        StorageHealth {
            paper_count: 0,
            run_count: 0
        }
    );
    let pool = support::sqlite_pool(&database).await;
    let title: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'title'")
        .fetch_one(&pool)
        .await
        .expect("default title should exist");
    pool.close().await;
    assert_eq!(title, "DailyPaper");
    let bootstrap = storage.bootstrap().await.expect("bootstrap should succeed");
    assert_eq!(bootstrap.summary.paper_count, 0);
    assert_eq!(bootstrap.summary.latest_run, None);
    assert!(bootstrap.ai_features.translation);
    assert!(bootstrap.ai_features.insights);
    assert!(bootstrap.ai_features.recommendation);
    assert_eq!(bootstrap.signature.len(), 40);
    let payload = serde_json::to_value(bootstrap).expect("bootstrap should serialize");
    assert!(payload["meta"].is_object());
    assert!(payload["journals"]["core"].is_array());
    assert!(payload["runs"].is_array());
    assert_eq!(payload["db"]["engine"], "sqlite");
    assert!(
        payload["aiFeatures"]["translation"]
            .as_bool()
            .expect("AI feature should serialize as a boolean")
    );
    assert!(payload.get("papers").is_none());
    assert_eq!(payload["summary"]["paperCount"], 0);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(database)
                .expect("database should exist")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn reopens_database_without_dropping_existing_data() {
    let temp = tempdir().expect("temporary directory should be available");
    let database = temp.path().join("radar.db");
    let seed = Storage::open(&database)
        .await
        .expect("seed database should initialize");
    let pool = support::sqlite_pool(&database).await;
    let initial_signature = seed
        .bootstrap()
        .await
        .expect("initial bootstrap should work")
        .signature;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Test Journal', 'core', 1)")
        .execute(&pool)
        .await
        .expect("fixture journal should insert");
    sqlx::query(
        "INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) \
         VALUES ('2026-12-21', 'Today', '2026-12-21T00:00:00Z', '', '', '', '', '', '', '[]')",
    )
    .execute(&pool)
    .await
    .expect("fixture run should insert");
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, pool_only) \
         VALUES ('paper-1', '2026-12-21', 1, '', 'Test Journal', 'core', 'Test', '10.1234/test', '', '', '', 'verified', '[]', '[]', 0)",
    )
    .execute(&pool)
    .await
    .expect("fixture paper should insert");
    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('opencode_go_api_key', 'test-secret-placeholder')",
    )
    .execute(&pool)
    .await
    .expect("fixture setting should insert");
    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('ai_features', '{\"translation\":false}')",
    )
    .execute(&pool)
    .await
    .expect("fixture feature setting should insert");
    pool.close().await;
    seed.close().await;

    let reopened = Storage::open(&database)
        .await
        .expect("existing database should reopen");
    assert_eq!(
        reopened.health().await.expect("health query should work"),
        StorageHealth {
            paper_count: 1,
            run_count: 1
        }
    );
    let bootstrap = reopened.bootstrap().await.expect("bootstrap should load");
    assert_eq!(bootstrap.runs[0].date, "2026-12-21");
    assert_eq!(bootstrap.summary.paper_count, 1);
    assert_eq!(bootstrap.db.engine, "sqlite");
    assert_ne!(bootstrap.signature, initial_signature);
    assert!(bootstrap.ai_configured);
    assert!(!bootstrap.ai_features.translation);
    assert!(bootstrap.ai_features.insights);
    let payload = serde_json::to_string(&bootstrap).expect("bootstrap should serialize");
    assert!(!payload.contains("test-secret-placeholder"));
}

#[tokio::test]
async fn refuses_to_migrate_a_corrupt_existing_database() {
    let temp = tempdir().expect("temporary directory should be available");
    let database = temp.path().join("corrupt.db");
    std::fs::write(&database, b"not a sqlite database").expect("corrupt fixture should be written");

    let result = Storage::open(&database).await;

    assert!(matches!(result, Err(StorageError::Database(_))));
    let check = SqlitePool::connect(&format!("sqlite://{}", database.display()))
        .await
        .expect("SQLite pool connects lazily");
    assert!(
        sqlx::query("PRAGMA integrity_check")
            .fetch_one(&check)
            .await
            .is_err()
    );
}
