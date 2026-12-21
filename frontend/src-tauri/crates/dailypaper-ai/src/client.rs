use std::fmt;

use rig::{
    completion::CompletionRequest,
    error::ProviderError,
    providers::{anthropic::AnthropicConfig, gemini::GeminiConfig, openai::OpenAIConfig},
};

use crate::{
    AiError, AiErrorCategory, AiProviderType, classify_provider_error, missing_key_error,
    missing_provider_error, validate_base_url, validate_field,
};

#[derive(Clone)]
pub struct AiProviderConfig {
    pub provider_type: AiProviderType,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl AiProviderConfig {
    pub fn new(
        provider_type: AiProviderType,
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            provider_type,
            base_url: base_url.into(),
            model: model.into(),
            api_key: api_key.into(),
        }
    }

    pub fn validate(&self) -> Result<(), AiError> {
        if self.api_key.trim().is_empty() {
            return Err(missing_key_error());
        }
        if self.base_url.trim().is_empty() || self.model.trim().is_empty() {
            return Err(missing_provider_error());
        }
        validate_base_url(&self.base_url)?;
        validate_field(&self.model, "模型", true)?;
        Ok(())
    }
}

impl fmt::Debug for AiProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AiProviderConfig")
            .field("provider_type", &self.provider_type)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field(
                "api_key",
                &if self.api_key.is_empty() {
                    ""
                } else {
                    "REDACTED"
                },
            )
            .finish()
    }
}

/// Run one text completion through the configured provider using `rig`.
pub async fn complete(
    config: &AiProviderConfig,
    system_prompt: &str,
    prompt: &str,
    temperature: f64,
    service: &str,
) -> Result<String, AiError> {
    config.validate()?;
    let request = CompletionRequest::new(prompt)
        .preamble(system_prompt)
        .temperature(temperature);
    let output = match config.provider_type {
        AiProviderType::OpenAiCompatible => {
            let client = OpenAIConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .client();
            let model = client.responses(config.model.clone());
            model
                .call(request)
                .await
                .map(|response| response.text())
                .map_err(|error| map_rig_error(&error, service))?
        }
        AiProviderType::Anthropic => {
            let client = AnthropicConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .client();
            let model = client.completion(config.model.clone());
            model
                .call(request)
                .await
                .map(|response| response.text())
                .map_err(|error| map_rig_error(&error, service))?
        }
        AiProviderType::Gemini => {
            let client = GeminiConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .client();
            let model = client.completion(config.model.clone());
            model
                .call(request)
                .await
                .map(|response| response.text())
                .map_err(|error| map_rig_error(&error, service))?
        }
    };
    let trimmed = output.trim().to_owned();
    if trimmed.is_empty() {
        return Err(AiError::new(AiErrorCategory::Empty, "模型返回了空内容"));
    }
    Ok(trimmed)
}

fn map_rig_error(error: &ProviderError, service: &str) -> AiError {
    match error {
        ProviderError::InvalidAuthentication(_) => {
            classify_provider_error("InvalidAuthentication", "401", service)
        }
        ProviderError::ProviderResponse(response) => {
            let mut text = String::new();
            if let Some(status) = response.status {
                text.push_str(&status.as_u16().to_string());
                text.push(' ');
            }
            text.extend(response.body.chars().take(2000));
            classify_provider_error("ProviderResponse", &text, service)
        }
        ProviderError::Http(_) => AiError::new(
            AiErrorCategory::Connection,
            "连接失败，请检查网络与 Base URL",
        ),
        _ => classify_provider_error("ProviderError", &error.to_string(), service),
    }
}

#[cfg(test)]
mod tests;
