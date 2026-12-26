//! AI capability crate: provider configuration validation, safe error
//! classification, `rig`-backed completions and the translation / full-text
//! insight / recommendation-profile AI tasks.

mod agent;
mod client;
mod errors;
mod prompts;
mod provider;
mod recommendation;
mod tasks;

pub use agent::{
    AgentAiEvent, AgentPromptImage, AgentReasoningLevel, AgentRunResult, build_prompt_message,
    run_agent_stream,
};
#[doc(hidden)]
pub use client::complete_with_http_client;
pub use client::{AiProviderConfig, complete};
pub use errors::{
    AiError, AiErrorCategory, classify_provider_error, missing_input_error, missing_key_error,
    missing_provider_error,
};
pub use provider::{
    AiProviderType, MAX_FIELD, MAX_URL, mask_key, validate_base_url, validate_field,
};
pub use recommendation::{
    MAX_SUGGESTION_KEYWORDS, RecommendationSuggestion, parse_recommendation_suggestion,
};
pub use tasks::{
    InsightField, analyze_recommendation_profile, generate_insight, translate_abstract,
};
