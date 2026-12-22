mod support;

use serde_json::json;

use dailypaper_ai::{AiErrorCategory, AiProviderType};
use dailypaper_ai::{AiProviderConfig, complete};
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

#[test]
fn redacts_api_keys_in_debug_and_validates_config() {
    let value = provider_config("https://api.example.org/v1", "secret-key-1234");
    let debug = format!("{value:?}");
    assert!(!debug.contains("secret-key"));
    assert!(debug.contains("REDACTED"));

    let empty_key = provider_config("https://api.example.org/v1", " ");
    assert_eq!(
        empty_key.validate().unwrap_err().category,
        AiErrorCategory::Key
    );
    let missing_model = AiProviderConfig::new(
        AiProviderType::Anthropic,
        "https://api.anthropic.com",
        " ",
        "key",
    );
    assert_eq!(
        missing_model.validate().unwrap_err().category,
        AiErrorCategory::Config
    );
    let bad_url = provider_config("ftp://example.org", "key");
    assert_eq!(
        bad_url.validate().unwrap_err().category,
        AiErrorCategory::Config
    );
}

#[tokio::test]
async fn completes_through_rig_responses_api_and_reports_safe_errors() {
    let server = MockServer::start(vec![
        MockResponse::json(200, responses_body("  你好，世界  ")),
        MockResponse::json(
            401,
            json!({"error": {"message": "Incorrect API key provided: sk-secret"}}).to_string(),
        ),
    ])
    .await;
    let config = provider_config(&format!("{}/v1", server.base_url), "test-key");
    let output = complete(&config, "system", "hello", 0.1, "翻译")
        .await
        .unwrap();
    assert_eq!(output, "你好，世界");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert!(requests[0].target.contains("responses"));
    assert!(requests[0].body.contains("test-model"));

    let server = MockServer::start(vec![MockResponse::json(
        401,
        json!({"error": {"message": "Incorrect API key provided: sk-secret"}}).to_string(),
    )])
    .await;
    let config = provider_config(&format!("{}/v1", server.base_url), "sk-secret");
    let error = complete(&config, "system", "hello", 0.1, "翻译")
        .await
        .unwrap_err();
    assert_eq!(error.category, AiErrorCategory::Key);
    assert!(!error.message.contains("sk-secret"));

    let unreachable = provider_config("http://127.0.0.1:1/v1", "key");
    let error = complete(&unreachable, "system", "hello", 0.1, "翻译")
        .await
        .unwrap_err();
    assert_eq!(error.category, AiErrorCategory::Connection);
}
