use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{AiError, AiErrorCategory};

pub const MAX_SUGGESTION_KEYWORDS: usize = 12;
const MAX_KEYWORD_CHARS: usize = 40;
const MAX_SUMMARY_CHARS: usize = 240;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationSuggestion {
    pub keywords: Vec<String>,
    pub summary: String,
}

/// Parse the first JSON object from an AI reply and validate its shape.
pub fn parse_recommendation_suggestion(text: &str) -> Result<RecommendationSuggestion, AiError> {
    let mut value = text.trim();
    if value.starts_with("```") {
        value = value.strip_prefix("```").unwrap_or(value).trim_start();
        if value
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("json"))
        {
            value = &value[4..];
        }
        value = value.trim_start();
        if let Some(stripped) = value.strip_suffix("```") {
            value = stripped.trim_end();
        }
    }
    let start = value.find('{');
    let end = value.rfind('}');
    let (Some(start), Some(end)) = (start, end) else {
        return Err(format_error());
    };
    if end <= start {
        return Err(format_error());
    }
    let payload: Value = serde_json::from_str(&value[start..=end]).map_err(|_| format_error())?;
    let Some(object) = payload.as_object() else {
        return Err(format_error());
    };

    let mut keywords = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(items) = object.get("keywords").and_then(Value::as_array) {
        for item in items {
            let Some(raw) = item.as_str() else {
                continue;
            };
            let cleaned = raw
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .trim_matches(|ch| ch == '"' || ch == '\'')
                .to_owned();
            if cleaned.is_empty() || cleaned.chars().count() > MAX_KEYWORD_CHARS {
                continue;
            }
            let key = cleaned.to_lowercase();
            if !seen.insert(key) {
                continue;
            }
            keywords.push(cleaned);
            if keywords.len() >= MAX_SUGGESTION_KEYWORDS {
                break;
            }
        }
    }
    if keywords.is_empty() {
        return Err(AiError::new(
            AiErrorCategory::Empty,
            "AI 未返回可用的推荐关键词",
        ));
    }
    let summary = object
        .get("summary")
        .and_then(Value::as_str)
        .map(|summary| {
            summary
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(MAX_SUMMARY_CHARS)
                .collect::<String>()
        })
        .unwrap_or_default();
    Ok(RecommendationSuggestion { keywords, summary })
}

fn format_error() -> AiError {
    AiError::new(AiErrorCategory::Format, "AI 返回的推荐关键词格式无法解析")
}

#[cfg(test)]
mod tests;
