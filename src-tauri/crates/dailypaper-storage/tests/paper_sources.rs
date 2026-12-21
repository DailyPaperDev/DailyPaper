use serde_json::json;
use tempfile::tempdir;

mod support;

use dailypaper_storage::{PaperSourceRecord, Storage, StorageError};

async fn storage_with_paper() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, pool_only) \
         VALUES ('paper-1', '2026-12-20', 1, '2026-12-19', 'Nature', 'core', 'Paper', '10.1000/paper', '', '', '', 'verified', '[]', '[]', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    (temp, storage, pool)
}

fn record() -> PaperSourceRecord {
    PaperSourceRecord {
        paper_id: "paper-1".to_owned(),
        source: "europepmc".to_owned(),
        source_id: "PPR123".to_owned(),
        source_url: "https://europepmc.org/article/PPR/PPR123".to_owned(),
        published: "2026-12-19".to_owned(),
        journal: "Nature".to_owned(),
        issn: "0028-0836".to_owned(),
        authors: vec!["Ada Lovelace".to_owned()],
        keywords: vec!["genome".to_owned()],
        extra: json!({"provider": "Europe PMC"}),
        fetched_at: "2026-12-20T00:00:00Z".to_owned(),
    }
}

#[tokio::test]
async fn upserts_lists_and_updates_per_paper_source_metadata() {
    let (_temp, storage, _pool) = storage_with_paper().await;
    let mut source = record();
    storage.upsert_paper_source(&source).await.unwrap();

    let stored = storage.paper_sources("paper-1").await.unwrap();
    assert_eq!(stored, vec![source.clone()]);
    assert_eq!(
        storage
            .find_paper_by_source("europepmc", "PPR123")
            .await
            .unwrap()
            .as_deref(),
        Some("paper-1")
    );

    source.authors.push("Grace Hopper".to_owned());
    source.extra = json!({"provider": "Europe PMC", "fetched": 2});
    storage.upsert_paper_source(&source).await.unwrap();
    let stored = storage.paper_sources("paper-1").await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0], source);

    let mut second = record();
    second.source = "pubmed".to_owned();
    second.source_id = "12345678".to_owned();
    storage.upsert_paper_source(&second).await.unwrap();
    let mut third = record();
    third.source = "pubmed".to_owned();
    third.source_id = "87654321".to_owned();
    storage.upsert_paper_source(&third).await.unwrap();

    let stored = storage.paper_sources("paper-1").await.unwrap();
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0].source, "europepmc");
    assert_eq!(stored[1].source_id, "12345678");
    assert_eq!(stored[2].source_id, "87654321");
    assert!(storage.paper_sources("missing").await.unwrap().is_empty());
}

#[tokio::test]
async fn validates_records_foreign_keys_and_cascade_deletion() {
    let (_temp, storage, pool) = storage_with_paper().await;

    let mut invalid = record();
    invalid.source = "  ".to_owned();
    assert!(matches!(
        storage.upsert_paper_source(&invalid).await,
        Err(StorageError::InvalidRecord)
    ));
    let mut invalid_paper = record();
    invalid_paper.paper_id = String::new();
    assert!(matches!(
        storage.upsert_paper_source(&invalid_paper).await,
        Err(StorageError::InvalidRecord)
    ));
    assert!(matches!(
        storage.find_paper_by_source("europepmc", " ").await,
        Err(StorageError::InvalidRecord)
    ));

    let mut missing_paper = record();
    missing_paper.paper_id = "missing".to_owned();
    assert!(matches!(
        storage.upsert_paper_source(&missing_paper).await,
        Err(StorageError::Database(_))
    ));

    storage.upsert_paper_source(&record()).await.unwrap();
    sqlx::query("DELETE FROM papers WHERE id = 'paper-1'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(storage.paper_sources("paper-1").await.unwrap().is_empty());
}
