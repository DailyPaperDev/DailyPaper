#![allow(dead_code)]

use std::path::Path;

use dailypaper_storage::{Storage, normalize_keyword};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::TempDir;

pub async fn sqlite_pool(path: &Path) -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false)
                .foreign_keys(true)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await
        .expect("test SQLite pool should connect")
}

pub struct Seeded {
    pub _temp: TempDir,
    pub storage: Storage,
    pub pool: SqlitePool,
}

pub async fn seeded_storage() -> Seeded {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = sqlite_pool(&database).await;

    for (name, tier, position) in [
        ("Nature", "core", 1),
        ("Science", "core", 2),
        ("Cell", "core", 3),
        ("PLOS ONE", "extended", 4),
    ] {
        sqlx::query("INSERT INTO journals (name, tier, position) VALUES (?, ?, ?)")
            .bind(name)
            .bind(tier)
            .bind(position)
            .execute(&pool)
            .await
            .unwrap();
    }
    for (date, label) in [("2026-12-20", "Recent"), ("2026-12-19", "Older")] {
        sqlx::query(
            "INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, \
             summary, conclusion, sources_note, checked_journals_json) \
             VALUES (?, ?, '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')",
        )
        .bind(date)
        .bind(label)
        .execute(&pool)
        .await
        .unwrap();
    }

    let papers = [
        (
            "p1",
            "2026-12-20",
            1,
            "2026-12-19",
            "Nature",
            "core",
            "Long-read cancer sequencing",
            Some("Long-read cancer"),
            "10.1000/p1",
            "Nanopore long-read sequencing of cancer genomes.",
            "Structural variant discovery.",
            &["long-read", "cancer"][..],
            "Long-read sequencing enables structural variant analysis in cancer.",
        ),
        (
            "p2",
            "2026-12-20",
            2,
            "2026-12-10",
            "Science",
            "core",
            "CRISPR screening reveals immune evasion mechanisms",
            Some("Immune screen"),
            "10.1000/p2",
            "Genome-wide CRISPR screen in primary immune cells.",
            "Identifies immune regulators.",
            &["CRISPR", "immunology"][..],
            "CRISPR screening maps immune evasion pathways.",
        ),
        (
            "p3",
            "2026-12-20",
            3,
            "2025-01-05",
            "Cell",
            "core",
            "Bayesian models for single-cell RNA velocity",
            None,
            "10.1000/p3",
            "A Bayesian hierarchical model for RNA velocity.",
            "Improves uncertainty estimates.",
            &["single-cell", "statistics"][..],
            "Bayesian modeling improves RNA velocity inference.",
        ),
        (
            "p4",
            "2026-12-20",
            4,
            "2026-12-01",
            "Nature",
            "core",
            "Long-read metagenomics of the gut microbiome",
            Some("Gut long-read"),
            "10.1000/p4",
            "Nanopore long-read metagenomic sequencing of gut samples.",
            "High-resolution strain profiling.",
            &["long-read", "microbiome"][..],
            "Long-read metagenomics resolves microbial strains.",
        ),
        (
            "p5",
            "2026-12-19",
            5,
            "2024-02-01",
            "PLOS ONE",
            "extended",
            "A simple statistical test for ecological data",
            Some("Ecology test"),
            "10.1000/p5",
            "Classical t-test on ecological counts.",
            "Applies standard methods.",
            &["statistics", "ecology"][..],
            "A standard statistical evaluation.",
        ),
    ];
    for (
        id,
        run_date,
        position,
        published,
        journal,
        group,
        title,
        short_title,
        doi,
        method,
        contribution,
        tags,
        abstract_text,
    ) in papers
    {
        let tags_json = serde_json::to_string(tags).unwrap();
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
             title, short_title, doi, method, contribution, data_code, availability, \
             links_json, tags_json, abstract, pool_only) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '', 'verified', '[]', ?, ?, 0)",
        )
        .bind(id)
        .bind(run_date)
        .bind(position)
        .bind(published)
        .bind(journal)
        .bind(group)
        .bind(title)
        .bind(short_title)
        .bind(doi)
        .bind(method)
        .bind(contribution)
        .bind(tags_json)
        .bind(abstract_text)
        .execute(&pool)
        .await
        .unwrap();
    }
    for (paper_id, rating) in [("p1", 5), ("p2", 4), ("p3", 3), ("p5", 1)] {
        sqlx::query(
            "INSERT INTO feedback (paper_id, rating, updated_at) VALUES (?, ?, '2026-12-20T00:00:00Z')",
        )
        .bind(paper_id)
        .bind(rating)
        .execute(&pool)
        .await
        .unwrap();
    }
    for (paper_id, created_at) in [
        ("p1", "2026-12-20T02:00:00Z"),
        ("p3", "2026-12-20T01:00:00Z"),
    ] {
        sqlx::query(
            "INSERT INTO favorites (paper_id, folder, note, created_at, updated_at) \
             VALUES (?, '待精读', '', ?, ?)",
        )
        .bind(paper_id)
        .bind(created_at)
        .bind(created_at)
        .execute(&pool)
        .await
        .unwrap();
    }
    let keyword_name = "Long Read";
    let normalized = normalize_keyword(keyword_name);
    let keyword_id: i64 =
        sqlx::query_scalar("INSERT INTO keywords (name, normalized) VALUES (?, ?) RETURNING id")
            .bind(keyword_name)
            .bind(&normalized)
            .fetch_one(&pool)
            .await
            .unwrap();
    for (position, paper_id) in ["p1", "p4"].into_iter().enumerate() {
        sqlx::query("INSERT INTO paper_keywords (paper_id, keyword_id, position) VALUES (?, ?, ?)")
            .bind(paper_id)
            .bind(keyword_id)
            .bind(position as i64)
            .execute(&pool)
            .await
            .unwrap();
    }

    storage
        .set_recommendation_profile(
            &["long-read".to_owned(), "cancer".to_owned()],
            "cancer genomics and long-read sequencing",
            true,
        )
        .await
        .unwrap();
    storage
        .set_recommendation_profile_ai(
            &["CRISPR".to_owned(), "nanopore".to_owned()],
            "AI 扩展关键词",
            "model-x",
        )
        .await
        .unwrap();

    Seeded {
        _temp: temp,
        storage,
        pool,
    }
}
