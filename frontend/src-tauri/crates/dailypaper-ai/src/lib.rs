//! AI capability crate: provider configuration validation, safe error
//! classification and AI preference suggestion parsing. Provider network
//! calls are built on `rig` in later modules.

mod errors;
mod provider;
mod recommendation;

pub use errors::{
    AiError, AiErrorCategory, classify_provider_error, empty_output_error, missing_input_error,
    missing_key_error, missing_provider_error,
};
pub use provider::{
    AiProviderType, MAX_FIELD, MAX_URL, mask_key, validate_base_url, validate_field,
};
pub use recommendation::{
    MAX_SUGGESTION_KEYWORDS, RecommendationSuggestion, parse_recommendation_suggestion,
};
