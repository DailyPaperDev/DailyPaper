use std::{sync::Mutex, time::Duration};

use dailypaper_ai::{
    AgentAiEvent, AgentPromptImage, AgentReasoningLevel, AiErrorCategory, AiProviderConfig,
    AiProviderType, build_prompt_message, run_agent_stream,
};
use rig::{
    completion::Message,
    message::{ImageDetail, ImageMediaType, UserContent},
};

#[test]
fn build_prompt_message_attaches_images_and_skips_empty_payloads() {
    let message = build_prompt_message(
        "Question",
        &[
            AgentPromptImage {
                data_base64: "AAAA".to_owned(),
                media_type: "image/jpg".to_owned(),
                label: Some("page 1".to_owned()),
            },
            AgentPromptImage {
                data_base64: "   ".to_owned(),
                media_type: "image/png".to_owned(),
                label: None,
            },
            AgentPromptImage {
                data_base64: "BBBB".to_owned(),
                media_type: "image/webp".to_owned(),
                label: None,
            },
        ],
    );
    let Message::User { content } = message else {
        panic!("expected a user message");
    };
    assert_eq!(content.len(), 3);
    assert_eq!(content[0].as_text(), Some("Question"));
    let UserContent::Image(first) = &content[1] else {
        panic!("expected first image");
    };
    assert_eq!(first.media_type, Some(ImageMediaType::JPEG));
    assert_eq!(first.detail, Some(ImageDetail::Auto));
    let UserContent::Image(second) = &content[2] else {
        panic!("expected second image");
    };
    assert_eq!(second.media_type, Some(ImageMediaType::WEBP));
}

#[tokio::test]
async fn run_agent_stream_returns_cancelled_when_already_cancelled() {
    let config = AiProviderConfig::new(
        AiProviderType::OpenAiCompatible,
        "https://api.example.org/v1",
        "test-model",
        "test-key",
    );
    let (_sender, cancel) = tokio::sync::watch::channel(true);
    let events = Mutex::new(Vec::new());
    let on_event = |event: AgentAiEvent| events.lock().unwrap().push(event);
    let error = run_agent_stream(
        &config,
        "preamble",
        Vec::new(),
        Message::user("hello"),
        Vec::new(),
        AgentReasoningLevel::Low,
        2,
        Some(Duration::from_secs(5)),
        cancel,
        &on_event,
    )
    .await
    .expect_err("already cancelled");
    assert_eq!(error.category, AiErrorCategory::Cancelled);
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn run_agent_stream_validates_config_before_starting() {
    let config = AiProviderConfig::new(
        AiProviderType::OpenAiCompatible,
        "https://api.example.org/v1",
        "test-model",
        "",
    );
    let (_sender, cancel) = tokio::sync::watch::channel(false);
    let on_event = |_event: AgentAiEvent| {};
    let error = run_agent_stream(
        &config,
        "preamble",
        Vec::new(),
        Message::user("hello"),
        Vec::new(),
        AgentReasoningLevel::Low,
        2,
        Some(Duration::from_secs(5)),
        cancel,
        &on_event,
    )
    .await
    .expect_err("missing key");
    assert_eq!(error.category, AiErrorCategory::Key);
}
