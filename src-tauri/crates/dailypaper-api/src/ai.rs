use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex},
};

use dailypaper_ai::{
    AiErrorCategory, AiModelDiscoveryInput, AiModelDiscoveryResult, AiProviderConfig,
    AiProviderType, InsightField, discover_models, generate_insight as generate_ai_insight,
    translate_abstract, translate_title,
};
use dailypaper_pdf::FullTextService;
use dailypaper_storage::{
    AiFeatures, AiFeaturesUpdateError, AiProviderPatch, AiProviderPublic, AiProviderSecret,
    AiProvidersState, DEFAULT_AI_MODEL, LegacyAiSettings, LocalPdfRecord, Storage,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

#[derive(Default)]
pub struct AiOperationLocks {
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl AiOperationLocks {
    async fn acquire(&self, key: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self
                .locks
                .lock()
                .expect("AI lock map should not be poisoned");
            locks.retain(|_, value| Arc::strong_count(value) > 1);
            Arc::clone(
                locks
                    .entry(key.to_owned())
                    .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
            )
        };
        lock.lock_owned().await
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiFeaturesResponse {
    pub ok: bool,
    pub features: AiFeatures,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProvidersResponse {
    pub ok: bool,
    pub providers: Vec<AiProviderPublic>,
    pub default_id: Option<String>,
    pub configured: bool,
}

impl From<AiProvidersState> for AiProvidersResponse {
    fn from(state: AiProvidersState) -> Self {
        Self {
            ok: true,
            providers: state.providers,
            default_id: state.default_id,
            configured: state.configured,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderMutationResponse {
    pub ok: bool,
    pub provider: AiProviderPublic,
    pub providers: Vec<AiProviderPublic>,
    pub default_id: Option<String>,
    pub configured: bool,
}

impl AiProviderMutationResponse {
    fn new(provider: AiProviderPublic, state: AiProvidersState) -> Self {
        Self {
            ok: true,
            provider,
            providers: state.providers,
            default_id: state.default_id,
            configured: state.configured,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsResponse {
    pub ok: bool,
    pub configured: bool,
    pub api_key_hint: String,
    pub base_url: String,
    pub model: String,
    pub providers: Vec<AiProviderPublic>,
    pub default_id: Option<String>,
}

async fn settings_response(storage: &Storage) -> Result<AiSettingsResponse, String> {
    let legacy: LegacyAiSettings = storage
        .legacy_ai_settings()
        .await
        .map_err(|error| error.to_string())?;
    let state = storage
        .list_ai_providers()
        .await
        .map_err(|error| error.to_string())?;
    Ok(AiSettingsResponse {
        ok: true,
        configured: legacy.configured,
        api_key_hint: legacy.api_key_hint,
        base_url: legacy.base_url,
        model: legacy.model,
        providers: state.providers,
        default_id: state.default_id,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<AiErrorCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverAiModelsRequest {
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub provider_type: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

impl fmt::Debug for DiscoverAiModelsRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DiscoverAiModelsRequest")
            .field("provider_id", &self.provider_id)
            .field("provider_type", &self.provider_type)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "REDACTED"))
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResponse {
    pub ok: bool,
    pub paper_id: String,
    pub field: String,
    pub text: String,
    pub cached: bool,
    pub model: String,
}

pub(crate) fn provider_config(secret: &AiProviderSecret) -> Result<AiProviderConfig, String> {
    let provider_type =
        AiProviderType::parse(&secret.provider_type).map_err(|error| error.message)?;
    let selected_model = secret.model.trim();
    let limits = secret
        .model_specs
        .iter()
        .find(|spec| spec.id.trim() == selected_model)
        .map(|spec| (spec.context_window, spec.max_output_tokens))
        .unwrap_or((None, None));
    Ok(AiProviderConfig::new(
        provider_type,
        secret.base_url.clone(),
        secret.model.clone(),
        secret.api_key.clone(),
    )
    .with_limits(limits.0, limits.1))
}

fn trimmed_non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

async fn resolve_model_discovery_input(
    storage: &Storage,
    request: DiscoverAiModelsRequest,
) -> Result<AiModelDiscoveryInput, String> {
    let stored = match trimmed_non_empty(request.provider_id.as_deref()) {
        Some(provider_id) => Some(
            storage
                .get_private_ai_provider(provider_id)
                .await
                .map_err(|error| error.to_string())?,
        ),
        None => None,
    };
    let provider_type = trimmed_non_empty(request.provider_type.as_deref())
        .map(str::to_owned)
        .or_else(|| stored.as_ref().map(|secret| secret.provider_type.clone()))
        .ok_or_else(|| "缺少 providerType".to_owned())?;
    let base_url = trimmed_non_empty(request.base_url.as_deref())
        .map(str::to_owned)
        .or_else(|| stored.as_ref().map(|secret| secret.base_url.clone()))
        .ok_or_else(|| "缺少 baseUrl".to_owned())?;
    let api_key = trimmed_non_empty(request.api_key.as_deref())
        .map(str::to_owned)
        .or_else(|| stored.as_ref().map(|secret| secret.api_key.clone()))
        .ok_or_else(|| "缺少 apiKey".to_owned())?;
    let provider_type = AiProviderType::parse(&provider_type).map_err(|error| error.message)?;
    Ok(AiModelDiscoveryInput {
        provider_type,
        base_url,
        api_key,
    })
}

async fn discover_ai_models_with_storage(
    storage: &Storage,
    request: DiscoverAiModelsRequest,
) -> Result<AiModelDiscoveryResult, String> {
    let input = resolve_model_discovery_input(storage, request).await?;
    discover_models(input).await.map_err(|error| error.message)
}

#[tauri::command]
pub async fn get_ai_features(storage: State<'_, Storage>) -> Result<AiFeaturesResponse, String> {
    let features = storage
        .ai_features()
        .await
        .map_err(|error| error.to_string())?;
    Ok(AiFeaturesResponse { ok: true, features })
}

#[tauri::command]
pub async fn save_ai_features(
    storage: State<'_, Storage>,
    features: serde_json::Map<String, Value>,
) -> Result<AiFeaturesResponse, String> {
    match storage.update_ai_features(&features).await {
        Ok(features) => Ok(AiFeaturesResponse { ok: true, features }),
        Err(AiFeaturesUpdateError::Validation(message)) => Err(message),
        Err(AiFeaturesUpdateError::Storage(error)) => Err(error.to_string()),
    }
}

#[tauri::command]
pub async fn save_ai_settings(
    storage: State<'_, Storage>,
    api_key: Option<String>,
    clear: Option<bool>,
) -> Result<AiSettingsResponse, String> {
    storage
        .update_legacy_ai_settings(api_key.as_deref(), clear.unwrap_or(false))
        .await
        .map_err(|error| error.to_string())?;
    settings_response(&storage).await
}

#[tauri::command]
pub async fn get_ai_providers(storage: State<'_, Storage>) -> Result<AiProvidersResponse, String> {
    let state = storage
        .list_ai_providers()
        .await
        .map_err(|error| error.to_string())?;
    Ok(state.into())
}

#[tauri::command]
pub async fn discover_ai_models(
    storage: State<'_, Storage>,
    input: DiscoverAiModelsRequest,
) -> Result<AiModelDiscoveryResult, String> {
    discover_ai_models_with_storage(storage.inner(), input).await
}

#[tauri::command]
pub async fn create_ai_provider(
    storage: State<'_, Storage>,
    input: AiProviderPatch,
) -> Result<AiProviderMutationResponse, String> {
    let provider = storage
        .create_ai_provider(input)
        .await
        .map_err(|error| error.to_string())?;
    let state = storage
        .list_ai_providers()
        .await
        .map_err(|error| error.to_string())?;
    Ok(AiProviderMutationResponse::new(provider, state))
}

#[tauri::command]
pub async fn update_ai_provider(
    storage: State<'_, Storage>,
    provider_id: String,
    input: AiProviderPatch,
) -> Result<AiProviderMutationResponse, String> {
    let provider = storage
        .update_ai_provider(&provider_id, input)
        .await
        .map_err(|error| error.to_string())?;
    let state = storage
        .list_ai_providers()
        .await
        .map_err(|error| error.to_string())?;
    Ok(AiProviderMutationResponse::new(provider, state))
}

#[tauri::command]
pub async fn delete_ai_provider(
    storage: State<'_, Storage>,
    provider_id: String,
) -> Result<AiProvidersResponse, String> {
    let state = storage
        .delete_ai_provider(&provider_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(state.into())
}

#[tauri::command]
pub async fn set_default_ai_provider(
    storage: State<'_, Storage>,
    provider_id: String,
) -> Result<AiProvidersResponse, String> {
    let state = storage
        .set_default_ai_provider(&provider_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(state.into())
}

#[tauri::command]
pub async fn test_ai_provider(
    storage: State<'_, Storage>,
    provider_id: String,
) -> Result<ProviderTestResult, String> {
    let secret = storage
        .get_private_ai_provider(&provider_id)
        .await
        .map_err(|error| error.to_string())?;
    if secret.api_key.trim().is_empty() {
        return Ok(ProviderTestResult {
            ok: false,
            message: None,
            category: Some(AiErrorCategory::Key),
            error: Some("该 provider 尚未配置 API Key".to_owned()),
        });
    }
    let config = provider_config(&secret)?;
    match translate_abstract("Reply with the single word: ok", &config).await {
        Ok(_) => Ok(ProviderTestResult {
            ok: true,
            message: Some("连接成功".to_owned()),
            category: None,
            error: None,
        }),
        Err(error) => Ok(ProviderTestResult {
            ok: false,
            message: None,
            category: Some(error.category),
            error: Some(error.message),
        }),
    }
}

#[tauri::command]
pub async fn translate_paper(
    storage: State<'_, Storage>,
    locks: State<'_, AiOperationLocks>,
    paper_id: String,
    field: Option<String>,
) -> Result<TranslationResponse, String> {
    let paper_id = paper_id.trim().to_owned();
    if paper_id.is_empty() {
        return Err("paperId 必须是非空字符串".to_owned());
    }
    let field = field
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "abstract".to_owned());
    if field != "abstract" && field != "title" {
        return Err("暂不支持翻译该字段".to_owned());
    }
    let features = storage
        .ai_features()
        .await
        .map_err(|error| error.to_string())?;
    if !features.translation {
        return Err("翻译功能已在设置中关闭".to_owned());
    }
    let _guard = locks.acquire(&format!("{paper_id}:{field}")).await;
    if field == "title" {
        let Some(paper) = storage
            .get_paper_title_source(&paper_id)
            .await
            .map_err(|error| error.to_string())?
        else {
            return Err("论文不存在".to_owned());
        };
        if !paper.title_zh.trim().is_empty() {
            let model = if paper.title_translation_model.trim().is_empty() {
                DEFAULT_AI_MODEL.to_owned()
            } else {
                paper.title_translation_model
            };
            return Ok(TranslationResponse {
                ok: true,
                paper_id,
                field,
                text: paper.title_zh,
                cached: true,
                model,
            });
        }
        let source = paper.title.trim();
        if source.is_empty() {
            return Err("这篇论文没有英文标题可翻译".to_owned());
        }
        let Some(provider) = storage
            .get_active_ai_provider()
            .await
            .map_err(|error| error.to_string())?
        else {
            return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
        };
        if provider.api_key.trim().is_empty() {
            return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
        }
        let config = provider_config(&provider)?;
        let translated = translate_title(source, &config)
            .await
            .map_err(|error| error.message)?;
        let saved = storage
            .set_title_translation(&paper_id, &translated, &provider.model)
            .await
            .map_err(|error| error.to_string())?;
        return Ok(TranslationResponse {
            ok: true,
            paper_id,
            field,
            text: saved.title_zh,
            cached: false,
            model: saved.title_translation_model,
        });
    }
    let Some(paper) = storage
        .get_paper_abstract_source(&paper_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("论文不存在".to_owned());
    };
    if !paper.abstract_zh.trim().is_empty() {
        let model = if paper.translation_model.trim().is_empty() {
            DEFAULT_AI_MODEL.to_owned()
        } else {
            paper.translation_model
        };
        return Ok(TranslationResponse {
            ok: true,
            paper_id,
            field,
            text: paper.abstract_zh,
            cached: true,
            model,
        });
    }
    let source = paper.abstract_text.trim();
    if source.is_empty() {
        return Err("这篇论文没有英文摘要可翻译".to_owned());
    }
    let Some(provider) = storage
        .get_active_ai_provider()
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
    };
    if provider.api_key.trim().is_empty() {
        return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
    }
    let config = provider_config(&provider)?;
    let translated = translate_abstract(source, &config)
        .await
        .map_err(|error| error.message)?;
    let saved = storage
        .set_abstract_translation(&paper_id, &translated, &provider.model)
        .await
        .map_err(|error| error.to_string())?;
    Ok(TranslationResponse {
        ok: true,
        paper_id,
        field,
        text: saved.abstract_zh,
        cached: false,
        model: saved.translation_model,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InsightResponse {
    pub ok: bool,
    pub paper_id: String,
    pub field: String,
    pub text: String,
    pub cached: bool,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_pdf: Option<LocalPdfRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[tauri::command]
pub async fn interpret_paper(
    storage: State<'_, Storage>,
    fulltext: State<'_, Arc<FullTextService>>,
    locks: State<'_, AiOperationLocks>,
    paper_id: String,
    field: Option<String>,
) -> Result<InsightResponse, String> {
    let paper_id = paper_id.trim().to_owned();
    if paper_id.is_empty() {
        return Err("paperId 必须是非空字符串".to_owned());
    }
    let field = field
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "method".to_owned());
    let insight_field = match field.as_str() {
        "method" => InsightField::Method,
        "contribution" => InsightField::Contribution,
        _ => return Err("field 只能是 method 或 contribution".to_owned()),
    };
    let features = storage
        .ai_features()
        .await
        .map_err(|error| error.to_string())?;
    if !features.insights {
        return Err("AI 总结与解读已在设置中关闭".to_owned());
    }
    let _guard = locks.acquire(&format!("{paper_id}:{field}")).await;
    let Some(paper) = storage
        .get_paper_insight_source(&paper_id)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("论文不存在".to_owned());
    };
    let existing = match insight_field {
        InsightField::Method => paper.method.trim(),
        InsightField::Contribution => paper.contribution.trim(),
    };
    if !existing.is_empty() {
        return Ok(InsightResponse {
            ok: true,
            paper_id,
            field,
            text: existing.to_owned(),
            cached: true,
            model: paper.insight_model,
            generated_at: None,
            local_pdf: None,
            source: None,
        });
    }
    let Some(provider) = storage
        .get_active_ai_provider()
        .await
        .map_err(|error| error.to_string())?
    else {
        return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
    };
    if provider.api_key.trim().is_empty() {
        return Err("请先在“设置”中配置启用的 provider 与 API Key".to_owned());
    }
    let config = provider_config(&provider)?;
    let source = fulltext
        .load_full_text(&paper_id)
        .await
        .map_err(|error| error.message)?;
    let generated = generate_ai_insight(&paper.title, &source.text, insight_field, &config)
        .await
        .map_err(|error| error.message)?;
    let saved = storage
        .set_generated_insight(&paper_id, &field, &generated, &provider.model)
        .await
        .map_err(|error| error.to_string())?;
    Ok(InsightResponse {
        ok: true,
        paper_id,
        field,
        text: saved.text,
        cached: false,
        model: saved.model,
        generated_at: Some(saved.generated_at),
        local_pdf: source.local_pdf,
        source: Some(source.source),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dailypaper_storage::AiProviderPatch;
    use tempfile::tempdir;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    async fn start_models_server(
        expected_requests: usize,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut requests = Vec::new();
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let count = stream.read(&mut chunk).await.unwrap();
                    if count == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..count]);
                    if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                requests.push(String::from_utf8_lossy(&buffer).into_owned());
                let body = r#"{"data":[{"id":"model-a","name":"Model A"}]}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
            requests
        });
        (format!("http://{address}"), handle)
    }

    #[test]
    fn deserializes_discovery_request_and_redacts_api_key() {
        let request: DiscoverAiModelsRequest = serde_json::from_str(
            r#"{"providerId":"p1","providerType":"openai-completions","baseUrl":"https://api.example.org/v1","apiKey":"secret-key-1234"}"#,
        )
        .unwrap();
        assert_eq!(request.provider_id.as_deref(), Some("p1"));
        assert_eq!(request.provider_type.as_deref(), Some("openai-completions"));
        assert_eq!(
            request.base_url.as_deref(),
            Some("https://api.example.org/v1")
        );
        assert_eq!(request.api_key.as_deref(), Some("secret-key-1234"));

        let debug = format!("{request:?}");
        assert!(!debug.contains("secret-key-1234"));
        assert!(debug.contains("REDACTED"));
    }

    #[tokio::test]
    async fn discovers_models_with_stored_key_fallback_and_explicit_override() {
        let temp = tempdir().unwrap();
        let storage = Storage::open(&temp.path().join("radar.db")).await.unwrap();

        let missing = discover_ai_models_with_storage(
            &storage,
            DiscoverAiModelsRequest {
                provider_id: None,
                provider_type: None,
                base_url: None,
                api_key: None,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(missing, "缺少 providerType");

        let (base_url, handle) = start_models_server(2).await;
        let created = storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Saved".to_owned()),
                provider_type: Some("openai-completions".to_owned()),
                base_url: Some(format!("{base_url}/v1")),
                model: Some("model-x".to_owned()),
                api_key: Some("saved-secret".to_owned()),
                is_default: Some(true),
                ..Default::default()
            })
            .await
            .unwrap();

        let stored = discover_ai_models_with_storage(
            &storage,
            DiscoverAiModelsRequest {
                provider_id: Some(created.id.clone()),
                provider_type: None,
                base_url: None,
                api_key: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(stored.models[0].id, "model-a");

        let overridden = discover_ai_models_with_storage(
            &storage,
            DiscoverAiModelsRequest {
                provider_id: Some(created.id),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some(format!("{base_url}/v1")),
                api_key: Some("override-secret".to_owned()),
            },
        )
        .await
        .unwrap();
        assert_eq!(overridden.total, 1);

        let requests = handle.await.unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].starts_with("GET /v1/models "));
        assert!(requests[1].starts_with("GET /v1/models "));
        let first = requests[0].to_ascii_lowercase();
        assert!(first.contains("authorization: bearer saved-secret"));
        let second = requests[1].to_ascii_lowercase();
        assert!(second.contains("authorization: bearer override-secret"));
    }

    #[tokio::test]
    async fn provider_config_applies_selected_model_limits() {
        use dailypaper_storage::AiProviderModelSpec;

        let temp = tempdir().unwrap();
        let storage = Storage::open(&temp.path().join("radar.db")).await.unwrap();
        let created = storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Limited".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://api.example.com/v1".to_owned()),
                model: Some("model-x".to_owned()),
                models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
                model_specs: Some(vec![
                    AiProviderModelSpec {
                        id: "model-x".to_owned(),
                        context_window: Some(128_000),
                        max_output_tokens: Some(8_192),
                    },
                    AiProviderModelSpec {
                        id: "model-a".to_owned(),
                        context_window: Some(64_000),
                        max_output_tokens: None,
                    },
                ]),
                api_key: Some("sk-limits-1234".to_owned()),
                is_default: Some(true),
                ..Default::default()
            })
            .await
            .unwrap();

        let secret = storage.get_private_ai_provider(&created.id).await.unwrap();
        let configured = provider_config(&secret).unwrap();
        assert_eq!(configured.model, "model-x");
        assert_eq!(configured.context_window, Some(128_000));
        assert_eq!(configured.max_output_tokens, Some(8_192));

        let mut switched = secret.clone();
        switched.model = "model-a".to_owned();
        let configured = provider_config(&switched).unwrap();
        assert_eq!(configured.model, "model-a");
        assert_eq!(configured.context_window, Some(64_000));
        assert_eq!(configured.max_output_tokens, None);

        let mut unlimited = secret;
        unlimited.model = "model-b".to_owned();
        let configured = provider_config(&unlimited).unwrap();
        assert_eq!(configured.model, "model-b");
        assert_eq!(configured.context_window, None);
        assert_eq!(configured.max_output_tokens, None);
    }
}
