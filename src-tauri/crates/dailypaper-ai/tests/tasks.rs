use serde_json::json;

mod support;

use dailypaper_ai::{
    AiErrorCategory, AiProviderConfig, AiProviderType, InsightField,
    analyze_recommendation_profile, generate_insight, translate_abstract, translate_title,
};
use support::{MockResponse, MockServer};

fn provider_config(base_url: &str, api_key: &str) -> AiProviderConfig {
    AiProviderConfig::new(
        AiProviderType::OpenAiCompatible,
        base_url,
        "test-model",
        api_key,
    )
}

fn responses_body(text: &str) -> String {
    json!({
        "id": "resp_1",
        "object": "response",
        "created_at": 0,
        "status": "completed",
        "model": "test-model",
        "output": [{
            "type": "message",
            "id": "msg_1",
            "role": "assistant",
            "status": "completed",
            "content": [{"type": "output_text", "text": text, "annotations": []}]
        }],
        "usage": {
            "input_tokens": 1,
            "input_tokens_details": {"cached_tokens": 0},
            "output_tokens": 1,
            "output_tokens_details": {"reasoning_tokens": 0},
            "total_tokens": 2
        },
        "tools": []
    })
    .to_string()
}

#[tokio::test]
async fn validates_inputs_before_calling_the_provider() {
    let empty_key = provider_config("https://api.example.org/v1", "");
    assert_eq!(
        translate_abstract("   ", &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Input
    );
    assert_eq!(
        translate_abstract("abstract text", &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Key
    );
    assert_eq!(
        translate_title("   ", &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Input
    );
    assert_eq!(
        generate_insight("Title", " ", InsightField::Method, &empty_key)
            .await
            .unwrap_err()
            .message,
        "未提供论文全文，无法生成方法与贡献解读"
    );
    assert_eq!(
        generate_insight("Title", "full text", InsightField::Contribution, &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Key
    );
    assert_eq!(
        analyze_recommendation_profile(&[" ".to_owned()], " ", &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Input
    );
    assert_eq!(
        analyze_recommendation_profile(&["genome".to_owned()], "", &empty_key)
            .await
            .unwrap_err()
            .category,
        AiErrorCategory::Key
    );
}

#[tokio::test]
async fn translates_insights_and_parses_recommendation_suggestions() {
    let server = MockServer::start(vec![
        MockResponse::json(200, responses_body("中文译文")),
        MockResponse::json(200, responses_body("- 使用 nanopore 测序")),
        MockResponse::json(
            200,
            responses_body(
                "```json\n{\"keywords\":[\"genomic model\",\"long-read\"],\"summary\":\"基因组模型\"}\n```",
            ),
        ),
    ])
    .await;
    let config = provider_config(&format!("{}/v1", server.base_url), "test-key");

    assert_eq!(
        translate_abstract("English abstract", &config)
            .await
            .unwrap(),
        "中文译文"
    );
    assert_eq!(
        generate_insight("Paper", "Full text content", InsightField::Method, &config)
            .await
            .unwrap(),
        "- 使用 nanopore 测序"
    );
    let suggestion = analyze_recommendation_profile(
        &["genome".to_owned(), "long read".to_owned()],
        "genomic foundation model",
        &config,
    )
    .await
    .unwrap();
    assert_eq!(
        suggestion.keywords,
        vec!["genomic model".to_owned(), "long-read".to_owned()]
    );
    assert_eq!(suggestion.summary, "基因组模型");

    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].body.contains("English abstract"));
    assert!(requests[1].body.contains("Full text content"));
    assert!(requests[1].body.contains("方法"));
    assert!(requests[2].body.contains("genome"));
    assert!(requests[2].body.contains("genomic foundation model"));
}

#[tokio::test]
async fn translates_a_title_with_title_specific_instructions() {
    let server = MockServer::start(vec![MockResponse::json(
        200,
        responses_body("一个中文标题"),
    )])
    .await;
    let config = provider_config(&format!("{}/v1", server.base_url), "test-key");

    assert_eq!(
        translate_title("An English title", &config).await.unwrap(),
        "一个中文标题"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.contains("An English title"));
    assert!(requests[0].body.contains("论文标题"));
}
