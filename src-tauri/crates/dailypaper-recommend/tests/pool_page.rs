mod support;

use std::collections::BTreeMap;

use dailypaper_recommend::{
    RecommendError, get_pool_page, get_pool_page_with_keywords, get_pool_page_with_published,
};
use dailypaper_storage::{LocalPdfRecord, normalize_keyword};

fn local_pdf(paper_id: &str) -> LocalPdfRecord {
    LocalPdfRecord {
        paper_id: paper_id.to_owned(),
        file_name: format!("{paper_id}.pdf"),
        source_url: "https://example.com/paper.pdf".to_owned(),
        downloaded_at: "2026-12-20T00:00:00Z".to_owned(),
        size_bytes: 1024,
        status: "ready".to_owned(),
        error: None,
    }
}

#[tokio::test]
async fn pool_page_paginates_filters_and_slims_related_state() {
    let seeded = support::seeded_storage().await;
    let local_pdfs = BTreeMap::from([
        ("p1".to_owned(), local_pdf("p1")),
        ("p4".to_owned(), local_pdf("p4")),
    ]);

    let first = get_pool_page(
        &seeded.storage,
        &local_pdfs,
        Some("2026-12-20".to_owned()),
        "",
        "",
        "all",
        "",
        1,
        2,
    )
    .await
    .unwrap();
    assert!(first.ok);
    assert_eq!(first.date.as_deref(), Some("2026-12-20"));
    assert_eq!(first.sort, "published");
    assert_eq!(first.pool_total, 5);
    assert_eq!(first.base_total, 4);
    assert_eq!(
        first
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p2"]
    );
    assert_eq!(first.run_line, "2026-12-20 Recent · 论文池 4 篇");
    assert_eq!(
        first
            .date_options
            .iter()
            .map(|option| (option.value.as_str(), option.count))
            .collect::<Vec<_>>(),
        vec![("", 5), ("2026-12-20", 4), ("2026-12-19", 1)]
    );
    assert_eq!(first.date_options[0].label, "全部日期（5）");
    assert_eq!(
        first
            .journal_options
            .iter()
            .map(|option| option.label.as_str())
            .collect::<Vec<_>>(),
        vec!["全部期刊（4）", "Nature（2）", "Science（1）", "Cell（1）"]
    );

    let payload = &first.payload;
    assert_eq!(payload.page, 1);
    assert_eq!(payload.page_size, 2);
    assert_eq!(payload.total, 4);
    assert_eq!(payload.total_pages, 2);
    assert_eq!(
        payload
            .ratings
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
            .collect::<Vec<_>>(),
        vec![("p1", 5), ("p2", 4)]
    );
    assert_eq!(
        payload.ratings_labels.get("5").map(String::as_str),
        Some("非常感兴趣")
    );
    assert_eq!(
        payload
            .favorites
            .iter()
            .map(|favorite| favorite.paper_id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1"]
    );
    assert_eq!(
        payload
            .local_pdfs
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["p1"]
    );
    assert_eq!(
        payload
            .recommendation
            .scores
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["p1", "p2"]
    );
    assert!(payload.recommendation.has_signal);
    assert_eq!(payload.recommendation.stats.rated, 4);

    let second = get_pool_page(
        &seeded.storage,
        &local_pdfs,
        Some("2026-12-20".to_owned()),
        "",
        "",
        "all",
        "published",
        2,
        2,
    )
    .await
    .unwrap();
    assert_eq!(
        second
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p4", "p3"]
    );
    assert!(!second.payload.ratings.contains_key("p4"));
    assert_eq!(second.payload.ratings.get("p3"), Some(&3));
    assert_eq!(
        second
            .payload
            .favorites
            .iter()
            .map(|favorite| favorite.paper_id.as_str())
            .collect::<Vec<_>>(),
        vec!["p3"]
    );
    assert_eq!(
        second
            .payload
            .local_pdfs
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["p4"]
    );
    let top_source = second.payload.recommendation.scores["p4"]
        .top_positive
        .as_ref()
        .expect("positive source should be filled");
    assert_eq!(top_source.paper_id, "p1");
    assert_eq!(
        top_source.title.as_deref(),
        Some("Long-read cancer sequencing")
    );
    assert_eq!(top_source.short_title.as_deref(), Some("Long-read cancer"));
}

#[tokio::test]
async fn interest_sort_places_unrated_between_four_and_three() {
    let seeded = support::seeded_storage().await;
    let page = get_pool_page(
        &seeded.storage,
        &BTreeMap::new(),
        None,
        "",
        "",
        "all",
        "interest",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(page.sort, "interest");
    assert_eq!(page.base_total, 5);
    assert_eq!(
        page.items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p2", "p4", "p3", "p5"]
    );
}

#[tokio::test]
async fn pool_page_only_shows_collector_papers_and_exposes_library_state() {
    let seeded = support::seeded_storage().await;
    for (paper_id, source) in [
        ("p1", "crossref"),
        ("p1", "europepmc"),
        ("p2", "crossref"),
        ("p3", "pdf"),
        ("p5", "biorxiv"),
    ] {
        sqlx::query(
            "INSERT INTO paper_sources (paper_id, source, source_id, fetched_at) VALUES (?, ?, ?, '2026-12-20T00:00:00Z')",
        )
        .bind(paper_id)
        .bind(source)
        .bind(format!("{paper_id}-{source}"))
        .execute(&seeded.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO library_papers (paper_id, added_at) VALUES ('p1', '2026-12-20T01:00:00Z')",
    )
    .execute(&seeded.pool)
    .await
    .unwrap();

    let page = get_pool_page(
        &seeded.storage,
        &BTreeMap::new(),
        None,
        "",
        "",
        "all",
        "published",
        1,
        10,
    )
    .await
    .unwrap();

    assert_eq!(
        page.items
            .iter()
            .map(|paper| (paper.id.as_str(), paper.library_member))
            .collect::<Vec<_>>(),
        vec![("p1", true), ("p4", false), ("p5", false)]
    );
    assert_eq!(page.base_total, 3);
}

#[tokio::test]
async fn supports_query_keyword_journal_and_reset_rules() {
    let seeded = support::seeded_storage().await;
    let empty: BTreeMap<String, LocalPdfRecord> = BTreeMap::new();

    let searched = get_pool_page(
        &seeded.storage,
        &empty,
        None,
        "long-read cancer",
        "",
        "all",
        "published",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(searched.query, "long-read cancer");
    assert_eq!(searched.tokens, vec!["long-read", "cancer"]);
    assert_eq!(
        searched
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1"]
    );

    let keyword = get_pool_page(
        &seeded.storage,
        &empty,
        Some("2026-12-20".to_owned()),
        "",
        "  long   read ",
        "all",
        "published_asc",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(keyword.keyword, "Long Read");
    assert_eq!(
        normalize_keyword("Long Read"),
        normalize_keyword(&keyword.keyword)
    );
    assert_eq!(keyword.sort, "published_asc");
    assert_eq!(
        keyword
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p4", "p1"]
    );

    let unknown_keyword = get_pool_page(
        &seeded.storage,
        &empty,
        None,
        "",
        "  missing   topic ",
        "all",
        "published",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(unknown_keyword.keyword, "missing topic");
    assert!(unknown_keyword.items.is_empty());
    assert_eq!(unknown_keyword.payload.total, 0);

    let journal = get_pool_page(
        &seeded.storage,
        &empty,
        Some("2026-12-20".to_owned()),
        "",
        "",
        "Nature",
        "published",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(journal.journal, "Nature");
    assert_eq!(
        journal
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p4"]
    );

    let reset_journal = get_pool_page(
        &seeded.storage,
        &empty,
        Some("2026-12-20".to_owned()),
        "",
        "",
        "Missing Journal",
        "published",
        1,
        10,
    )
    .await
    .unwrap();
    assert_eq!(reset_journal.journal, "all");
    assert_eq!(reset_journal.payload.total, 4);
}

async fn pool_keywords_page(
    seeded: &support::Seeded,
    keywords: &[&str],
) -> dailypaper_recommend::PoolPageResponse {
    let empty: BTreeMap<String, LocalPdfRecord> = BTreeMap::new();
    let values: Vec<String> = keywords.iter().map(|value| (*value).to_owned()).collect();
    get_pool_page_with_keywords(
        &seeded.storage,
        &empty,
        None,
        "",
        "",
        &values,
        "all",
        "published",
        1,
        10,
        "",
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn multiple_and_custom_keywords_use_and_semantics() {
    let seeded = support::seeded_storage().await;
    let combined = pool_keywords_page(&seeded, &["long read", "cancer"]).await;
    assert_eq!(combined.keywords, vec!["Long Read", "cancer"]);
    assert_eq!(combined.keyword, "Long Read");
    assert_eq!(
        combined
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1"]
    );
    assert_eq!(combined.payload.total, 1);

    let other = pool_keywords_page(&seeded, &["long read", "microbiome"]).await;
    assert_eq!(
        other
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p4"]
    );

    let custom = pool_keywords_page(&seeded, &["CRISPR", "immunology"]).await;
    assert_eq!(custom.keywords, vec!["CRISPR", "immunology"]);
    assert_eq!(
        custom
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p2"]
    );

    let missing = pool_keywords_page(&seeded, &["long read", "missing"]).await;
    assert!(missing.items.is_empty());
    assert_eq!(missing.keywords, vec!["Long Read", "missing"]);
    assert_eq!(missing.payload.total, 0);

    let deduped = pool_keywords_page(&seeded, &["long read", "  LONG   READ "]).await;
    assert_eq!(deduped.keywords, vec!["Long Read"]);
    assert_eq!(deduped.payload.total, 2);

    let empty: BTreeMap<String, LocalPdfRecord> = BTreeMap::new();
    let too_many = vec!["topic".to_owned(); 21];
    let error = get_pool_page_with_keywords(
        &seeded.storage,
        &empty,
        None,
        "",
        "",
        &too_many,
        "all",
        "published",
        1,
        10,
        "",
    )
    .await
    .unwrap_err();
    assert!(matches!(
        error,
        RecommendError::InvalidInput(message) if message == "keywords 最多 20 个"
    ));
}

#[tokio::test]
async fn validates_dates_paging_and_filter_lengths() {
    let seeded = support::seeded_storage().await;
    let empty: BTreeMap<String, LocalPdfRecord> = BTreeMap::new();
    let invalid_date = get_pool_page(
        &seeded.storage,
        &empty,
        Some("2026/12/20".to_owned()),
        "",
        "",
        "all",
        "published",
        1,
        10,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(invalid_date, RecommendError::InvalidInput(message) if message == "日期必须为 YYYY-MM-DD")
    );

    assert!(matches!(
        get_pool_page(&seeded.storage, &empty, None, "", "", "all", "published", 0, 10).await,
        Err(RecommendError::InvalidInput(message)) if message == "page 必须是正整数"
    ));
    for size in [0, 101] {
        assert!(matches!(
            get_pool_page(&seeded.storage, &empty, None, "", "", "all", "published", 1, size).await,
            Err(RecommendError::InvalidInput(message)) if message == "pageSize 必须是 1–100 的整数"
        ));
    }
    let long_query = "x".repeat(501);
    assert!(matches!(
        get_pool_page(&seeded.storage, &empty, None, &long_query, "", "all", "published", 1, 10).await,
        Err(RecommendError::InvalidInput(message)) if message == "query 过长"
    ));
    let long_keyword = "x".repeat(201);
    assert!(matches!(
        get_pool_page(&seeded.storage, &empty, None, "", &long_keyword, "all", "published", 1, 10).await,
        Err(RecommendError::InvalidInput(message)) if message == "keyword 过长"
    ));
}
#[tokio::test]
async fn filters_by_exact_published_date() {
    let seeded = support::seeded_storage().await;
    let empty: BTreeMap<String, LocalPdfRecord> = BTreeMap::new();
    let by_date = get_pool_page_with_published(
        &seeded.storage,
        &empty,
        None,
        "",
        "",
        "all",
        "published",
        1,
        10,
        "2026-12-19",
    )
    .await
    .unwrap();
    assert_eq!(by_date.published, "2026-12-19");
    assert_eq!(
        by_date
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1"]
    );
    assert_eq!(by_date.payload.total, 1);

    let no_match = get_pool_page_with_published(
        &seeded.storage,
        &empty,
        None,
        "",
        "",
        "all",
        "published",
        1,
        10,
        "2030-01-01",
    )
    .await
    .unwrap();
    assert!(no_match.items.is_empty());
    assert_eq!(no_match.payload.total, 0);

    let too_long = "x".repeat(33);
    assert!(matches!(
        get_pool_page_with_published(
            &seeded.storage,
            &empty,
            None,
            "",
            "",
            "all",
            "published",
            1,
            10,
            &too_long,
        )
        .await,
        Err(RecommendError::InvalidInput(message)) if message == "published 过长"
    ));
}
