use serde_json::json;
use tempfile::tempdir;

mod support;

use dailypaper_storage::{PaperSourceRecord, Storage};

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

async fn insert_source(pool: &sqlx::SqlitePool, source: &str, source_id: &str, journal: &str) {
    sqlx::query(
        "INSERT INTO paper_sources \
         (paper_id, source, source_id, source_url, published, journal, issn, \
          authors_json, keywords_json, extra_json, fetched_at) \
         VALUES ('paper-1', ?, ?, ?, '2026-12-19', ?, '0028-0836', ?, ?, ?, '2026-12-20T00:00:00Z')",
    )
    .bind(source)
    .bind(source_id)
    .bind(format!("https://example.org/{source_id}"))
    .bind(journal)
    .bind(r#"["Ada Lovelace"]"#)
    .bind(r#"["genome"]"#)
    .bind(json!({"provider": source}).to_string())
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn lists_per_paper_source_metadata_in_order() {
    let (_temp, storage, pool) = storage_with_paper().await;
    insert_source(&pool, "pubmed", "87654321", "Nature").await;
    insert_source(&pool, "europepmc", "PPR123", "Nature").await;
    insert_source(&pool, "pubmed", "12345678", "Nature").await;

    let stored = storage.paper_sources("paper-1").await.unwrap();
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0].source, "europepmc");
    assert_eq!(stored[0].source_id, "PPR123");
    assert_eq!(
        stored[0],
        PaperSourceRecord {
            paper_id: "paper-1".to_owned(),
            source: "europepmc".to_owned(),
            source_id: "PPR123".to_owned(),
            source_url: "https://example.org/PPR123".to_owned(),
            published: "2026-12-19".to_owned(),
            journal: "Nature".to_owned(),
            issn: "0028-0836".to_owned(),
            authors: vec!["Ada Lovelace".to_owned()],
            keywords: vec!["genome".to_owned()],
            extra: json!({"provider": "europepmc"}),
            fetched_at: "2026-12-20T00:00:00Z".to_owned(),
        }
    );
    assert_eq!(stored[1].source_id, "12345678");
    assert_eq!(stored[2].source_id, "87654321");
    assert!(storage.paper_sources("missing").await.unwrap().is_empty());
}

#[tokio::test]
async fn source_records_cascade_with_paper_deletion() {
    let (_temp, storage, pool) = storage_with_paper().await;
    insert_source(&pool, "europepmc", "PPR123", "Nature").await;
    sqlx::query("DELETE FROM papers WHERE id = 'paper-1'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(storage.paper_sources("paper-1").await.unwrap().is_empty());
}
