//! Recommendation intent profile normalization and AI feature gating.

use dailypaper_storage::RecommendationProfile;
pub use dailypaper_storage::{
    MAX_DESCRIPTION_LENGTH, MAX_KEYWORD_LENGTH, MAX_PROFILE_KEYWORDS, clean_profile_keywords,
    normalize_profile_text as normalize,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntentProfile {
    pub keywords: Vec<String>,
    pub description: String,
    pub ai_enabled: bool,
    pub ai_keywords: Vec<String>,
}

impl IntentProfile {
    pub fn from_storage(profile: &RecommendationProfile, ai_feature_enabled: bool) -> Self {
        let keywords = clean_profile_keywords(&profile.keywords);
        let description = profile.description.trim().to_owned();
        let ai_enabled = ai_feature_enabled && profile.ai_enabled;
        let ai_keywords = if ai_enabled {
            clean_profile_keywords(&profile.ai_keywords)
        } else {
            Vec::new()
        };
        Self {
            keywords,
            description,
            ai_enabled,
            ai_keywords,
        }
    }

    pub fn has_intent(&self) -> bool {
        !self.keywords.is_empty() || !self.description.is_empty() || !self.ai_keywords.is_empty()
    }
}
