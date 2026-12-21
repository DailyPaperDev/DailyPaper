use dailypaper_ai::{AiErrorCategory, classify_provider_error};

#[test]
fn classifies_provider_errors_in_priority_order_without_leaking_details() {
    let error = classify_provider_error(
        "AuthenticationError",
        "401 invalid api key sk-secret https://user:pass@host",
        "翻译",
    );
    assert_eq!(error.category, AiErrorCategory::Key);
    assert!(!error.message.contains("secret"));
    assert!(!error.message.contains("host"));

    assert_eq!(
        classify_provider_error("BadRequest", "maximum context length exceeded", "解读").category,
        AiErrorCategory::Length
    );
    assert_eq!(
        classify_provider_error("RateLimitError", "429 quota exceeded", "AI 推荐").category,
        AiErrorCategory::Rate
    );
    assert_eq!(
        classify_provider_error("APIConnectionError", "connection timeout", "AI 解读").category,
        AiErrorCategory::Connection
    );
    let unknown = classify_provider_error("InternalError", "500 boom", "AI 解读");
    assert_eq!(unknown.category, AiErrorCategory::Unknown);
    assert_eq!(unknown.message, "AI 解读服务暂时不可用，请稍后重试");

    // Authentication tokens win even when the message also mentions model/rate.
    assert_eq!(
        classify_provider_error("ProviderError", "403 permission denied for model", "翻译")
            .category,
        AiErrorCategory::Key
    );
}
