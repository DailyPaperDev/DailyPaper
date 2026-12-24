use serde_json::json;
use tempfile::tempdir;

mod support;

use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus,
    PaperLinkRecord, Storage, StorageError,
};

fn candidate(id: &str, doi: &str, title: &str) -> CollectionCandidate {
    CollectionCandidate {
        id: id.to_owned(),
        title: title.to_owned(),
        short_title: Some("  ".to_owned()),
        doi: doi.to_owned(),
        journal: "Nature".to_owned(),
        journal_group: "core".to_owned(),
        published: "2026-12-19".to_owned(),
        abstract_text: "An abstract.".to_owned(),
        tags: vec![
            "  Genome   Editing ".to_owned(),
            "genome editing".to_owned(),
            "ＡＩ".to_owned(),
        ],
        links: vec![PaperLinkRecord {
            label: "DOI".to_owned(),
            url: format!("https://doi.org/{doi}"),
        }],
        source: "europepmc".to_owned(),
        source_id: format!("PPR-{id}"),
        source_url: format!("https://europepmc.org/article/PPR/{id}"),
        authors: vec!["Ada Lovelace".to_owned()],
        issn: "0028-0836".to_owned(),
        extra: json!({"provider": "Europe PMC"}),
    }
}

fn batch(date: &str, candidates: Vec<CollectionCandidate>) -> CollectionBatch {
    CollectionBatch {
        collected_date: date.to_owned(),
        window_start: "2026-12-13".to_owned(),
        window_end: "2026-12-20".to_owned(),
        raw_hits: 12,
        sources: vec![
            CollectionSourceStatus {
                source: "europepmc".to_owned(),
                raw_hits: 7,
                error: None,
            },
            CollectionSourceStatus {
                source: "pubmed".to_owned(),
                raw_hits: 0,
                error: Some("超时".to_owned()),
            },
        ],
        checked_journals: vec![CheckedJournalRecord {
            name: "Nature".to_owned(),
            group: "core".to_owned(),
            records: candidates.len() as i64,
            new: candidates.len() as i64,
        }],
        candidates,
        fetched_at: "2026-12-20T06:00:00Z".to_owned(),
    }
}

async fn new_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

