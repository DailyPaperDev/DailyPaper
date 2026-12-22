use std::{sync::Arc, time::Duration};

use dailypaper_net::SharedClient;
use reqwest::{Method, redirect::Policy};
use serde_json::Value;
use tokio::{
    sync::Mutex,
    time::{Instant, sleep},
};
use url::Url;

use crate::config::CollectorConfig;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectorHttpError {
    Status(u16),
    Network,
    InvalidResponse,
    Client,
    Message(String),
}

impl std::fmt::Display for CollectorHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(code) => write!(formatter, "HTTP {code}"),
            Self::Network => formatter.write_str("网络请求失败"),
            Self::InvalidResponse => formatter.write_str("上游响应格式无效"),
            Self::Client => formatter.write_str("HTTP 客户端初始化失败"),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CollectorHttpError {}

#[derive(Clone, Debug)]
pub struct HttpOptions {
    pub timeout_seconds: u64,
    pub retries: u32,
    pub backoff_seconds: f64,
    pub rate_limit_seconds: f64,
    pub user_agent: String,
}

impl HttpOptions {
    pub fn from_config(config: &CollectorConfig) -> Self {
        Self {
            timeout_seconds: config.timeout_seconds,
            retries: config.retries,
            backoff_seconds: config.backoff_seconds,
            rate_limit_seconds: config.rate_limit_seconds,
            user_agent: config.user_agent.clone(),
        }
    }
}

struct Inner {
    client: SharedClient,
    retries: u32,
    backoff: Duration,
    rate_limit: Duration,
    next_request: Mutex<Instant>,
}

#[derive(Clone)]
pub struct HttpFetcher {
    inner: Arc<Inner>,
}

impl HttpFetcher {
    pub fn new(options: HttpOptions) -> Result<Self, CollectorHttpError> {
        let timeout = Duration::from_secs(options.timeout_seconds.max(1));
        let user_agent = options.user_agent;
        let client = SharedClient::new(move |builder| {
            builder
                .timeout(timeout)
                .user_agent(user_agent.clone())
                .redirect(Policy::limited(3))
        });
        Ok(Self {
            inner: Arc::new(Inner {
                client,
                retries: options.retries,
                backoff: Duration::from_secs_f64(options.backoff_seconds.max(0.0)),
                rate_limit: Duration::from_secs_f64(options.rate_limit_seconds.max(0.0)),
                next_request: Mutex::new(Instant::now()),
            }),
        })
    }

    pub fn from_config(config: &CollectorConfig) -> Result<Self, CollectorHttpError> {
        Self::new(HttpOptions::from_config(config))
    }

    async fn wait_rate_limit(&self) {
        if self.inner.rate_limit.is_zero() {
            return;
        }
        let wait = {
            let mut next = self.inner.next_request.lock().await;
            let now = Instant::now();
            let scheduled = if *next > now { *next } else { now };
            *next = scheduled + self.inner.rate_limit;
            scheduled.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            sleep(wait).await;
        }
    }

    async fn backoff(&self, attempt: u32) {
        if self.inner.backoff.is_zero() {
            return;
        }
        let factor = 1u32 << attempt.min(8);
        sleep(self.inner.backoff * factor).await;
    }

    async fn send(
        &self,
        method: Method,
        url: &str,
        form: Option<&[(String, String)]>,
    ) -> Result<reqwest::Response, CollectorHttpError> {
        let mut attempt = 0u32;
        loop {
            self.wait_rate_limit().await;
            let client = self.inner.client.client();
            let mut builder = client.request(method.clone(), url);
            if let Some(form) = form {
                builder = builder.form(form);
            }
            match builder.send().await {
                Ok(response) => {
                    let status = response.status();
                    if status.is_success() {
                        return Ok(response);
                    }
                    let retryable =
                        matches!(status.as_u16(), 408 | 425 | 429) || status.is_server_error();
                    if retryable && attempt < self.inner.retries {
                        self.backoff(attempt).await;
                        attempt += 1;
                        continue;
                    }
                    return Err(CollectorHttpError::Status(status.as_u16()));
                }
                Err(_) => {
                    if attempt < self.inner.retries {
                        self.backoff(attempt).await;
                        attempt += 1;
                        continue;
                    }
                    return Err(CollectorHttpError::Network);
                }
            }
        }
    }

    pub async fn get_json(&self, url: &str) -> Result<Value, CollectorHttpError> {
        let response = self.send(Method::GET, url, None).await?;
        response
            .json::<Value>()
            .await
            .map_err(|_| CollectorHttpError::InvalidResponse)
    }

    pub async fn get_text(&self, url: &str) -> Result<String, CollectorHttpError> {
        let response = self.send(Method::GET, url, None).await?;
        response
            .text()
            .await
            .map_err(|_| CollectorHttpError::InvalidResponse)
    }

    pub async fn post_form_json(
        &self,
        url: &str,
        form: &[(String, String)],
    ) -> Result<Value, CollectorHttpError> {
        let response = self.send(Method::POST, url, Some(form)).await?;
        response
            .json::<Value>()
            .await
            .map_err(|_| CollectorHttpError::InvalidResponse)
    }

    pub async fn post_form_text(
        &self,
        url: &str,
        form: &[(String, String)],
    ) -> Result<String, CollectorHttpError> {
        let response = self.send(Method::POST, url, Some(form)).await?;
        response
            .text()
            .await
            .map_err(|_| CollectorHttpError::InvalidResponse)
    }

    pub async fn get_json_with_query(
        &self,
        url: &str,
        query: &[(String, String)],
    ) -> Result<Value, CollectorHttpError> {
        self.get_json(&append_query(url, query)?).await
    }

    pub async fn get_text_with_query(
        &self,
        url: &str,
        query: &[(String, String)],
    ) -> Result<String, CollectorHttpError> {
        self.get_text(&append_query(url, query)?).await
    }

    /// Prefer form POST; fall back to GET only for HTTP status failures.
    pub async fn post_form_json_with_get_fallback(
        &self,
        url: &str,
        form: &[(String, String)],
    ) -> Result<Value, CollectorHttpError> {
        match self.post_form_json(url, form).await {
            Ok(value) => Ok(value),
            Err(CollectorHttpError::Status(_)) => self.get_json_with_query(url, form).await,
            Err(error) => Err(error),
        }
    }

    /// Prefer form POST; fall back to GET only for HTTP status failures.
    pub async fn post_form_text_with_get_fallback(
        &self,
        url: &str,
        form: &[(String, String)],
    ) -> Result<String, CollectorHttpError> {
        match self.post_form_text(url, form).await {
            Ok(value) => Ok(value),
            Err(CollectorHttpError::Status(_)) => self.get_text_with_query(url, form).await,
            Err(error) => Err(error),
        }
    }
}

fn append_query(url: &str, query: &[(String, String)]) -> Result<String, CollectorHttpError> {
    let mut parsed = Url::parse(url).map_err(|_| CollectorHttpError::InvalidResponse)?;
    parsed.query_pairs_mut().extend_pairs(
        query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    );
    Ok(parsed.to_string())
}
