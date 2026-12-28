use serde::{Deserialize, Serialize};

use crate::{
    AiError, AiErrorCategory, client::AiProviderConfig, complete, missing_input_error,
    parse_recommendation_suggestion, prompts, recommendation::RecommendationSuggestion,
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InsightField {
    Method,
    Contribution,
}

impl InsightField {
    fn label(self) -> &'static str {
        match self {
            Self::Method => "方法",
            Self::Contribution => "贡献",
        }
    }

    fn instructions(self) -> &'static str {
        match self {
            Self::Method => prompts::INSIGHT_METHOD_INSTRUCTIONS,
            Self::Contribution => prompts::INSIGHT_CONTRIBUTION_INSTRUCTIONS,
        }
    }
}

pub async fn translate_abstract(text: &str, config: &AiProviderConfig) -> Result<String, AiError> {
    let source = text.trim();
    if source.is_empty() {
        return Err(missing_input_error());
    }
    let prompt = format!("请将下面的英文论文摘要完整翻译成简体中文。只输出译文：\n\n{source}");
    complete(
        config,
        prompts::TRANSLATION_INSTRUCTIONS,
        &prompt,
        0.1,
        "翻译",
    )
    .await
}

pub async fn translate_title(text: &str, config: &AiProviderConfig) -> Result<String, AiError> {
    let source = text.trim();
    if source.is_empty() {
        return Err(missing_input_error());
    }
    let prompt = format!("请将下面的英文论文标题翻译成简体中文。只输出译文：\n\n{source}");
    complete(
        config,
        prompts::TITLE_TRANSLATION_INSTRUCTIONS,
        &prompt,
        0.1,
        "标题翻译",
    )
    .await
}

pub async fn generate_insight(
    title: &str,
    full_text: &str,
    field: InsightField,
    config: &AiProviderConfig,
) -> Result<String, AiError> {
    let source = full_text.trim();
    if source.is_empty() {
        return Err(AiError::new(
            AiErrorCategory::Input,
            "未提供论文全文，无法生成方法与贡献解读",
        ));
    }
    let prompt = format!(
        "论文标题：{}\n\n论文全文：\n{source}\n\n请按要求只输出对「{}」的要点列表。",
        title.trim(),
        field.label()
    );
    complete(config, field.instructions(), &prompt, 0.1, "AI 解读").await
}

pub async fn analyze_recommendation_profile(
    keywords: &[String],
    description: &str,
    config: &AiProviderConfig,
) -> Result<RecommendationSuggestion, AiError> {
    let keyword_text = keywords
        .iter()
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>()
        .join("、");
    let description = description.trim();
    if keyword_text.is_empty() && description.is_empty() {
        return Err(AiError::new(
            AiErrorCategory::Input,
            "请先填写推荐关键词或描述",
        ));
    }
    let keywords_display = if keyword_text.is_empty() {
        "（未提供）"
    } else {
        keyword_text.as_str()
    };
    let description_display = if description.is_empty() {
        "（未提供）"
    } else {
        description
    };
    let prompt = format!(
        "请根据以下用户推荐偏好输出 JSON：\n关键词：{keywords_display}\n描述：{description_display}"
    );
    let reply = complete(
        config,
        prompts::RECOMMENDATION_INSTRUCTIONS,
        &prompt,
        0.2,
        "AI 推荐",
    )
    .await?;
    parse_recommendation_suggestion(&reply)
}
