use std::fmt;
use std::sync::OnceLock;

use dailypaper_net::SharedClient;
use rig::{
    DynModel,
    completion::CompletionRequest,
    error::ProviderError,
    http_client::{
        Bytes, DynHttpClient, Exchange, HeaderMap, HttpClientExt, HttpMiddleware, LazyBody,
        MultipartForm, Request, Response, Result as HttpResult, StreamingResponse,
    },
    operation::Completion,
    providers::{
        anthropic::AnthropicConfig,
        gemini::GeminiConfig,
        openai::{OpenAIConfig, Route},
    },
    wasm_compat::{WasmBoxedFuture, WasmCompatSend},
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
    pub context_window: Option<u32>,
    pub max_output_tokens: Option<u32>,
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
            context_window: None,
            max_output_tokens: None,
        }
    }

    pub fn with_limits(
        mut self,
        context_window: Option<u32>,
        max_output_tokens: Option<u32>,
    ) -> Self {
        self.context_window = context_window;
        self.max_output_tokens = max_output_tokens;
        self
    }

    pub fn supports_prompt_cache_retention(&self) -> bool {
        match self.provider_type {
            AiProviderType::Anthropic | AiProviderType::Gemini => true,
            AiProviderType::OpenAiCompatible | AiProviderType::OpenAiCompletions => {
                is_native_openai_base_url(&self.base_url)
            }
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
        if self.context_window == Some(0) {
            return Err(AiError::new(
                AiErrorCategory::Config,
                "上下文长度必须大于 0",
            ));
        }
        if self.max_output_tokens == Some(0) {
            return Err(AiError::new(
                AiErrorCategory::Config,
                "最大输出长度必须大于 0",
            ));
        }
        if let (Some(context_window), Some(max_output_tokens)) =
            (self.context_window, self.max_output_tokens)
            && max_output_tokens >= context_window
        {
            return Err(AiError::new(
                AiErrorCategory::Config,
                "最大输出长度必须小于上下文长度",
            ));
        }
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
            .field("context_window", &self.context_window)
            .field("max_output_tokens", &self.max_output_tokens)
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
    complete_with_http_client(
        config,
        system_prompt,
        prompt,
        temperature,
        service,
        shared_http_client(),
    )
    .await
}

/// Build the configured completion model once and reuse it for agent loops or
/// other multi-turn workflows. Provider selection, transport, proxy handling
/// and validation stay inside this crate.
pub fn completion_model(config: &AiProviderConfig) -> Result<DynModel<Completion>, AiError> {
    config.validate()?;
    Ok(build_completion_model(config, shared_http_client()))
}

#[doc(hidden)]
pub async fn complete_with_http_client(
    config: &AiProviderConfig,
    system_prompt: &str,
    prompt: &str,
    temperature: f64,
    service: &str,
    shared: SharedClient,
) -> Result<String, AiError> {
    config.validate()?;
    let model = build_completion_model(config, shared);
    let mut request = CompletionRequest::new(prompt)
        .preamble(system_prompt)
        .temperature(temperature);
    if let Some(max_tokens) = config.max_output_tokens {
        request = request.max_tokens(u64::from(max_tokens));
    }
    let output = model
        .call(request)
        .await
        .map(|response| response.text())
        .map_err(|error| map_provider_error(&error, service))?;
    let trimmed = output.trim().to_owned();
    if trimmed.is_empty() {
        return Err(AiError::new(AiErrorCategory::Empty, "模型返回了空内容"));
    }
    Ok(trimmed)
}

fn build_completion_model(config: &AiProviderConfig, shared: SharedClient) -> DynModel<Completion> {
    let model: DynModel<Completion> = match config.provider_type {
        AiProviderType::OpenAiCompatible => {
            let transport = build_transport(&config.base_url, shared);
            let client = OpenAIConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            client.responses(config.model.clone()).erase()
        }
        AiProviderType::OpenAiCompletions => {
            let transport = build_transport(&config.base_url, shared);
            let client = OpenAIConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .with_route(Route::Chat)
                .connect(transport);
            client.completion(config.model.clone()).erase()
        }
        AiProviderType::Anthropic => {
            let transport = build_transport(&config.base_url, shared);
            let client = AnthropicConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            client.completion(config.model.clone()).erase()
        }
        AiProviderType::Gemini => {
            let transport = build_transport(&config.base_url, shared);
            let client = GeminiConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            client.completion(config.model.clone()).erase()
        }
    };
    model
}

pub(crate) fn shared_http_client() -> SharedClient {
    static CLIENT: OnceLock<SharedClient> = OnceLock::new();
    CLIENT
        .get_or_init(|| SharedClient::new(|builder| builder))
        .clone()
}

pub(crate) fn build_transport(base_url: &str, shared: SharedClient) -> DynHttpClient {
    let transport = DynHttpClient::new(DynamicReqwestClient { shared });
    if is_opencode_base_url(base_url) {
        transport.with_middleware(OpenCodeSessionHeader)
    } else {
        transport
    }
}

fn is_opencode_base_url(base_url: &str) -> bool {
    url::Url::parse(base_url.trim())
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|host| host == "opencode.ai" || host.ends_with(".opencode.ai"))
}

fn is_native_openai_base_url(base_url: &str) -> bool {
    url::Url::parse(base_url.trim())
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .is_some_and(|host| host.eq_ignore_ascii_case("api.openai.com"))
}

/// Delegates each rig request to the current reqwest client, so proxy changes
/// are picked up even on long-lived provider transports.
struct DynamicReqwestClient {
    shared: SharedClient,
}

impl HttpClientExt for DynamicReqwestClient {
    fn send(
        &self,
        req: Request<Bytes>,
    ) -> impl Future<Output = HttpResult<Response<LazyBody>>> + WasmCompatSend + 'static {
        let client = self.shared.client();
        async move { rig_reqwest::ReqwestClient::from(client).send(req).await }
    }

    fn send_multipart(
        &self,
        req: Request<MultipartForm>,
    ) -> impl Future<Output = HttpResult<Response<LazyBody>>> + WasmCompatSend + 'static {
        let client = self.shared.client();
        async move {
            rig_reqwest::ReqwestClient::from(client)
                .send_multipart(req)
                .await
        }
    }

    fn send_streaming(
        &self,
        req: Request<Bytes>,
    ) -> impl Future<Output = HttpResult<StreamingResponse>> + WasmCompatSend {
        let client = self.shared.client();
        async move {
            rig_reqwest::ReqwestClient::from(client)
                .send_streaming(req)
                .await
        }
    }
}

const OPENCODE_SESSION_VALUE: &str = "dailypaper";

/// Only OpenCode-hosted providers require this session header.
struct OpenCodeSessionHeader;

impl HttpMiddleware for OpenCodeSessionHeader {
    fn before_request_headers<'a>(
        &'a self,
        _exchange: Exchange<'a>,
        headers: &'a mut HeaderMap,
    ) -> WasmBoxedFuture<'a, HttpResult<()>> {
        Box::pin(async move {
            if let Ok(value) = OPENCODE_SESSION_VALUE.parse() {
                headers.insert("x-opencode-session", value);
            }
            Ok(())
        })
    }
}

/// Map a Rig provider failure into a safe, user-facing AI error.
pub fn map_provider_error(error: &ProviderError, service: &str) -> AiError {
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
