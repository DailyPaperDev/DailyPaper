use dailypaper_ai::analyze_recommendation_profile;
use dailypaper_storage::{RecommendationProfile, Storage};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::ai::provider_config;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationAiStatus {
    pub applied: bool,
    pub fallback: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RecommendationAiStatus {
    fn applied(keyword_count: usize, summary: String) -> Self {
        Self {
            applied: true,
            fallback: false,
            keyword_count: Some(keyword_count),
            summary: Some(summary),
            error: None,
        }
    }

    fn fallback(error: String) -> Self {
        Self {
            applied: false,
            fallback: true,
            keyword_count: None,
            summary: None,
            error: Some(error),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationProfileResponse {
    pub ok: bool,
    pub profile: RecommendationProfile,
}

#[tauri::command]
pub async fn get_recommendation_profile(
    storage: State<'_, Storage>,
) -> Result<RecommendationProfileResponse, String> {
    let profile = storage
        .recommendation_profile()
        .await
        .map_err(|error| error.to_string())?;
    Ok(RecommendationProfileResponse { ok: true, profile })
}

#[tauri::command]
pub async fn save_recommendation_profile(
    storage: State<'_, Storage>,
    keywords: Vec<String>,
    description: String,
    ai_enabled: bool,
) -> Result<RecommendationProfileResponseWithAi, String> {
    let route_keywords = keywords
        .into_iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>();
    let description = description.trim().to_owned();
    let provider = if ai_enabled {
        let features = storage
            .ai_features()
            .await
            .map_err(|error| error.to_string())?;
        if !features.recommendation {
            return Err("AI 推荐偏好辅助已在设置中关闭".to_owned());
        }
        if route_keywords.is_empty() && description.is_empty() {
            return Err("启用 AI 辅助推荐前请填写关键词或描述".to_owned());
        }
        let Some(active) = storage
            .get_active_ai_provider()
            .await
            .map_err(|error| error.to_string())?
        else {
            return Err("请先在“设置”中配置 AI provider 与 API Key，或关闭 AI 辅助推荐".to_owned());
        };
        if active.api_key.trim().is_empty() {
            return Err("请先在“设置”中配置 AI provider 与 API Key，或关闭 AI 辅助推荐".to_owned());
        }
        Some(active)
    } else {
        None
    };

    storage
        .set_recommendation_profile(&route_keywords, &description, ai_enabled)
        .await
        .map_err(|error| error.to_string())?;
    let profile = storage
        .recommendation_profile()
        .await
        .map_err(|error| error.to_string())?;

    let ai_status = if ai_enabled {
        let Some(provider) = provider else {
            return Err("请先在“设置”中配置 AI provider 与 API Key，或关闭 AI 辅助推荐".to_owned());
        };
        let status = match provider_config(&provider) {
            Ok(config) => match analyze_recommendation_profile(
                &profile.keywords,
                &profile.description,
                &config,
            )
            .await
            {
                Ok(suggestion) => storage
                    .set_recommendation_profile_ai(
                        &suggestion.keywords,
                        &suggestion.summary,
                        &provider.model,
                    )
                    .await
                    .map(|_| {
                        RecommendationAiStatus::applied(
                            suggestion.keywords.len(),
                            suggestion.summary,
                        )
                    })
                    .unwrap_or_else(|_| {
                        RecommendationAiStatus::fallback(
                            "AI 推荐服务暂时不可用，请稍后重试".to_owned(),
                        )
                    }),
                Err(error) => RecommendationAiStatus::fallback(error.message),
            },
            Err(message) => RecommendationAiStatus::fallback(message),
        };
        if status.fallback {
            if let Some(message) = status.error.as_deref() {
                let _ = storage.set_recommendation_profile_ai_error(message).await;
            }
        }
        Some(status)
    } else {
        None
    };
    let profile = storage
        .recommendation_profile()
        .await
        .map_err(|error| error.to_string())?;
    Ok(RecommendationProfileResponseWithAi {
        ok: true,
        ai_status,
        profile,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationProfileResponseWithAi {
    pub ok: bool,
    pub ai_status: Option<RecommendationAiStatus>,
    pub profile: RecommendationProfile,
}
