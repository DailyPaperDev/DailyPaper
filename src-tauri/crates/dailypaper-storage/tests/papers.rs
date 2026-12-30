mod support;

use dailypaper_storage::{FavoriteRecord, Storage};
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
    for date in ["2026-12-20", "2026-12-18"] {
        sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES (?, 'Recent', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
            .bind(date)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, short_title, doi, abstract, method, contribution, data_code, availability, links_json, tags_json, pool_only, pdf_url, oa_url, pdf_checked_at, pool_added_at, abstract_zh, translated_at, translation_model) \
         VALUES ('paper-1', '2026-12-20', 1, '2026-12-19', 'Nature', 'core', 'Paper One', 'Short One', '10.1000/one', 'English abstract', 'Method A', 'Contribution A', 'Data A', 'verified', '[{\"label\":\"GitHub\",\"url\":\"https://github.com/example/repo\"}]', '[\"Genomics\",\"CRISPR\"]', 0, 'https://example.org/paper-1.pdf', 'https://example.org/oa-1', '2026-12-20T01:00:00Z', NULL, '中文摘要', '2026-12-20T02:00:00Z', 'model-x')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only, oa_url, pool_added_at) \
         VALUES ('paper-2', '2026-12-18', 2, '2026-12-17', 'Nature', 'core', 'Pool Paper', '10.1000/two', '', '', '', 'unverified', '[]', '[]', 'Pool abstract', 1, 'https://example.org/oa-2', '2026-12-19T20:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO paper_insights (paper_id, method_generated_at, contribution_generated_at, model, supplementary_url) \
         VALUES ('paper-1', '2026-12-20T03:00:00Z', '2026-12-20T04:00:00Z', 'model-insight', 'https://example.org/supp')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO paper_sources (paper_id, source, source_id, fetched_at) \
         VALUES ('paper-1', 'europepmc', 'src-1', '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO library_papers (paper_id, added_at) VALUES ('paper-1', '2026-12-20T05:00:00Z')")
        .execute(&pool)
        .await
        .unwrap();
    for (name, normalized) in [("Genomics", "genomics"), ("CRISPR", "crispr")] {
        sqlx::query("INSERT INTO keywords (name, normalized) VALUES (?, ?)")
            .bind(name)
            .bind(normalized)
            .execute(&pool)
            .await
            .unwrap();
    }
    let genomics: i64 = sqlx::query_scalar("SELECT id FROM keywords WHERE normalized = 'genomics'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let crispr: i64 = sqlx::query_scalar("SELECT id FROM keywords WHERE normalized = 'crispr'")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (paper_id, keyword_id, position) in [
        ("paper-1", genomics, 0),
        ("paper-1", crispr, 1),
        ("paper-2", genomics, 0),
        ("paper-2", crispr, 1),
    ] {
        sqlx::query("INSERT INTO paper_keywords (paper_id, keyword_id, position) VALUES (?, ?, ?)")
            .bind(paper_id)
            .bind(keyword_id)
            .bind(position)
            .execute(&pool)
            .await
            .unwrap();
    }
    (temp, storage, pool)
}

#[tokio::test]
async fn lists_papers_with_camel_case_mapping_and_insight_fields() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let papers = storage.list_papers().await.unwrap();
    assert_eq!(papers.len(), 2);
    let first = &papers[0];
    assert_eq!(first.id, "paper-1");
    assert_eq!(first.short_title.as_deref(), Some("Short One"));
    assert_eq!(first.abstract_text.as_deref(), Some("English abstract"));
    assert_eq!(first.abstract_zh.as_deref(), Some("中文摘要"));
    assert_eq!(first.links.len(), 1);
    assert_eq!(first.links[0].label, "GitHub");
    assert_eq!(first.tags, vec!["Genomics", "CRISPR"]);
    assert!(!first.pool_only);
    assert!(first.library_member);
    assert_eq!(first.collected_date, "2026-12-20");
    assert_eq!(
        first.method_generated_at.as_deref(),
        Some("2026-12-20T03:00:00Z")
    );
    assert_eq!(
        first.contribution_generated_at.as_deref(),
        Some("2026-12-20T04:00:00Z")
    );
    assert_eq!(first.insight_model.as_deref(), Some("model-insight"));
    assert_eq!(
        first.supplementary_url.as_deref(),
        Some("https://example.org/supp")
    );

    let second = &papers[1];
    assert_eq!(second.id, "paper-2");
    assert!(second.pool_only);
    assert_eq!(second.collected_date, "2026-12-20");
    assert_eq!(
        second.pool_added_at.as_deref(),
        Some("2026-12-19T20:00:00Z")
    );
    assert_eq!(second.abstract_text.as_deref(), Some("Pool abstract"));

    let serialized = serde_json::to_value(first).unwrap();
    assert!(serialized.get("abstract").is_some());
    assert!(serialized.get("abstractText").is_none());
    assert!(serialized.get("poolOnly").is_none());
    assert_eq!(serialized["abstractZh"], "中文摘要");
    let serialized_second = serde_json::to_value(second).unwrap();
    assert_eq!(serialized_second["poolOnly"], true);
    assert!(serialized_second.get("libraryMember").is_none());
    assert_eq!(serialized_second["collectedDate"], "2026-12-20");
    assert_eq!(serialized_second["abstract"], "Pool abstract");
}

