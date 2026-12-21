use std::{
    fs as std_fs,
    path::{Path, PathBuf},
};

use sqlx::{
    Connection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

use dailypaper_storage::{
    ImportError, LegacyImportRequest, LegacyImportStage, Storage, import_legacy_data,
    import_legacy_data_with_progress, inspect_legacy_data,
};

const PDF_BODY: &[u8] = b"%PDF-1.4\nsynthetic legacy pdf fixture\n%%EOF\n";

async fn seed_legacy_data_dir(root: &Path) -> PathBuf {
    let source = root.join("legacy-data");
    std_fs::create_dir_all(&source).unwrap();
    let database = source.join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    storage.close().await;

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&database)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await
        .unwrap();
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Legacy Journal', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         VALUES ('paper-legacy', '2026-12-20', 1, '2026-12-19', 'Legacy Journal', 'core', 'Legacy title', '10.1000/legacy', '', '', '', 'verified', '[]', '[]', 'A legacy abstract', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO feedback (paper_id, rating, updated_at) VALUES ('paper-legacy', 4, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO favorites (paper_id, folder, note, created_at, updated_at) VALUES ('paper-legacy', '待精读', 'private note', '2026-12-20T00:00:00Z', '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO pdf_annotations (id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, note, created_at, updated_at) \
         VALUES ('annotation-1', 'paper-legacy', 0, 'highlight', '#ffd84d', '[[0,0,1,0,1,1,0,1]]', 'quote', '', '', 'note', '2026-12-20T00:00:00Z', '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ai_providers (id, name, provider_type, base_url, model, api_key, is_default, created_at, updated_at) \
         VALUES ('legacy-provider', 'Legacy', 'openai-compatible', 'https://example.org/v1', 'model', 'legacy-secret-placeholder', 1, '2026-12-20T00:00:00Z', '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('opencode_go_api_key', 'legacy-secret-placeholder')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let pdfs = source.join("pdfs");
    std_fs::create_dir_all(&pdfs).unwrap();
    std_fs::write(pdfs.join("legacy.pdf"), PDF_BODY).unwrap();
    let config = source.join("config");
    std_fs::create_dir_all(&config).unwrap();
    std_fs::write(
        config.join("collector.json"),
        br#"{"keywords":["genomics"],"journals":{"core":[],"extended":[]},"sources":{"pubmed":{"enabled":true}}}"#,
    )
    .unwrap();
    std_fs::write(
        source.join("collector-journals.json"),
        br#"{"version":1,"journals":["Legacy Journal"]}"#,
    )
    .unwrap();
    std_fs::write(
        source.join("collector-state.json"),
        br#"{"version":1,"seenKeys":["doi:10.1000/legacy"]}"#,
    )
    .unwrap();
    std_fs::create_dir_all(source.join("fulltext-cache")).unwrap();
    std_fs::write(source.join("paths.json"), br#"{"dataDir":"/old/location"}"#).unwrap();
    source
}

#[tokio::test]
async fn imports_legacy_database_pdfs_and_config_into_empty_target() {
    let temp = tempdir().unwrap();
    let source = seed_legacy_data_dir(temp.path()).await;
    let source_database_before = std_fs::read(source.join("radar.db")).unwrap();
    let target = temp.path().join("imported");

    let summary = inspect_legacy_data(&source).await.unwrap();
    assert_eq!(summary.paper_count, 1);
    assert_eq!(summary.rating_count, 1);
    assert_eq!(summary.favorite_count, 1);
    assert_eq!(summary.annotation_count, 1);
    assert_eq!(summary.pdf_file_count, 1);
    assert_eq!(summary.pdf_bytes, PDF_BODY.len() as u64);
    assert_eq!(
        summary.config_files,
        vec![
            "config/collector.json",
            "collector-journals.json",
            "collector-state.json"
        ]
    );
    assert_eq!(summary.skipped_entries, vec!["fulltext-cache"]);

    let mut stages = Vec::new();
    let report = import_legacy_data_with_progress(
        LegacyImportRequest {
            source_dir: source.clone(),
            target_dir: target.clone(),
        },
        |progress| stages.push(progress.stage),
    )
    .await
    .unwrap();

    assert!(report.verified);
    assert!(report.source_preserved);
    assert_eq!(report.paper_count, 1);
    assert_eq!(report.tables.get("papers").copied(), Some(1));
    assert_eq!(report.tables.get("feedback").copied(), Some(1));
    assert_eq!(report.tables.get("pdf_annotations").copied(), Some(1));
    assert_eq!(report.pdf_file_count, 1);
    assert_eq!(report.pdf_bytes, PDF_BODY.len() as u64);
    assert_eq!(
        report.copied_config_files,
        vec![
            "config/collector.json",
            "collector-journals.json",
            "collector-state.json"
        ]
    );
    assert_eq!(report.skipped_entries, vec!["fulltext-cache"]);
    assert!(stages.contains(&LegacyImportStage::Database));
    assert!(stages.contains(&LegacyImportStage::Pdfs));
    assert!(stages.contains(&LegacyImportStage::Config));
    assert!(stages.contains(&LegacyImportStage::Finalize));

    assert_eq!(
        std_fs::read(source.join("radar.db")).unwrap(),
        source_database_before
    );
    assert!(source.join("radar.db").is_file());
    assert!(!temp.path().join("imported.importing").exists());
    assert!(target.join("radar.db").is_file());
    assert_eq!(
        std_fs::read(target.join("pdfs").join("legacy.pdf")).unwrap(),
        PDF_BODY
    );
    assert!(target.join("config/collector.json").is_file());
    assert!(target.join("collector-journals.json").is_file());
    assert!(target.join("collector-state.json").is_file());
    assert!(!target.join("fulltext-cache").exists());
    let paths_config: serde_json::Value =
        serde_json::from_slice(&std_fs::read(target.join("paths.json")).unwrap()).unwrap();
    assert_eq!(
        paths_config["dataDir"].as_str(),
        Some(target.to_string_lossy().as_ref())
    );
    assert_eq!(
        paths_config["dbPath"].as_str().map(PathBuf::from),
        Some(target.join("radar.db"))
    );

    let storage = Storage::open(target.join("radar.db")).await.unwrap();
    let bootstrap = storage.bootstrap().await.unwrap();
    storage.close().await;
    assert_eq!(bootstrap.summary.paper_count, 1);
    assert_eq!(bootstrap.summary.pool_only_count, 1);
    assert_eq!(bootstrap.summary.favorite_count, 1);
    assert_eq!(bootstrap.summary.rating_count, 1);
    assert!(bootstrap.ai_configured);
    let serialized = serde_json::to_string(&bootstrap).unwrap();
    assert!(!serialized.contains("legacy-secret-placeholder"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std_fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std_fs::metadata(target.join("radar.db"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            std_fs::metadata(target.join("pdfs").join("legacy.pdf"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            std_fs::metadata(target.join("paths.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn imports_committed_wal_data_and_into_existing_empty_target() {
    let temp = tempdir().unwrap();
    let source = seed_legacy_data_dir(temp.path()).await;
    let target = temp.path().join("empty-target");
    std_fs::create_dir_all(&target).unwrap();

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(source.join("radar.db"))
                .journal_mode(SqliteJournalMode::Wal)
                .pragma("wal_autocheckpoint", "0"),
        )
        .await
        .unwrap();
    sqlx::query("INSERT INTO meta (key, value) VALUES ('wal-fixture', 'committed')")
        .execute(&pool)
        .await
        .unwrap();
    assert!(source.join("radar.db-wal").is_file());

    let report = import_legacy_data(LegacyImportRequest {
        source_dir: source.clone(),
        target_dir: target.clone(),
    })
    .await
    .unwrap();
    assert!(report.verified);
    pool.close().await;

    let mut connection =
        sqlx::SqliteConnection::connect(&format!("sqlite://{}", target.join("radar.db").display()))
            .await
            .unwrap();
    use sqlx::Row;
    let value: String = sqlx::query("SELECT value FROM meta WHERE key = 'wal-fixture'")
        .fetch_one(&mut connection)
        .await
        .unwrap()
        .get(0);
    assert_eq!(value, "committed");
    connection.close().await.unwrap();
}

#[tokio::test]
async fn migrates_older_schema_adds_missing_tables_without_losing_rows() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("legacy-old");
    std_fs::create_dir_all(&source).unwrap();
    let database = source.join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    storage.close().await;
    {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(&database))
            .await
            .unwrap();
        for table in [
            "pdf_annotations",
            "paper_insights",
            "ai_providers",
            "paper_keywords",
            "keywords",
            "_sqlx_migrations",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE {table}")))
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO journals (name, tier, position) VALUES ('Legacy Journal', 'core', 1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, pool_only) \
             VALUES ('old-paper', '2026-12-20', 1, '2026-12-19', 'Legacy Journal', 'core', 'Old title', '10.1000/old', '', '', '', 'verified', '[]', '[]', 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("DELETE FROM meta WHERE key = 'schedule'")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }
    let target = temp.path().join("migrated");

    let report = import_legacy_data(LegacyImportRequest {
        source_dir: source,
        target_dir: target.clone(),
    })
    .await
    .unwrap();

    for table in [
        "pdf_annotations",
        "paper_insights",
        "ai_providers",
        "paper_keywords",
        "keywords",
    ] {
        assert!(report.added_tables.contains(&table.to_owned()), "{table}");
    }
    assert_eq!(report.tables.get("papers").copied(), Some(1));
    assert_eq!(report.tables.get("meta").copied(), Some(6));
}

#[tokio::test]
async fn rejects_invalid_requests_and_leaves_target_untouched() {
    let temp = tempdir().unwrap();
    let source = seed_legacy_data_dir(temp.path()).await;
    let non_empty = temp.path().join("used");
    std_fs::create_dir_all(&non_empty).unwrap();
    std_fs::write(non_empty.join("keep.txt"), b"keep").unwrap();

    for (source_dir, target_dir) in [
        (source.clone(), source.clone()),
        (source.clone(), source.join("nested")),
        (source.clone(), temp.path().to_path_buf()),
        (source.clone(), non_empty.clone()),
        (temp.path().join("missing"), temp.path().join("target")),
        (PathBuf::from("relative"), temp.path().join("target")),
    ] {
        let result = import_legacy_data(LegacyImportRequest {
            source_dir,
            target_dir,
        })
        .await;
        assert!(result.is_err());
    }

    let target = temp.path().join("failed-target");
    std_fs::create_dir_all(&target).unwrap();
    let bad_source = temp.path().join("bad-source");
    std_fs::create_dir_all(bad_source.join("pdfs")).unwrap();
    std_fs::copy(source.join("radar.db"), bad_source.join("radar.db")).unwrap();
    std_fs::write(bad_source.join("pdfs/bad.pdf"), b"not-a-pdf").unwrap();
    let result = import_legacy_data(LegacyImportRequest {
        source_dir: bad_source,
        target_dir: target.clone(),
    })
    .await;
    assert!(matches!(result, Err(ImportError::InvalidPdf)));
    assert!(std_fs::read_dir(&target).unwrap().next().is_none());
    assert!(!temp.path().join("failed-target.importing").exists());

    let leftover_target = temp.path().join("leftover");
    std_fs::create_dir_all(temp.path().join("leftover.importing")).unwrap();
    let result = import_legacy_data(LegacyImportRequest {
        source_dir: source,
        target_dir: leftover_target,
    })
    .await;
    assert!(matches!(result, Err(ImportError::StagingExists)));
}

#[tokio::test]
async fn rejects_corrupt_database_and_invalid_config() {
    let temp = tempdir().unwrap();
    let corrupt = temp.path().join("corrupt-source");
    std_fs::create_dir_all(&corrupt).unwrap();
    std_fs::write(corrupt.join("radar.db"), b"not a sqlite database").unwrap();
    let result = inspect_legacy_data(&corrupt).await;
    assert!(result.is_err());

    let source = seed_legacy_data_dir(temp.path()).await;
    std_fs::write(source.join("collector-state.json"), b"{invalid").unwrap();
    let result = import_legacy_data(LegacyImportRequest {
        source_dir: source,
        target_dir: temp.path().join("config-target"),
    })
    .await;
    assert!(matches!(result, Err(ImportError::InvalidConfig)));
    assert!(!temp.path().join("config-target").exists());
    assert!(!temp.path().join("config-target.importing").exists());
}