#[tokio::test]
async fn applies_candidates_with_run_journal_keywords_sources_and_meta() {
    let (_temp, storage, pool) = new_storage().await;
    assert_eq!(storage.meta_value("latestRun").await.unwrap(), None);
    assert!(storage.existing_paper_keys().await.unwrap().is_empty());

    let report = storage
        .apply_collection_batch(&batch(
            "2026-12-20",
            vec![
                candidate("pool-a", "10.1000/a", "Paper A"),
                candidate("pool-b", "10.1000/b", "Paper B"),
            ],
        ))
        .await
        .unwrap();
    assert_eq!(report.applied, 2);
    assert_eq!(report.skipped_duplicates, 0);
    assert!(report.run_created);

    let paper = sqlx::query(
        "SELECT run_date, position, journal, journal_group, short_title, data_code, \
         availability, pool_only, pool_added_at, links_json, tags_json, abstract FROM papers \
         WHERE id = 'pool-a'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    use sqlx::Row;
    assert_eq!(paper.get::<String, _>("run_date"), "2026-12-20");
    assert_eq!(paper.get::<i64, _>("position"), 0);
    assert_eq!(paper.get::<String, _>("journal"), "Nature");
    assert_eq!(paper.get::<String, _>("journal_group"), "core");
    assert_eq!(paper.get::<Option<String>, _>("short_title"), None);
    assert_eq!(
        paper.get::<String, _>("data_code"),
        "自动采集候选，尚未核实数据或代码。"
    );
    assert_eq!(paper.get::<String, _>("availability"), "unverified");
    assert!(paper.get::<bool, _>("pool_only"));
    assert_eq!(
        paper.get::<Option<String>, _>("pool_added_at").as_deref(),
        Some("2026-12-20T00:00:00Z")
    );
    assert_eq!(
        paper.get::<String, _>("links_json"),
        r#"[{"label":"DOI","url":"https://doi.org/10.1000/a"}]"#
    );
    assert_eq!(
        paper.get::<String, _>("tags_json"),
        r#"["  Genome   Editing ","genome editing","ＡＩ"]"#
    );
    assert_eq!(
        paper.get::<Option<String>, _>("abstract").as_deref(),
        Some("An abstract.")
    );

    let journal_tier: String =
        sqlx::query_scalar("SELECT tier FROM journals WHERE name = 'Nature'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(journal_tier, "core");
    let journal_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM journals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(journal_count, 1);

    let keywords: Vec<(String, String)> =
        sqlx::query_as("SELECT name, normalized FROM keywords ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        keywords,
        vec![
            ("Genome Editing".to_owned(), "genome editing".to_owned()),
            ("ＡＩ".to_owned(), "ai".to_owned()),
        ]
    );
    let paper_keyword_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM paper_keywords WHERE paper_id = 'pool-a'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(paper_keyword_count, 2);

    let sources = storage.paper_sources("pool-a").await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].source_id, "PPR-pool-a");
    assert_eq!(sources[0].authors, vec!["Ada Lovelace".to_owned()]);
    assert_eq!(sources[0].keywords.len(), 3);
    assert_eq!(sources[0].extra, json!({"provider": "Europe PMC"}));
    assert_eq!(sources[0].fetched_at, "2026-12-20T06:00:00Z");

    let run = sqlx::query(
        "SELECT label, run_at, window_start, window_end, window_label, summary, sources_note, \
         checked_journals_json FROM runs WHERE date = '2026-12-20'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run.get::<String, _>("label"), "公开来源采集");
    assert_eq!(run.get::<String, _>("run_at"), "2026-12-20T06:00:00Z");
    assert_eq!(
        run.get::<String, _>("window_label"),
        "2026-12-13 .. 2026-12-20"
    );
    assert_eq!(
        run.get::<String, _>("summary"),
        "采集到 12 条记录，新增 2 篇候选论文。"
    );
    assert_eq!(
        run.get::<String, _>("sources_note"),
        "europepmc: 7 条命中；pubmed: 超时"
    );
    let checked: serde_json::Value =
        serde_json::from_str(&run.get::<String, _>("checked_journals_json")).unwrap();
    assert_eq!(
        checked,
        json!([{"name": "Nature", "group": "core", "records": 2, "new": 2}])
    );

    assert_eq!(
        storage.meta_value("latestRun").await.unwrap().as_deref(),
        Some("2026-12-20")
    );
    assert_eq!(
        storage.meta_value("lastSyncAt").await.unwrap().as_deref(),
        Some("2026-12-20T06:00:00Z")
    );
    let keys = storage.existing_paper_keys().await.unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].doi, "10.1000/a");
    assert_eq!(keys[1].title, "Paper B");
}

