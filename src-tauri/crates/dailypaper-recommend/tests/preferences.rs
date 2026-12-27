mod support;

use dailypaper_recommend::{IntentProfile, get_preferences};
use dailypaper_storage::{AiProviderPatch, RecommendationProfile};
use serde_json::json;

#[tokio::test]
async fn preferences_report_profile_stats_archives_and_ai_configuration() {
    let seeded = support::seeded_storage().await;
    let initial = get_preferences(&seeded.storage).await.unwrap();
    assert!(initial.ok);
    assert_eq!(initial.hidden_count, 1);
    assert!(initial.archives.is_empty());
    assert!(!initial.ai_configured);
    assert!(initial.ai_features.translation);
    assert!(initial.ai_features.insights);
    assert!(initial.ai_features.recommendation);

    let profile = &initial.recommendation_profile;
    assert_eq!(profile.keywords, vec!["long-read", "cancer"]);
    assert_eq!(
        profile.description,
        "cancer genomics and long-read sequencing"
    );
    assert!(profile.ai_enabled);
    assert_eq!(profile.ai_keywords, vec!["CRISPR", "nanopore"]);
    assert_eq!(profile.ai_summary, "AI 扩展关键词");
    assert_eq!(profile.ai_model.as_deref(), Some("model-x"));
    assert!(profile.has_intent);
    assert_eq!(profile.mode, "ai");

    let recommendation = &initial.recommendation;
    assert!(recommendation.has_signal);
    assert_eq!(recommendation.stats.total, 5);
    assert_eq!(recommendation.stats.rated, 4);
    assert_eq!(recommendation.stats.positive, 2);
    assert_eq!(recommendation.stats.negative, 1);
    assert_eq!(recommendation.stats.neutral, 1);
    assert!(
        recommendation
            .positive_tags
            .contains(&"long-read".to_owned())
    );
    assert!(recommendation.positive_tags.contains(&"cancer".to_owned()));
    assert!(recommendation.negative_tags.contains(&"ecology".to_owned()));
    assert!(
        recommendation
            .negative_tags
            .contains(&"statistics".to_owned())
    );

    let archive = seeded
        .storage
        .archive_feedback(Some("阶段一"), false)
        .await
        .unwrap()
        .archive;
    let archived = get_preferences(&seeded.storage).await.unwrap();
    assert_eq!(archived.archives.len(), 1);
    assert_eq!(archived.archives[0].id, archive.id);
    assert_eq!(archived.archives[0].label, "阶段一");
    assert_eq!(archived.archives[0].count, 4);
    assert_eq!(archived.hidden_count, 1);

    seeded
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Test".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1/".to_owned()),
            model: Some("model-x".to_owned()),
            api_key: Some("sk-test-key".to_owned()),
            is_default: Some(true),
            models: None,
            clear_api_key: None,
        })
        .await
        .unwrap();
    let configured = get_preferences(&seeded.storage).await.unwrap();
    assert!(configured.ai_configured);

    let mut updates = serde_json::Map::new();
    updates.insert("recommendation".to_owned(), json!(false));
    seeded.storage.update_ai_features(&updates).await.unwrap();
    let gated = get_preferences(&seeded.storage).await.unwrap();
    assert!(!gated.ai_features.recommendation);
    assert!(gated.recommendation_profile.ai_enabled);
    assert_eq!(
        gated.recommendation_profile.ai_keywords,
        vec!["CRISPR", "nanopore"]
    );
    assert!(gated.ai_configured);
}

#[test]
fn intent_profile_gates_ai_keywords_but_keeps_local_keywords_and_description() {
    let profile = RecommendationProfile {
        keywords: vec!["long-read".to_owned()],
        description: "cancer genomics".to_owned(),
        ai_enabled: true,
        ai_keywords: vec!["CRISPR".to_owned()],
        ai_summary: "summary".to_owned(),
        ai_model: Some("model-x".to_owned()),
        ai_updated_at: Some("2026-12-20T00:00:00Z".to_owned()),
        ai_error: None,
        has_intent: true,
        mode: "ai".to_owned(),
        updated_at: Some("2026-12-20T00:00:00Z".to_owned()),
    };
    let gated = IntentProfile::from_storage(&profile, false);
    assert_eq!(gated.keywords, vec!["long-read"]);
    assert_eq!(gated.description, "cancer genomics");
    assert!(!gated.ai_enabled);
    assert!(gated.ai_keywords.is_empty());
    assert!(gated.has_intent());

    let enabled = IntentProfile::from_storage(&profile, true);
    assert!(enabled.ai_enabled);
    assert_eq!(enabled.ai_keywords, vec!["CRISPR"]);
    assert!(enabled.has_intent());
}
