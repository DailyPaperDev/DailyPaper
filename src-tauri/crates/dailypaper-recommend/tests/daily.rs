mod support;

use dailypaper_recommend::{
    RecommendError, ensure_daily_recommendation, rebuild_daily_recommendation,
};
use tempfile::tempdir;

#[tokio::test]
async fn ensure_creates_snapshot_once_and_tracks_completion() {
    let seeded = support::seeded_storage().await;
    let created = ensure_daily_recommendation(&seeded.storage, "2026-12-20", Some(2))
        .await
        .unwrap();
    assert!(created.ok);
    assert!(created.created);
    assert_eq!(created.rebuilt, None);
    assert_eq!(created.date, "2026-12-20");
    assert_eq!(created.recommended_ids.len(), 2);
    assert!(!created.completed);

    let saved = seeded.storage.list_daily_recommendations().await.unwrap();
    let stored = saved.get("2026-12-20").unwrap();
    assert_eq!(stored.pool_count, 4);
    assert_eq!(stored.target_size, 2);
    assert_eq!(stored.recommended_ids, created.recommended_ids);
    assert!(!stored.created_at.is_empty());
    let created_at = stored.created_at.clone();

    for paper_id in &created.recommended_ids {
        seeded
            .storage
            .set_feedback(paper_id, Some(4))
            .await
            .unwrap();
    }
    let existing = ensure_daily_recommendation(&seeded.storage, "2026-12-20", Some(2))
        .await
        .unwrap();
    assert!(!existing.created);
    assert_eq!(existing.recommended_ids, created.recommended_ids);
    assert!(existing.completed);
    assert_eq!(
        seeded
            .storage
            .list_daily_recommendations()
            .await
            .unwrap()
            .get("2026-12-20")
            .unwrap()
            .created_at,
        created_at
    );

    let single_day = ensure_daily_recommendation(&seeded.storage, "2026-12-19", None)
        .await
        .unwrap();
    assert!(single_day.created);
    assert_eq!(single_day.recommended_ids, vec!["p5"]);
    assert!(!single_day.completed);
    let stored = seeded.storage.list_daily_recommendations().await.unwrap();
    let day19 = stored.get("2026-12-19").unwrap();
    assert_eq!(day19.pool_count, 1);
    assert_eq!(day19.target_size, 1);
    let repeated = ensure_daily_recommendation(&seeded.storage, "2026-12-19", None)
        .await
        .unwrap();
    assert!(!repeated.created);
    assert_eq!(repeated.recommended_ids, vec!["p5"]);
    assert!(repeated.completed);
}

#[tokio::test]
async fn ensure_defaults_size_and_validates_inputs() {
    let seeded = support::seeded_storage().await;
    let all = ensure_daily_recommendation(&seeded.storage, "2026-12-20", None)
        .await
        .unwrap();
    assert!(all.created);
    assert_eq!(all.recommended_ids.len(), 4);

    assert!(matches!(
        ensure_daily_recommendation(&seeded.storage, "2026/12/20", None).await,
        Err(RecommendError::InvalidInput(message)) if message == "推荐日期必须为 YYYY-MM-DD"
    ));
    for size in [0, 101] {
        assert!(matches!(
            ensure_daily_recommendation(&seeded.storage, "2026-12-19", Some(size)).await,
            Err(RecommendError::InvalidInput(message)) if message == "每日推荐数量必须是 1–100 的整数"
        ));
    }
    let missing_day = ensure_daily_recommendation(&seeded.storage, "2026-12-18", None)
        .await
        .unwrap_err();
    assert!(
        matches!(missing_day, RecommendError::InvalidInput(message) if message == "该日期没有采集到论文")
    );
}

#[tokio::test]
async fn rebuild_replaces_incomplete_and_freezes_completed_snapshot() {
    let seeded = support::seeded_storage().await;
    sqlx::query(
        "INSERT INTO daily_recommendations \
         (recommend_date, created_at, pool_count, target_size, recommended_json) \
         VALUES ('2026-12-20', '2020-01-01T00:00:00Z', 4, 1, '[\"p4\"]')",
    )
    .execute(&seeded.pool)
    .await
    .unwrap();

    let rebuilt = rebuild_daily_recommendation(&seeded.storage, "2026-12-20", Some(2))
        .await
        .unwrap();
    assert!(rebuilt.ok);
    assert!(rebuilt.created);
    assert_eq!(rebuilt.rebuilt, Some(true));
    assert_eq!(rebuilt.recommended_ids.len(), 2);
    assert!(!rebuilt.completed);

    let snapshot = seeded.storage.list_daily_recommendations().await.unwrap();
    let stored = snapshot.get("2026-12-20").unwrap();
    assert_eq!(stored.recommended_ids, rebuilt.recommended_ids);
    assert_eq!(stored.target_size, 2);
    assert_eq!(stored.pool_count, 4);
    assert_ne!(stored.created_at, "2020-01-01T00:00:00Z");
    let frozen_at = stored.created_at.clone();
    let frozen_ids = stored.recommended_ids.clone();

    for paper_id in &frozen_ids {
        seeded
            .storage
            .set_feedback(paper_id, Some(5))
            .await
            .unwrap();
    }
    seeded
        .storage
        .set_recommendation_profile(&["unrelated".to_owned()], "", false)
        .await
        .unwrap();
    let frozen = rebuild_daily_recommendation(&seeded.storage, "2026-12-20", Some(1))
        .await
        .unwrap();
    assert!(!frozen.created);
    assert_eq!(frozen.rebuilt, Some(false));
    assert!(frozen.completed);
    assert_eq!(frozen.recommended_ids, frozen_ids);
    let after = seeded.storage.list_daily_recommendations().await.unwrap();
    let stored = after.get("2026-12-20").unwrap();
    assert_eq!(stored.created_at, frozen_at);
    assert_eq!(stored.target_size, 2);

    let fresh_temp = tempdir().unwrap();
    let fresh = dailypaper_storage::Storage::open(fresh_temp.path().join("fresh.db"))
        .await
        .unwrap();
    assert!(matches!(
        rebuild_daily_recommendation(&fresh, "2026-12-20", None).await,
        Err(RecommendError::InvalidInput(message)) if message == "该日期没有采集到论文"
    ));
    assert!(matches!(
        rebuild_daily_recommendation(&fresh, "bad", None).await,
        Err(RecommendError::InvalidInput(message)) if message == "推荐日期必须为 YYYY-MM-DD"
    ));
    assert!(matches!(
        rebuild_daily_recommendation(&fresh, "2026-12-20", Some(101)).await,
        Err(RecommendError::InvalidInput(message)) if message == "每日推荐数量必须是 1–100 的整数"
    ));
}

