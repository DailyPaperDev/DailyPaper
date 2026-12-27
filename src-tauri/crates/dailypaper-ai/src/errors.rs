use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AiErrorCategory {
    Key,
    Config,
    Length,
    Model,
    Rate,
    Connection,
    Format,
    Empty,
    Input,
    Cancelled,
    Unknown,
}

impl AiErrorCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Config => "config",
            Self::Length => "length",
            Self::Model => "model",
            Self::Rate => "rate",
            Self::Connection => "connection",
            Self::Format => "format",
            Self::Empty => "empty",
            Self::Input => "input",
            Self::Cancelled => "cancelled",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiError {
    pub category: AiErrorCategory,
    pub message: String,
}

impl AiError {
    pub fn new(category: AiErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
        }
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AiError {}

pub fn missing_key_error() -> AiError {
    AiError::new(AiErrorCategory::Key, "请先在“设置”中配置 API Key")
}

pub fn missing_provider_error() -> AiError {
    AiError::new(AiErrorCategory::Config, "请先配置 Base URL 与模型")
}

pub fn missing_input_error() -> AiError {
    AiError::new(AiErrorCategory::Input, "论文没有可翻译的摘要")
}

/// Classify a provider failure into a safe category without echoing the raw
/// message, API key or URL details.
pub fn classify_provider_error(error_name: &str, error_message: &str, service: &str) -> AiError {
    let name = error_name.to_lowercase();
    let text = error_message.to_lowercase();
    let matches = |tokens: &[&str]| {
        tokens
            .iter()
            .any(|token| name.contains(token) || text.contains(token))
    };
    if matches(&["401", "403", "authentication", "unauthorized", "permission"]) {
        return AiError::new(AiErrorCategory::Key, "API Key 无效或没有权限");
    }
    if matches(&[
        "context length",
        "context_length",
        "maximum context",
        "too many tokens",
        "token limit",
        "context window",
    ]) {
        return AiError::new(
            AiErrorCategory::Length,
            "论文全文超出模型的上下文长度限制，无法生成解读",
        );
    }
    if matches(&["404", "model", "not found"]) {
        return AiError::new(AiErrorCategory::Model, "模型不存在或名称不正确");
    }
    if matches(&["429", "rate", "quota"]) {
        return AiError::new(AiErrorCategory::Rate, "请求过于频繁或额度不足，请稍后再试");
    }
    if matches(&[
        "timeout",
        "connect",
        "network",
        "api connection",
        "apiconnection",
    ]) {
        return AiError::new(
            AiErrorCategory::Connection,
            "连接失败，请检查网络与 Base URL",
        );
    }
    AiError::new(
        AiErrorCategory::Unknown,
        format!("{service}服务暂时不可用，请稍后重试"),
    )
}
