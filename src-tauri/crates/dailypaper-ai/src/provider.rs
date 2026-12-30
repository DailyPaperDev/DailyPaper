use serde::{Deserialize, Serialize};
use url::Url;

use crate::{AiError, AiErrorCategory};

pub const MAX_FIELD: usize = 300;
pub const MAX_URL: usize = 2000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum AiProviderType {
    #[serde(rename = "openai-compatible")]
    OpenAiCompatible,
    #[serde(rename = "openai-completions")]
    OpenAiCompletions,
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "gemini")]
    Gemini,
}

impl AiProviderType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "openai-compatible",
            Self::OpenAiCompletions => "openai-completions",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }

    pub fn parse(value: &str) -> Result<Self, AiError> {
        match value.trim() {
            "openai-compatible" => Ok(Self::OpenAiCompatible),
            "openai-completions" => Ok(Self::OpenAiCompletions),
            "anthropic" => Ok(Self::Anthropic),
            "gemini" => Ok(Self::Gemini),
            other => Err(AiError::new(
                AiErrorCategory::Config,
                format!("不支持的 provider 类型：{other}"),
            )),
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAiCompatible | Self::OpenAiCompletions => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Gemini => "https://generativelanguage.googleapis.com",
        }
    }
}

pub fn mask_key(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 4 {
        return "已配置".to_owned();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("…{tail}")
}

pub fn validate_base_url(value: &str) -> Result<String, AiError> {
    let url = value.trim();
    if url.is_empty() {
        return Err(AiError::new(AiErrorCategory::Config, "Base URL 不能为空"));
    }
    if url.len() > MAX_URL {
        return Err(AiError::new(AiErrorCategory::Config, "Base URL 过长"));
    }
    let parsed = Url::parse(url).map_err(|_| {
        AiError::new(
            AiErrorCategory::Config,
            "Base URL 必须是合法的 http(s) 地址",
        )
    })?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(AiError::new(
            AiErrorCategory::Config,
            "Base URL 必须是合法的 http(s) 地址",
        ));
    }
    Ok(url.trim_end_matches('/').to_owned())
}

pub fn validate_field(value: &str, label: &str, required: bool) -> Result<String, AiError> {
    let text = value.trim();
    if required && text.is_empty() {
        return Err(AiError::new(
            AiErrorCategory::Input,
            format!("{label} 不能为空"),
        ));
    }
    if text.chars().count() > MAX_FIELD {
        return Err(AiError::new(
            AiErrorCategory::Input,
            format!("{label} 过长"),
        ));
    }
    Ok(text.to_owned())
}
