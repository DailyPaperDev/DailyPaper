mod support;

use serde_json::json;

use std::net::SocketAddr;

use dailypaper_ai::{AiErrorCategory, AiProviderType};
use dailypaper_ai::{AiProviderConfig, complete, complete_with_http_client};
use dailypaper_net::{ProxySettings, SharedClient};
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

fn chat_completions_body(text: &str) -> String {
    json!({
        "id": "chatcmpl_1",
        "object": "chat.completion",
        "created": 0,
        "model": "test-model",
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": text},
            "finish_reason": "stop"
        }],
        "usage": {
            "prompt_tokens": 1,
            "completion_tokens": 1,
            "total_tokens": 2
        }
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

    let invalid_limits =
        provider_config("https://api.example.org/v1", "key").with_limits(Some(8192), Some(8192));
    assert_eq!(
        invalid_limits.validate().unwrap_err().category,
        AiErrorCategory::Config
    );
    let zero_window =
        provider_config("https://api.example.org/v1", "key").with_limits(Some(0), Some(1024));
    assert_eq!(
        zero_window.validate().unwrap_err().category,
        AiErrorCategory::Config
    );
    let valid_limits = provider_config("https://api.example.org/v1", "key")
        .with_limits(Some(128_000), Some(8_192));
    assert_eq!(valid_limits.context_window, Some(128_000));
    assert_eq!(valid_limits.max_output_tokens, Some(8_192));
    valid_limits.validate().expect("valid limits");
}

#[test]
fn limits_prompt_cache_retention_to_native_provider_targets() {
    assert!(provider_config("https://api.openai.com/v1", "key").supports_prompt_cache_retention());
    assert!(
        !provider_config("https://opencode.ai/zen/go/v1", "key").supports_prompt_cache_retention()
    );
    assert!(
        !provider_config("https://api.example.org/v1", "key").supports_prompt_cache_retention()
    );
    assert!(
        AiProviderConfig::new(
            AiProviderType::Anthropic,
            "https://api.anthropic.com",
            "claude",
            "key",
        )
        .supports_prompt_cache_retention()
    );
    assert!(
        AiProviderConfig::new(
            AiProviderType::Gemini,
            "https://generativelanguage.googleapis.com",
            "gemini",
            "key",
        )
        .supports_prompt_cache_retention()
    );
}

#[tokio::test]
async fn forwards_max_output_tokens_to_responses_and_chat_completions() {
    let responses = MockServer::start(vec![MockResponse::json(200, responses_body("ok"))]).await;
    let config = provider_config(&format!("{}/v1", responses.base_url), "test-key")
        .with_limits(Some(128_000), Some(1_234));
    complete(&config, "system", "hello", 0.1, "翻译")
        .await
        .unwrap();
    let requests = responses.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.contains("\"max_output_tokens\":1234"));

    let chat = MockServer::start(vec![MockResponse::json(200, chat_completions_body("ok"))]).await;
    let config = AiProviderConfig::new(
        AiProviderType::OpenAiCompletions,
        format!("{}/v1", chat.base_url),
        "test-model",
        "test-key",
    )
    .with_limits(Some(32_000), Some(2_048));
    complete(&config, "system", "hello", 0.1, "翻译")
        .await
        .unwrap();
    let requests = chat.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.contains("\"max_tokens\":2048"));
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
    assert_eq!(requests[0].header("x-opencode-session"), None);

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

#[tokio::test]
async fn completes_through_rig_chat_completions_for_openai_completions() {
    let server = MockServer::start(vec![MockResponse::json(
        200,
        chat_completions_body("  你好，Completions  "),
    )])
    .await;
    let config = AiProviderConfig::new(
        AiProviderType::OpenAiCompletions,
        format!("{}/v1", server.base_url),
        "test-model",
        "test-key",
    );
    let output = complete(&config, "system", "hello", 0.1, "翻译")
        .await
        .unwrap();
    assert_eq!(output, "你好，Completions");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].target, "/v1/chat/completions");
    assert!(requests[0].body.contains("test-model"));
    assert_eq!(requests[0].header("authorization"), Some("Bearer test-key"));
}

#[tokio::test]
async fn sends_opencode_session_header_for_opencode_host() {
    let server =
        MockServer::start(vec![MockResponse::json(200, responses_body("opencode ok"))]).await;
    let address = server
        .base_url
        .strip_prefix("http://")
        .unwrap()
        .parse::<SocketAddr>()
        .unwrap();
    let shared = SharedClient::with_source(ProxySettings::default, move |builder| {
        builder.resolve("opencode.ai", address)
    });
    let config = provider_config(
        &format!("http://opencode.ai:{}/zen/go/v1", address.port()),
        "test-key",
    );
    let output = complete_with_http_client(&config, "system", "hello", 0.1, "连接测试", shared)
        .await
        .unwrap();
    assert_eq!(output, "opencode ok");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert!(requests[0].target.ends_with("/zen/go/v1/responses"));
    assert_eq!(requests[0].header("x-opencode-session"), Some("dailypaper"));
}
