mod support;

use dailypaper_storage::{RecommendationProfile, Storage, StorageError};
use tempfile::tempdir;

async fn seeded_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

#[tokio::test]
async fn validates_saves_and_cleans_keyword_profiles() {
    let (_temp, storage, _pool) = seeded_storage().await;
    assert_eq!(
        storage.recommendation_profile().await.unwrap(),
        RecommendationProfile::default()
    );

    let long_description = "x".repeat(1001);
    let cases = [
        (
            (0..21)
                .map(|index| format!("word-{index}"))
                .collect::<Vec<_>>(),
            String::new(),
            false,
            "关键词最多 20 个",
        ),
        (
            vec!["x".repeat(41)],
            String::new(),
            false,
            "单个关键词不能超过 40 个字符",
        ),
        (
            vec!["genome".to_owned()],
            long_description,
            false,
            "描述不能超过 1000 个字符",
        ),
        (
            Vec::new(),
            String::new(),
            true,
            "启用 AI 辅助推荐前请填写关键词或描述",
        ),
    ];
    for (keywords, description, ai_enabled, expected) in cases {
        let error = storage
            .set_recommendation_profile(&keywords, &description, ai_enabled)
            .await
            .unwrap_err();
        assert!(
            matches!(&error, StorageError::InvalidValue(message) if message == expected),
            "unexpected error: {error}"
        );
    }
    assert_eq!(
        storage.recommendation_profile().await.unwrap(),
        RecommendationProfile::default()
    );

    let saved = storage
        .set_recommendation_profile(
            &[
                " Synthetic ".to_owned(),
                " synthetic ".to_owned(),
                "ＡＢＣ".to_owned(),
                "abc".to_owned(),
                "  spaced   term  ".to_owned(),
                "   ".to_owned(),
            ],
            "  research   paper  ",
            false,
        )
        .await
        .unwrap();
    assert_eq!(saved.keywords, vec!["Synthetic", "ＡＢＣ", "spaced term"]);
    assert_eq!(saved.description, "research   paper");
    assert!(!saved.ai_enabled);
    assert!(saved.ai_keywords.is_empty());
    assert!(saved.ai_summary.is_empty());
    assert_eq!(saved.ai_model, None);
    assert_eq!(saved.ai_error, None);
    assert!(saved.has_intent);
    assert_eq!(saved.mode, "keyword");
    assert!(saved.updated_at.is_some());
    assert_eq!(storage.recommendation_profile().await.unwrap(), saved);

    let cleared = storage
        .set_recommendation_profile(&[], "", false)
        .await
        .unwrap();
    assert!(cleared.keywords.is_empty());
    assert!(cleared.description.is_empty());
    assert!(!cleared.has_intent);
    assert_eq!(cleared.mode, "off");
}

#[tokio::test]
async fn updates_ai_fields_errors_and_recovers_from_invalid_json() {
    let (_temp, storage, pool) = seeded_storage().await;
    let saved = storage
        .set_recommendation_profile(&["localterm".to_owned()], "关注组装", true)
        .await
        .unwrap();
    assert!(saved.ai_enabled);
    assert_eq!(saved.mode, "keyword");
    assert!(saved.ai_keywords.is_empty());

    let enriched = storage
        .set_recommendation_profile_ai(
            &[
                " long-read ".to_owned(),
                "Long-Read".to_owned(),
                " assembly ".to_owned(),
            ],
            "  关注组装  ",
            "  model-x  ",
        )
        .await
        .unwrap();
    assert_eq!(enriched.keywords, vec!["localterm"]);
    assert_eq!(enriched.ai_keywords, vec!["long-read", "assembly"]);
    assert_eq!(enriched.ai_summary, "关注组装");
    assert_eq!(enriched.ai_model.as_deref(), Some("model-x"));
    assert!(enriched.ai_updated_at.is_some());
    assert_eq!(enriched.ai_error, None);
    assert_eq!(enriched.mode, "ai");
    assert!(enriched.has_intent);

    let long_summary = "摘".repeat(320);
    let long_model = "m".repeat(220);
    let truncated = storage
        .set_recommendation_profile_ai(&["term".to_owned()], &long_summary, &long_model)
        .await
        .unwrap();
    assert_eq!(truncated.ai_summary.chars().count(), 300);
    assert_eq!(truncated.ai_model.unwrap().chars().count(), 200);
    let no_model = storage
        .set_recommendation_profile_ai(&["term".to_owned()], "summary", "   ")
        .await
        .unwrap();
    assert_eq!(no_model.ai_model, None);

    let long_error = "错".repeat(320);
    let failed = storage
        .set_recommendation_profile_ai_error(&long_error)
        .await
        .unwrap();
    assert!(failed.ai_enabled);
    assert_eq!(failed.keywords, vec!["localterm"]);
    assert!(failed.ai_keywords.is_empty());
    assert!(failed.ai_summary.is_empty());
    assert_eq!(failed.ai_model, None);
    assert_eq!(failed.ai_updated_at, None);
    assert_eq!(failed.ai_error.unwrap().chars().count(), 300);
    assert_eq!(failed.mode, "keyword");
    let blank_error = storage
        .set_recommendation_profile_ai_error("   ")
        .await
        .unwrap();
    assert_eq!(blank_error.ai_error.as_deref(), Some("AI 解析失败"));

    sqlx::query(
        "UPDATE recommendation_profile SET ai_keywords_json = 'not-json', \
         ai_model = 'legacy-model' WHERE id = 'default'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let malformed = storage.recommendation_profile().await.unwrap();
    assert!(malformed.ai_keywords.is_empty());
    assert_eq!(malformed.mode, "keyword");
    assert_eq!(malformed.ai_model.as_deref(), Some("legacy-model"));

    let reset = storage
        .set_recommendation_profile(&["localterm".to_owned()], "关注组装", false)
        .await
        .unwrap();
    assert!(!reset.ai_enabled);
    assert!(reset.ai_keywords.is_empty());
    assert_eq!(reset.ai_model, None);
    assert_eq!(reset.ai_updated_at, None);
    assert_eq!(reset.ai_error, None);
    assert_eq!(reset.mode, "keyword");
}
