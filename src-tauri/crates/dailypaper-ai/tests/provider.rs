use dailypaper_ai::AiErrorCategory;
use dailypaper_ai::{
    AiProviderType, MAX_FIELD, MAX_URL, mask_key, validate_base_url, validate_field,
};

#[test]
fn parses_provider_types_and_default_urls() {
    for kind in [
        "openai-compatible",
        "openai-completions",
        "anthropic",
        "gemini",
    ] {
        let parsed = AiProviderType::parse(kind).unwrap();
        assert_eq!(parsed.as_str(), kind);
        assert!(AiProviderType::default_base_url(parsed).starts_with("https://"));
    }
    assert_eq!(
        AiProviderType::default_base_url(AiProviderType::OpenAiCompletions),
        "https://api.openai.com/v1"
    );
    let serialized = serde_json::to_string(&AiProviderType::OpenAiCompletions).unwrap();
    assert_eq!(serialized, "\"openai-completions\"");
    assert_eq!(
        serde_json::from_str::<AiProviderType>(&serialized).unwrap(),
        AiProviderType::OpenAiCompletions
    );
    assert_eq!(
        AiProviderType::parse("unknown").unwrap_err().category,
        AiErrorCategory::Config
    );
}

#[test]
fn masks_api_keys_without_exposing_them() {
    assert_eq!(mask_key(""), "");
    assert_eq!(mask_key("abcd"), "已配置");
    assert_eq!(mask_key("secret-key-1234"), "…1234");
    assert!(!mask_key("secret-key-1234").contains("secret"));
}

#[test]
fn validates_base_urls_and_text_fields() {
    assert_eq!(
        validate_base_url(" https://api.example.org/v1/ ").unwrap(),
        "https://api.example.org/v1"
    );
    for invalid in ["", "ftp://example.org", "https://", "not a url"] {
        assert_eq!(
            validate_base_url(invalid).unwrap_err().category,
            AiErrorCategory::Config,
            "{invalid}"
        );
    }
    assert_eq!(
        validate_base_url(&format!("https://example.org/{}", "a".repeat(MAX_URL)))
            .unwrap_err()
            .message,
        "Base URL 过长"
    );
    assert_eq!(validate_field(" model ", "模型", true).unwrap(), "model");
    assert_eq!(
        validate_field(" ", "模型", true).unwrap_err().category,
        AiErrorCategory::Input
    );
    assert_eq!(validate_field("", "名称", false).unwrap(), "");
    assert_eq!(
        validate_field(&"x".repeat(MAX_FIELD + 1), "模型", true)
            .unwrap_err()
            .message,
        "模型 过长"
    );
}
