//! Recommendation intent profile normalization and AI feature gating.

use std::collections::BTreeSet;

use dailypaper_storage::RecommendationProfile;
use unicode_normalization::UnicodeNormalization;

pub const MAX_PROFILE_KEYWORDS: usize = 20;
pub const MAX_KEYWORD_LENGTH: usize = 40;
pub const MAX_DESCRIPTION_LENGTH: usize = 1000;

pub fn normalize(value: &str) -> String {
    value.nfkc().collect::<String>().to_lowercase()
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

pub fn clean_profile_keywords(values: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in values {
        let text = collapse_whitespace(raw);
        if text.is_empty() {
            continue;
        }
        let key = normalize(&text);
        if !seen.insert(key) {
            continue;
        }
        result.push(truncate_chars(&text, MAX_KEYWORD_LENGTH));
        if result.len() >= MAX_PROFILE_KEYWORDS {
            break;
        }
    }
    result
}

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
