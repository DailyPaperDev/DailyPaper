//! AI provider layer: configuration validation, safe error classification,
//! shared `rig` model construction, one-shot completions and the translation /
//! full-text insight / recommendation-profile AI tasks.

mod client;
mod discovery;
mod errors;
mod prompts;
mod provider;
mod recommendation;
mod tasks;

#[doc(hidden)]
pub use client::complete_with_http_client;
pub use client::{AiProviderConfig, complete, completion_model, map_provider_error};
pub use discovery::{
    AiModelDiscoveryInput, AiModelDiscoveryResult, DiscoveredAiModel, discover_models,
};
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
    translate_title,
};
