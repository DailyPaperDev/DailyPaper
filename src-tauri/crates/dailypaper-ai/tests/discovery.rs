mod support;

use dailypaper_ai::{
    AiErrorCategory, AiModelDiscoveryInput, AiModelDiscoveryResult, AiProviderType,
    DiscoveredAiModel, discover_models,
};
use serde_json::json;
use support::{MockResponse, MockServer};

fn discovery_input(provider_type: AiProviderType, base_url: String) -> AiModelDiscoveryInput {
    AiModelDiscoveryInput {
        provider_type,
        base_url,
        api_key: "secret-key-1234".to_owned(),
    }
}

#[tokio::test]
async fn discovers_openai_models_for_both_openai_provider_types() {
    let body = json!({
        "object": "list",
        "data": [
            {
                "id": "gpt-4o",
                "name": "GPT-4o",
                "context_window": 128000,
                "max_completion_tokens": 16384,
                "type": "chat"
            },
            {"id": "gpt-4o-mini", "name": "GPT-4o mini"},
            {"id": "gpt-4o", "name": "duplicate"},
            {"id": "   "}
        ]
    })
    .to_string();

    for provider_type in [
        AiProviderType::OpenAiCompatible,
        AiProviderType::OpenAiCompletions,
    ] {
        let server = MockServer::start(vec![MockResponse::json(200, body.clone())]).await;
        let result = discover_models(discovery_input(
            provider_type,
            format!("{}/v1", server.base_url),
        ))
        .await
        .unwrap();

        assert_eq!(result.total, 2);
        assert!(!result.truncated);
        assert_eq!(
            result.models,
            vec![
                DiscoveredAiModel {
                    id: "gpt-4o".to_owned(),
                    name: Some("GPT-4o".to_owned()),
                    context_window: Some(128000),
                    max_output_tokens: Some(16384),
                    kind: Some("chat".to_owned()),
                },
                DiscoveredAiModel {
                    id: "gpt-4o-mini".to_owned(),
                    name: Some("GPT-4o mini".to_owned()),
                    context_window: None,
                    max_output_tokens: None,
                    kind: None,
                },
            ]
        );

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].target, "/v1/models");
        assert_eq!(
            requests[0].header("authorization"),
            Some("Bearer secret-key-1234")
        );
    }
}

#[tokio::test]
async fn reports_total_and_truncates_discovered_models_at_five_hundred() {
    let data = (0..505)
        .map(|index| json!({"id": format!("model-{index}")}))
        .collect::<Vec<_>>();
    let server = MockServer::start(vec![MockResponse::json(
        200,
        json!({"data": data}).to_string(),
    )])
    .await;

    let result = discover_models(discovery_input(
        AiProviderType::OpenAiCompatible,
        format!("{}/v1", server.base_url),
    ))
    .await
    .unwrap();

    assert_eq!(result.total, 505);
    assert!(result.truncated);
    assert_eq!(result.models.len(), 500);
    assert_eq!(result.models[0].id, "model-0");
    assert_eq!(result.models[499].id, "model-499");
}

#[tokio::test]
async fn discovers_paginated_anthropic_models() {
    let first_page = json!({
        "data": [{"id": "claude-a", "display_name": "Claude A"}],
        "has_more": true,
        "last_id": "claude-a"
    })
    .to_string();
    let second_page = json!({
        "data": [{"id": "claude-b", "display_name": "Claude B"}],
        "has_more": false
    })
    .to_string();
    let server = MockServer::start(vec![
        MockResponse::json(200, first_page),
        MockResponse::json(200, second_page),
    ])
    .await;

    let result = discover_models(discovery_input(
        AiProviderType::Anthropic,
        server.base_url.clone(),
    ))
    .await
    .unwrap();

    assert_eq!(result.total, 2);
    assert!(!result.truncated);
    assert_eq!(
        result.models,
        vec![
            DiscoveredAiModel {
                id: "claude-a".to_owned(),
                name: Some("Claude A".to_owned()),
                context_window: None,
                max_output_tokens: None,
                kind: None,
            },
            DiscoveredAiModel {
                id: "claude-b".to_owned(),
                name: Some("Claude B".to_owned()),
                context_window: None,
                max_output_tokens: None,
                kind: None,
            },
        ]
    );

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].target, "/v1/models");
    assert_eq!(requests[1].target, "/v1/models?after_id=claude-a");
    assert_eq!(requests[0].header("x-api-key"), Some("secret-key-1234"));
}

