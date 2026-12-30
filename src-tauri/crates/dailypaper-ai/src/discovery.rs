use std::{collections::HashSet, fmt, future::Future, time::Duration};

use rig::{
    error::ProviderError,
    model::ModelList,
    providers::{anthropic::AnthropicConfig, gemini::GeminiConfig, openai::OpenAIConfig},
};
use serde::{Deserialize, Serialize};

use crate::{
    AiError, AiErrorCategory, AiProviderType,
    client::{build_transport, map_provider_error, shared_http_client},
    missing_key_error, validate_base_url,
};

const MAX_DISCOVERED_MODELS: usize = 500;
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq, Eq)]
pub struct AiModelDiscoveryInput {
    pub provider_type: AiProviderType,
    pub base_url: String,
    pub api_key: String,
}

impl fmt::Debug for AiModelDiscoveryInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AiModelDiscoveryInput")
            .field("provider_type", &self.provider_type)
            .field("base_url", &self.base_url)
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

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredAiModel {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiModelDiscoveryResult {
    pub models: Vec<DiscoveredAiModel>,
    pub truncated: bool,
    pub total: usize,
}

pub async fn discover_models(
    input: AiModelDiscoveryInput,
) -> Result<AiModelDiscoveryResult, AiError> {
    let base_url = validate_base_url(&input.base_url)?;
    let api_key = input.api_key.trim();
    if api_key.is_empty() {
        return Err(missing_key_error());
    }

    let shared = shared_http_client();
    let models = match input.provider_type {
        AiProviderType::OpenAiCompatible | AiProviderType::OpenAiCompletions => {
            let transport = build_transport(&base_url, shared);
            let client = OpenAIConfig::new(api_key.to_owned())
                .with_base_url(base_url)
                .connect(transport);
            list_models_with_timeout(client.list_models()).await?
        }
        AiProviderType::Anthropic => {
            let transport = build_transport(&base_url, shared);
            let client = AnthropicConfig::new(api_key.to_owned())
                .with_base_url(base_url)
                .connect(transport);
            list_models_with_timeout(client.list_models()).await?
        }
        AiProviderType::Gemini => {
            let transport = build_transport(&base_url, shared);
            let client = GeminiConfig::new(api_key.to_owned())
                .with_base_url(base_url)
                .connect(transport);
            list_models_with_timeout(client.list_models()).await?
        }
    };

    Ok(normalize_model_list(models))
}

async fn list_models_with_timeout<F>(future: F) -> Result<ModelList, AiError>
where
    F: Future<Output = Result<ModelList, ProviderError>>,
{
    match rig::wasm_compat::timeout(DISCOVERY_TIMEOUT, future).await {
        Ok(Ok(models)) => Ok(models),
        Ok(Err(error)) => Err(map_provider_error(&error, "模型发现")),
        Err(_) => Err(AiError::new(
            AiErrorCategory::Connection,
            "获取模型列表超时，请检查网络后重试",
        )),
    }
}

fn normalize_model_list(list: ModelList) -> AiModelDiscoveryResult {
    let mut seen = HashSet::new();
    let mut models = Vec::new();
    for model in list.data {
        let id = model.id.trim().to_owned();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        models.push(DiscoveredAiModel {
            id,
            name: trim_optional(model.name),
            context_window: model.context_length,
            max_output_tokens: model.max_output_tokens,
            kind: trim_optional(model.r#type),
        });
    }

    let total = models.len();
    let truncated = total > MAX_DISCOVERED_MODELS;
    models.truncate(MAX_DISCOVERED_MODELS);
    AiModelDiscoveryResult {
        models,
        truncated,
        total,
    }
}

fn trim_optional(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}