#[tokio::test]
async fn rebuild_creates_missing_snapshot() {
    let seeded = support::seeded_storage().await;
    let response = rebuild_daily_recommendation(&seeded.storage, "2026-12-20", Some(2))
        .await
        .unwrap();
    assert!(response.created);
    assert_eq!(response.rebuilt, Some(true));
    assert_eq!(response.recommended_ids.len(), 2);
    assert!(!response.completed);
    let saved = seeded.storage.list_daily_recommendations().await.unwrap();
    assert_eq!(
        saved.get("2026-12-20").unwrap().recommended_ids,
        response.recommended_ids
    );
}

async fn insert_biorxiv_paper(pool: &sqlx::SqlitePool, id: &str, position: i64) {
    sqlx::query(
        "INSERT OR IGNORE INTO journals (name, tier, position) \
         VALUES ('bioRxiv', 'extended', 10)",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
         title, short_title, doi, method, contribution, data_code, availability, \
         links_json, tags_json, abstract, pool_only) \
         VALUES (?, '2026-12-20', ?, '2026-12-21', 'bioRxiv', 'extended', ?, NULL, ?, \
         '', '', '', 'verified', '[]', '[]', ?, 0)",
    )
    .bind(id)
    .bind(position)
    .bind(format!("bioRxiv genome preprint {id}"))
    .bind(format!("10.1101/2026.12.20.{id}"))
    .bind(format!(
        "A long bioRxiv abstract for {id} with genome sequencing results."
    ))
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn refreshes_stale_incomplete_snapshot_and_recommends_biorxiv() {
    let seeded = support::seeded_storage().await;
    sqlx::query("DELETE FROM feedback")
        .execute(&seeded.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO daily_recommendations \
         (recommend_date, created_at, pool_count, target_size, recommended_json) \
         VALUES ('2026-12-20', '2020-01-01T00:00:00Z', 4, 1, '[\"p1\"]')",
    )
    .execute(&seeded.pool)
    .await
    .unwrap();
    for (offset, id) in ["b1", "b2", "b3", "b4", "b5"].into_iter().enumerate() {
        insert_biorxiv_paper(&seeded.pool, id, 10 + offset as i64).await;
    }

    let refreshed = ensure_daily_recommendation(&seeded.storage, "2026-12-20", Some(4))
        .await
        .unwrap();
    assert!(refreshed.ok);
    assert!(!refreshed.created);
    assert_eq!(refreshed.rebuilt, Some(true));
    assert_eq!(refreshed.recommended_ids.len(), 4);
    assert!(
        refreshed
            .recommended_ids
            .iter()
            .any(|id| id.starts_with('b')),
        "bioRxiv preprints should be included in the default diverse recommendation: {:?}",
        refreshed.recommended_ids
    );
    let saved = seeded.storage.list_daily_recommendations().await.unwrap();
    let stored = saved.get("2026-12-20").unwrap();
    assert_eq!(stored.pool_count, 9);
    assert_eq!(stored.target_size, 4);
    assert_ne!(stored.created_at, "2020-01-01T00:00:00Z");
    let refreshed_ids = refreshed.recommended_ids.clone();

    let same_pool = ensure_daily_recommendation(&seeded.storage, "2026-12-20", Some(4))
        .await
        .unwrap();
    assert!(!same_pool.created);
    assert_eq!(same_pool.rebuilt, None);
    assert_eq!(same_pool.recommended_ids, refreshed_ids);

    for paper_id in &refreshed_ids {
        seeded
            .storage
            .set_feedback(paper_id, Some(4))
            .await
            .unwrap();
    }
    insert_biorxiv_paper(&seeded.pool, "b6", 20).await;
    let frozen = ensure_daily_recommendation(&seeded.storage, "2026-12-20", Some(4))
        .await
        .unwrap();
    assert!(!frozen.created);
    assert_eq!(frozen.rebuilt, None);
    assert!(frozen.completed);
    assert_eq!(frozen.recommended_ids, refreshed_ids);
    let saved = seeded.storage.list_daily_recommendations().await.unwrap();
    assert_eq!(
        saved.get("2026-12-20").unwrap().recommended_ids,
        refreshed_ids
    );
    assert_eq!(saved.get("2026-12-20").unwrap().pool_count, 9);
}
