//! Preference-page read model.

use dailypaper_storage::{AiFeatures, RatingArchive, RecommendationProfile, Storage};

use crate::engine::{RecommendationModel, RecommendationStats};
use crate::profile::IntentProfile;

use super::RecommendError;

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesRecommendation {
    pub has_signal: bool,
    pub stats: RecommendationStats,
    pub positive_tags: Vec<String>,
    pub negative_tags: Vec<String>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesResponse {
    pub ok: bool,
    pub recommendation: PreferencesRecommendation,
    pub hidden_count: usize,
    pub recommendation_profile: RecommendationProfile,
    pub archives: Vec<RatingArchive>,
    pub ai_configured: bool,
    pub ai_features: AiFeatures,
}

pub async fn get_preferences(storage: &Storage) -> Result<PreferencesResponse, RecommendError> {
    let papers = storage.list_papers().await?;
    let ratings_all = storage.load_ratings().await?;
    let profile = storage.recommendation_profile().await?;
    let archives = storage.list_feedback_archives().await?;
    let ai_features = storage.ai_features().await?;
    let ai_configured = storage.list_ai_providers().await?.configured;
    let effective_profile = IntentProfile::from_storage(&profile, ai_features.recommendation);
    let recommendation =
        RecommendationModel::new(&papers).recommend(&ratings_all, &effective_profile);
    let hidden_count = papers
        .iter()
        .filter(|paper| ratings_all.get(&paper.id).copied() == Some(1))
        .count();
    Ok(PreferencesResponse {
        ok: true,
        recommendation: PreferencesRecommendation {
            has_signal: recommendation.has_signal,
            stats: recommendation.stats.clone(),
            positive_tags: recommendation.positive_tags.clone(),
            negative_tags: recommendation.negative_tags.clone(),
        },
        hidden_count,
        recommendation_profile: profile,
        archives,
        ai_configured,
        ai_features,
    })
}
