mod support;

use std::collections::BTreeMap;

use dailypaper_recommend::{RecommendError, get_recommendations_page};
use dailypaper_storage::{LocalPdfRecord, Storage};
use tempfile::tempdir;

async fn insert_snapshot(pool: &sqlx::SqlitePool, date: &str, ids: &[&str]) {
    let raw = serde_json::to_string(ids).unwrap();
    sqlx::query(
        "INSERT INTO daily_recommendations \
         (recommend_date, created_at, pool_count, target_size, recommended_json) \
         VALUES (?, '2026-12-21T00:00:00Z', 1, ?, ?) \
         ON CONFLICT(recommend_date) DO UPDATE SET \
         created_at = excluded.created_at, target_size = excluded.target_size, \
         recommended_json = excluded.recommended_json",
    )
    .bind(date)
    .bind(ids.len() as i64)
    .bind(raw)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn pending_day_reports_latest_record_and_empty_payload() {
    let seeded = support::seeded_storage().await;
    let response = get_recommendations_page(&seeded.storage, &BTreeMap::new(), None, 1, 10, false)
        .await
        .unwrap();
    assert!(response.ok);
    assert_eq!(response.date.as_deref(), Some("2026-12-20"));
    assert_eq!(
        response
            .records
            .iter()
            .map(|record| record.date.as_str())
            .collect::<Vec<_>>(),
        vec!["2026-12-20", "2026-12-19"]
    );
    assert_eq!(response.records[0].pool_count, 4);
    assert_eq!(response.records[1].pool_count, 1);
    assert!(response.records[0].recommended_ids.is_none());
    assert!(!response.records[0].completed);

    let record = response.record.as_ref().unwrap();
    assert_eq!(record.date, "2026-12-20");
    assert_eq!(record.pool_count, 4);
    assert_eq!(record.pool_ids, vec!["p1", "p2", "p3", "p4"]);
    assert!(record.recommended_ids.is_none());
    assert!(!record.completed);
    assert!(!response.complete);
    assert!(!response.has_recommended);
    assert!(!response.has_groups);
    assert!(response.show_empty);
    assert_eq!(response.empty_kind, "pending");
    assert_eq!(response.meta, "当日收集 4 篇");
    assert!(response.sections.is_empty());
    assert_eq!(response.today_visible, 0);
    assert_eq!(response.others_visible, 0);
    assert_eq!(response.recommended_visible, 0);
    assert_eq!(response.hidden_recommended, 0);
    assert_eq!(response.hidden_all, 1);
    assert_eq!(response.paper_count, 5);
    assert_eq!(response.pool_count, 4);
    assert!(!response.show_hidden);

    let payload = &response.payload;
    assert_eq!(payload.page, 1);
    assert_eq!(payload.page_size, 10);
    assert_eq!(payload.total, 0);
    assert_eq!(payload.total_pages, 1);
    assert!(payload.ratings.is_empty());
    assert!(payload.favorites.is_empty());
    assert!(payload.recommendation.scores.is_empty());
    assert!(payload.recommendation.has_signal);
    assert_eq!(payload.recommendation.stats.total, 5);
    assert_eq!(payload.recommendation.stats.rated, 4);
    assert_eq!(payload.recommendation.stats.positive, 2);
    assert_eq!(payload.recommendation.stats.negative, 1);
    assert_eq!(payload.recommendation.stats.neutral, 1);
    assert!(!payload.recommendation.positive_tags.is_empty());
    assert!(
        payload
            .recommendation
            .negative_tags
            .contains(&"ecology".to_owned())
    );

    let older = get_recommendations_page(
        &seeded.storage,
        &BTreeMap::new(),
        Some("2026-12-19".to_owned()),
        1,
        10,
        false,
    )
    .await
    .unwrap();
    let record = older.record.as_ref().unwrap();
    assert_eq!(record.date, "2026-12-19");
    assert_eq!(record.pool_ids, vec!["p5"]);
    assert_eq!(older.date.as_deref(), Some("2026-12-19"));
}

#[tokio::test]
async fn complete_day_splits_sections_and_respects_hidden_visibility() {
    let seeded = support::seeded_storage().await;
    insert_snapshot(&seeded.pool, "2026-12-20", &["p1", "p2", "p3"]).await;
    let local_pdfs = BTreeMap::from([(
        "p1".to_owned(),
        LocalPdfRecord {
            paper_id: "p1".to_owned(),
            file_name: "p1.pdf".to_owned(),
            source_url: "https://example.com/p1.pdf".to_owned(),
            downloaded_at: "2026-12-20T00:00:00Z".to_owned(),
            size_bytes: 99,
            status: "ready".to_owned(),
            error: None,
        },
    )]);
    let response = get_recommendations_page(&seeded.storage, &local_pdfs, None, 1, 10, false)
        .await
        .unwrap();
    let record = response.record.as_ref().unwrap();
    assert_eq!(
        record.recommended_ids.as_deref(),
        Some(&["p1".to_owned(), "p2".to_owned(), "p3".to_owned()][..])
    );
    assert!(record.completed);
    assert!(response.complete);
    assert!(response.has_recommended);
    assert!(response.has_groups);
    assert!(!response.show_empty);
    assert_eq!(response.empty_kind, "");
    assert_eq!(response.meta, "当日收集 4 篇 · 今日推荐 3 篇 · 其他 1 篇");
    assert_eq!(response.sections.len(), 2);
    assert_eq!(response.sections[0].key, "today");
    assert_eq!(response.sections[0].title, "今日推荐");
    assert_eq!(
        response.sections[0]
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p2", "p3"]
    );
    assert_eq!(response.sections[1].key, "others");
    assert_eq!(response.sections[1].title, "其他论文 · 按感兴趣程度");
    assert_eq!(
        response.sections[1]
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p4"]
    );
    assert_eq!(response.today_visible, 3);
    assert_eq!(response.others_visible, 1);
    assert_eq!(response.recommended_visible, 3);
    assert_eq!(response.hidden_recommended, 0);
    assert_eq!(response.hidden_all, 1);
    assert_eq!(response.pool_count, 4);

    let payload = &response.payload;
    assert_eq!(payload.total, 4);
    assert_eq!(payload.total_pages, 1);
    assert_eq!(payload.ratings.len(), 3);
    assert_eq!(payload.ratings.get("p1"), Some(&5));
    assert!(!payload.ratings.contains_key("p4"));
    assert_eq!(
        payload
            .favorites
            .iter()
            .map(|favorite| favorite.paper_id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p3"]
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
        vec!["p1", "p2", "p3", "p4"]
    );

    let with_hidden = get_recommendations_page(&seeded.storage, &local_pdfs, None, 1, 10, true)
        .await
        .unwrap();
    assert_eq!(
        with_hidden.meta,
        "当日收集 4 篇 · 今日推荐 3 篇 · 其他 2 篇"
    );
    assert_eq!(with_hidden.others_visible, 2);
    assert_eq!(
        with_hidden.sections[1]
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p4", "p5"]
    );
    assert_eq!(with_hidden.payload.total, 5);

    let page_two = get_recommendations_page(&seeded.storage, &local_pdfs, None, 2, 2, true)
        .await
        .unwrap();
    assert_eq!(page_two.payload.total, 5);
    assert_eq!(page_two.payload.total_pages, 3);
    assert_eq!(
        page_two
            .sections
            .iter()
            .map(|section| (section.key.as_str(), section.items.len()))
            .collect::<Vec<_>>(),
        vec![("today", 1), ("others", 1)]
    );
    assert_eq!(page_two.sections[0].items[0].id, "p3");
    assert_eq!(page_two.sections[1].items[0].id, "p4");
}

#[tokio::test]
async fn incomplete_and_hidden_recommendations_drive_empty_states() {
    let seeded = support::seeded_storage().await;
    insert_snapshot(&seeded.pool, "2026-12-20", &["p1", "p4"]).await;
    let incomplete =
        get_recommendations_page(&seeded.storage, &BTreeMap::new(), None, 1, 10, false)
            .await
            .unwrap();
    assert!(incomplete.has_recommended);
    assert!(!incomplete.complete);
    assert!(incomplete.has_groups);
    assert_eq!(incomplete.meta, "今日推荐 2 篇 · 当日收集 4 篇");
    assert_eq!(incomplete.empty_kind, "");
    assert_eq!(incomplete.sections.len(), 1);
    assert_eq!(incomplete.sections[0].key, "incomplete");
    assert_eq!(incomplete.sections[0].title, "");
    assert_eq!(
        incomplete.sections[0]
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p4"]
    );
    assert_eq!(incomplete.today_visible, 2);
    assert_eq!(incomplete.recommended_visible, 2);

    insert_snapshot(&seeded.pool, "2026-12-20", &["ghost"]).await;
    let ghost = get_recommendations_page(&seeded.storage, &BTreeMap::new(), None, 1, 10, false)
        .await
        .unwrap();
    assert!(ghost.has_recommended);
    assert!(!ghost.complete);
    assert!(ghost.show_empty);
    assert!(!ghost.has_groups);
    assert_eq!(ghost.empty_kind, "incomplete-hidden");
    assert_eq!(ghost.meta, "今日推荐 0 篇 · 当日收集 4 篇");
    assert_eq!(ghost.payload.total, 0);
    assert_eq!(ghost.recommended_visible, 0);
}

#[tokio::test]
async fn complete_snapshot_hides_hidden_recommended_items() {
    let seeded = support::seeded_storage().await;
    insert_snapshot(&seeded.pool, "2026-12-19", &["p5"]).await;
    let hidden = get_recommendations_page(
        &seeded.storage,
        &BTreeMap::new(),
        Some("2026-12-19".to_owned()),
        1,
        10,
        false,
    )
    .await
    .unwrap();
    assert!(hidden.complete);
    assert_eq!(hidden.pool_count, 1);
    assert_eq!(hidden.meta, "当日收集 1 篇 · 今日推荐 0 篇 · 其他 4 篇");
    assert_eq!(hidden.today_visible, 0);
    assert_eq!(hidden.others_visible, 4);
    assert_eq!(hidden.recommended_visible, 0);
    assert_eq!(hidden.hidden_recommended, 1);
    assert_eq!(hidden.sections.len(), 1);
    assert_eq!(hidden.sections[0].key, "others");
    assert_eq!(
        hidden.sections[0]
            .items
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>(),
        vec!["p1", "p2", "p4", "p3"]
    );

    let shown = get_recommendations_page(
        &seeded.storage,
        &BTreeMap::new(),
        Some("2026-12-19".to_owned()),
        1,
        10,
        true,
    )
    .await
    .unwrap();
    assert_eq!(shown.meta, "当日收集 1 篇 · 今日推荐 1 篇 · 其他 4 篇");
    assert_eq!(shown.sections.len(), 2);
    assert_eq!(shown.sections[0].key, "today");
    assert_eq!(shown.sections[0].items[0].id, "p5");
    assert_eq!(shown.today_visible, 1);
    assert_eq!(shown.recommended_visible, 1);
    assert_eq!(shown.hidden_recommended, 1);
    assert_eq!(shown.hidden_all, 1);
}

#[tokio::test]
async fn empty_database_and_invalid_queries_are_handled() {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("empty.db")).await.unwrap();
    let empty = get_recommendations_page(&storage, &BTreeMap::new(), None, 1, 10, false)
        .await
        .unwrap();
    assert_eq!(empty.date, None);
    assert!(empty.records.is_empty());
    assert!(empty.record.is_none());
    assert!(empty.show_empty);
    assert_eq!(empty.empty_kind, "no-papers");
    assert_eq!(empty.meta, "论文池 0 篇");
    assert_eq!(empty.paper_count, 0);
    assert_eq!(empty.payload.total_pages, 1);
    assert!(!empty.payload.recommendation.has_signal);

    assert!(matches!(
        get_recommendations_page(&storage, &BTreeMap::new(), Some("bad".to_owned()), 1, 10, false).await,
        Err(RecommendError::InvalidInput(message)) if message == "日期必须为 YYYY-MM-DD"
    ));
    assert!(matches!(
        get_recommendations_page(&storage, &BTreeMap::new(), None, 0, 10, false).await,
        Err(RecommendError::InvalidInput(message)) if message == "page 必须是正整数"
    ));
    assert!(matches!(
        get_recommendations_page(&storage, &BTreeMap::new(), None, 1, 101, false).await,
        Err(RecommendError::InvalidInput(message)) if message == "pageSize 必须是 1–100 的整数"
    ));
}

#[tokio::test]
async fn date_summary_visible_count_matches_the_visible_page_total() {
    let seeded = support::seeded_storage().await;
    insert_snapshot(&seeded.pool, "2026-12-20", &["p1", "p2", "p4"]).await;
    sqlx::query("UPDATE feedback SET rating = 1 WHERE paper_id = 'p2'")
        .execute(&seeded.pool)
        .await
        .unwrap();

    let hidden = get_recommendations_page(&seeded.storage, &BTreeMap::new(), None, 1, 10, false)
        .await
        .unwrap();
    assert_eq!(hidden.records[0].date, "2026-12-20");
    assert_eq!(hidden.records[0].pool_count, 4);
    assert_eq!(hidden.records[0].visible_count, 2);
    assert_eq!(hidden.records[0].visible_count, hidden.payload.total);

    let shown = get_recommendations_page(&seeded.storage, &BTreeMap::new(), None, 1, 10, true)
        .await
        .unwrap();
    assert_eq!(shown.records[0].visible_count, 3);
    assert_eq!(shown.records[0].visible_count, shown.payload.total);
}