#[tokio::test]
async fn discovers_gemini_models_from_the_generate_content_listing() {
    let server = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "models": [{
                "name": "models/gemini-2.5-flash",
                "displayName": "Gemini 2.5 Flash",
                "inputTokenLimit": 1048576,
                "outputTokenLimit": 65536
            }]
        })
        .to_string(),
    )])
    .await;

    let result = discover_models(discovery_input(
        AiProviderType::Gemini,
        server.base_url.clone(),
    ))
    .await
    .unwrap();

    assert_eq!(
        result.models,
        vec![DiscoveredAiModel {
            id: "gemini-2.5-flash".to_owned(),
            name: Some("Gemini 2.5 Flash".to_owned()),
            context_window: Some(1048576),
            max_output_tokens: Some(65536),
            kind: None,
        }]
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target, "/v1beta/models?pageSize=1000");
    assert_eq!(
        requests[0].header("x-goog-api-key"),
        Some("secret-key-1234")
    );
}

#[tokio::test]
async fn accepts_empty_model_lists_and_redacts_discovery_input() {
    let server = MockServer::start(vec![MockResponse::json(200, r#"{"data":[]}"#)]).await;
    let input = discovery_input(
        AiProviderType::OpenAiCompatible,
        format!("{}/v1", server.base_url),
    );
    let debug = format!("{input:?}");
    assert!(!debug.contains("secret-key-1234"));
    assert!(debug.contains("REDACTED"));

    let result = discover_models(input).await.unwrap();
    assert!(result.models.is_empty());
    assert_eq!(result.total, 0);
    assert!(!result.truncated);

    let missing_key = AiModelDiscoveryInput {
        provider_type: AiProviderType::OpenAiCompatible,
        base_url: "https://api.example.org/v1".to_owned(),
        api_key: "  ".to_owned(),
    };
    assert_eq!(
        discover_models(missing_key).await.unwrap_err().category,
        AiErrorCategory::Key
    );
    let bad_url = discovery_input(
        AiProviderType::OpenAiCompatible,
        "ftp://example.org".to_owned(),
    );
    assert_eq!(
        discover_models(bad_url).await.unwrap_err().category,
        AiErrorCategory::Config
    );
}

#[tokio::test]
async fn maps_auth_and_network_errors_without_leaking_keys_or_bodies() {
    let server = MockServer::start(vec![MockResponse::json(
        401,
        json!({"error": {"message": "invalid API key sk-secret-1234"}}).to_string(),
    )])
    .await;
    let error = discover_models(discovery_input(
        AiProviderType::OpenAiCompatible,
        format!("{}/v1", server.base_url),
    ))
    .await
    .unwrap_err();
    assert_eq!(error.category, AiErrorCategory::Key);
    assert!(!error.message.contains("sk-secret-1234"));
    assert!(!error.message.contains("invalid API key"));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let error = discover_models(discovery_input(
        AiProviderType::OpenAiCompletions,
        format!("http://127.0.0.1:{port}/v1"),
    ))
    .await
    .unwrap_err();
    assert_eq!(error.category, AiErrorCategory::Connection);
    assert!(!error.message.contains("secret-key-1234"));
}

#[test]
fn serializes_discovery_results_with_camel_case_and_omitted_empty_fields() {
    let value = serde_json::to_value(AiModelDiscoveryResult {
        models: vec![DiscoveredAiModel {
            id: "model-a".to_owned(),
            name: Some("Model A".to_owned()),
            context_window: Some(32000),
            max_output_tokens: None,
            kind: None,
        }],
        truncated: false,
        total: 1,
    })
    .unwrap();

    assert_eq!(value["models"][0]["id"], "model-a");
    assert_eq!(value["models"][0]["name"], "Model A");
    assert_eq!(value["models"][0]["contextWindow"], 32000);
    assert!(value["models"][0].get("maxOutputTokens").is_none());
    assert!(value["models"][0].get("kind").is_none());
    assert_eq!(value["truncated"], false);
    assert_eq!(value["total"], 1);
}