#[tokio::test]
async fn list_pool_papers_only_keeps_collector_and_untyped_legacy_papers() {
    let (_temp, storage, pool) = seeded_storage().await;
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, abstract, method, contribution, data_code, availability, \
         links_json, tags_json, pool_only, pool_added_at) \
         VALUES ('paper-3', '2026-12-20', 3, '2026-12-16', 'Nature', 'core', \
         'Library PDF', 'Library PDF', '10.1000/three', '', '', '', '', 'verified', '[]', '[]', 1, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, abstract, method, contribution, data_code, availability, \
         links_json, tags_json, pool_only, pool_added_at) \
         VALUES ('paper-4', '2026-12-20', 4, '2026-12-15', 'Nature', 'core', \
         'Collected and Linked', 'Collected Linked', '10.1000/four', '', '', '', '', 'verified', '[]', '[]', 1, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('arXiv', 'extended', 2)")
        .execute(&pool)
        .await
        .unwrap();
    for (name, position) in [("Frontiers in Plant Science", 3), ("Sensors", 4)] {
        sqlx::query("INSERT INTO journals (name, tier, position) VALUES (?, 'extended', ?)")
            .bind(name)
            .bind(position)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, abstract, method, contribution, data_code, availability, \
         links_json, tags_json, pool_only, pool_added_at) \
         VALUES ('paper-5', '2026-12-20', 5, '2026-12-14', 'arXiv', 'extended', \
         'arXiv Paper', 'arXiv Paper', '10.48550/arxiv.2601.12345', '', '', '', '', 'verified', '[]', '[]', 1, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, abstract, method, contribution, data_code, availability, \
         links_json, tags_json, pool_only, pool_added_at) \
         VALUES ('paper-6', '2026-12-20', 6, '2026-12-13', 'Frontiers in Plant Science', 'extended', \
         'Frontiers Paper', 'Frontiers Paper', '10.3389/fpls.2026.1', '', '', '', '', 'verified', '[]', '[]', 1, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, abstract, method, contribution, data_code, availability, \
         links_json, tags_json, pool_only, pool_added_at) \
         VALUES ('paper-7', '2026-12-20', 7, '2026-12-12', 'Sensors', 'extended', \
         'MDPI Paper', 'MDPI Paper', '10.3390/s26010001', '', '', '', '', 'verified', '[]', '[]', 1, '2026-12-20T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (paper_id, source) in [
        ("paper-2", "crossref"),
        ("paper-3", "pdf"),
        ("paper-4", "crossref"),
        ("paper-4", "biorxiv"),
        ("paper-5", "arxiv"),
        ("paper-6", "frontiers"),
        ("paper-6", "openalex"),
        ("paper-7", "mdpi"),
    ] {
        sqlx::query(
            "INSERT INTO paper_sources (paper_id, source, source_id, fetched_at) VALUES (?, ?, ?, '2026-12-20T00:00:00Z')",
        )
        .bind(paper_id)
        .bind(source)
        .bind(format!("{paper_id}-{source}"))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT OR IGNORE INTO library_papers (paper_id, added_at) VALUES (?, '2026-12-20T01:00:00Z')")
            .bind(paper_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let pool_papers = storage.list_pool_papers().await.unwrap();
    assert_eq!(
        pool_papers
            .iter()
            .map(|paper| (paper.id.as_str(), paper.library_member))
            .collect::<Vec<_>>(),
        vec![
            ("paper-1", true),
            ("paper-4", true),
            ("paper-5", true),
            ("paper-6", true),
            ("paper-7", true),
        ]
    );
    assert_eq!(storage.list_papers().await.unwrap().len(), 7);
}

#[tokio::test]
async fn exports_favorites_markdown_with_notes_links_and_ratings() {
    let (_temp, storage, pool) = seeded_storage().await;
    storage.set_favorite("paper-1", true).await.unwrap();
    storage.set_favorite("paper-2", true).await.unwrap();
    let paper_two_note = "待读笔记\n第二行";
    sqlx::query("UPDATE favorites SET note = ?, created_at = '2026-12-20T10:00:00Z' WHERE paper_id = 'paper-2'")
        .bind(paper_two_note)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE favorites SET created_at = '2026-12-19T10:00:00Z' WHERE paper_id = 'paper-1'",
    )
    .execute(&pool)
    .await
    .unwrap();
    storage.set_feedback("paper-1", Some(5)).await.unwrap();
    let markdown = storage.favorites_markdown().await.unwrap();
    assert!(markdown.starts_with("# 论文收藏夹 · 待精读\n\n导出时间："));
    assert!(markdown.contains("## 1. Pool Paper"));
    assert!(markdown.contains("## 2. Paper One"));
    assert!(markdown.contains("- 期刊：Nature｜在线发表：2026-12-19"));
    assert!(markdown.contains("- DOI：[10.1000/one](https://doi.org/10.1000/one)"));
    assert!(markdown.contains("- 评分：非常感兴趣（5 档）"));
    assert!(markdown.contains("- 主题：Genomics、CRISPR"));
    assert!(markdown.contains("### 核心方法\n\nMethod A"));
    assert!(markdown.contains("### 方法学贡献\n\nContribution A"));
    assert!(markdown.contains("### 数据与代码\n\nData A"));
    assert!(markdown.contains("### 公开资源\n\n- [GitHub](https://github.com/example/repo)"));
    assert!(markdown.contains("### 待读笔记 / AI 解读\n\n待读笔记\n第二行"));
    assert!(markdown.contains("PDF：https://example.org/paper-1.pdf"));
    assert!(!markdown.contains("开放获取全文：https://example.org/oa-1"));
    assert!(markdown.contains("### 摘要\n\nPool abstract"));
    assert!(markdown.contains("开放获取全文：https://example.org/oa-2"));
    assert!(markdown.contains("- 评分：未评"));
    let empty_note = FavoriteRecord {
        paper_id: "paper-1".to_owned(),
        folder: "待精读".to_owned(),
        note: "   ".to_owned(),
        created_at: "2026-12-19T10:00:00Z".to_owned(),
        updated_at: "2026-12-19T10:00:00Z".to_owned(),
    };
    let single = dailypaper_storage::favorites_markdown_for_test(
        &storage.list_papers().await.unwrap(),
        &std::collections::BTreeMap::new(),
        &[empty_note],
        "2026/12/21 12:00:00",
    );
    assert!(single.contains("### 待读笔记 / AI 解读\n\n（尚无笔记）"));
    assert!(single.contains("导出时间：2026/12/21 12:00:00"));
}
