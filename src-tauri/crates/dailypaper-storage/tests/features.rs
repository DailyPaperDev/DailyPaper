use dailypaper_storage::{AiFeatures, parse_ai_features};

#[test]
fn ai_features_default_and_merge_only_boolean_values() {
    assert_eq!(
        parse_ai_features(Some(r#"{"translation":false,"insights":"no"}"#)),
        AiFeatures {
            translation: false,
            insights: true,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true
        }
    );
    assert_eq!(parse_ai_features(Some("invalid")), AiFeatures::default());
}