#[tokio::test]
async fn skips_duplicate_doi_and_keeps_existing_run_and_latest_meta() {
    let (_temp, storage, pool) = new_storage().await;
    storage
        .apply_collection_batch(&batch(
            "2026-12-20",
            vec![candidate("pool-a", "10.1000/a", "Paper A")],
        ))
        .await
        .unwrap();

    let mut again = batch(
        "2026-12-20",
        vec![
            candidate("pool-new", "10.1000/A", "Duplicate DOI"),
            candidate("pool-b", "10.1000/b", "Paper B"),
        ],
    );
    again.fetched_at = "2026-12-20T07:00:00Z".to_owned();
    let report = storage.apply_collection_batch(&again).await.unwrap();
    assert_eq!(report.applied, 1);
    assert_eq!(report.skipped_duplicates, 1);
    assert!(!report.run_created);

    let summary: String = sqlx::query_scalar("SELECT summary FROM runs WHERE date = '2026-12-20'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(summary, "采集到 12 条记录，新增 1 篇候选论文。");
    let paper_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(paper_count, 2);

    let mut earlier = batch(
        "2026-12-19",
        vec![candidate("pool-c", "10.1000/c", "Paper C")],
    );
    earlier.fetched_at = "2026-12-19T06:00:00Z".to_owned();
    let report = storage.apply_collection_batch(&earlier).await.unwrap();
    assert_eq!(report.applied, 1);
    assert!(report.run_created);
    assert_eq!(
        storage.meta_value("latestRun").await.unwrap().as_deref(),
        Some("2026-12-20")
    );
    assert_eq!(
        storage.meta_value("lastSyncAt").await.unwrap().as_deref(),
        Some("2026-12-19T06:00:00Z")
    );
    let c_position: i64 = sqlx::query_scalar("SELECT position FROM papers WHERE id = 'pool-c'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(c_position, 0);
}

#[tokio::test]
async fn rejects_invalid_batches_without_writing() {
    let (_temp, storage, pool) = new_storage().await;
    let mut invalid = batch(
        "2026-12-20",
        vec![candidate("pool-a", "10.1000/a", "Paper A")],
    );
    invalid.candidates[0].journal_group = "flagship".to_owned();
    assert!(matches!(
        storage.apply_collection_batch(&invalid).await,
        Err(StorageError::InvalidRecord)
    ));
    let paper_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(paper_count, 0);
    let run_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(run_count, 0);

    let mut empty_doi = batch("2026-12-20", vec![candidate("pool-a", "", "Paper A")]);
    assert!(matches!(
        storage.apply_collection_batch(&empty_doi).await,
        Err(StorageError::InvalidRecord)
    ));
    empty_doi.candidates[0].doi = "10.1000/a".to_owned();
    empty_doi.fetched_at.clear();
    assert!(matches!(
        storage.apply_collection_batch(&empty_doi).await,
        Err(StorageError::InvalidRecord)
    ));
}

#[tokio::test]
async fn collection_batch_upgrades_preprint_to_journal_and_keeps_preprint_alias() {
    let (_temp, storage, pool) = new_storage().await;
    let mut preprint = candidate(
        "pool-preprint",
        "10.1101/2026.01.01.123",
        "Preprint upgraded to journal",
    );
    preprint.journal = "bioRxiv".to_owned();
    preprint.journal_group = "extended".to_owned();
    preprint.extra = json!({"volume": "1"});
    let first = storage
        .apply_collection_batch(&batch("2026-12-20", vec![preprint]))
        .await
        .unwrap();
    assert_eq!(first.applied, 1);

    let mut journal = candidate(
        "pool-journal",
        "10.1038/upgraded",
        "Preprint upgraded to journal",
    );
    journal.published = "2026-12-21".to_owned();
    journal.abstract_text = "Published journal abstract.".to_owned();
    let second = storage
        .apply_collection_batch(&batch("2026-12-21", vec![journal]))
        .await
        .unwrap();
    assert_eq!(second.applied, 1);
    assert_eq!(second.skipped_duplicates, 0);

    let paper_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(paper_count, 1);
    let papers = storage.existing_paper_keys().await.unwrap();
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].doi, "10.1038/upgraded");
    assert_eq!(papers[0].title, "Preprint upgraded to journal");
    assert!(!papers[0].is_preprint);
    let aliases = storage.existing_alias_keys().await.unwrap();
    assert!(
        aliases.contains(&"doi:10.1101/2026.01.01.123".to_owned()),
        "{aliases:?}"
    );

    // A journal paper is not downgraded by a later preprint with the same title.
    let mut downgrade = candidate(
        "pool-late-preprint",
        "10.1101/2026.09.09.999",
        "Preprint upgraded to journal",
    );
    downgrade.journal = "bioRxiv".to_owned();
    downgrade.journal_group = "extended".to_owned();
    let third = storage
        .apply_collection_batch(&batch("2026-12-22", vec![downgrade]))
        .await
        .unwrap();
    assert_eq!(third.applied, 0);
    assert_eq!(third.skipped_duplicates, 1);
    let paper_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(paper_count, 1);
    let journal: String = sqlx::query_scalar("SELECT journal FROM papers LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(journal, "Nature");
}
