use std::{
    collections::{BTreeMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use dailypaper_agent::{
    LiteratureSearch, LiteratureSearchItem, LiteratureSearchRequest, LiteratureSearchResponse,
    LiteratureSearchSource,
};
use dailypaper_browser::{
    AutomatedAccess, BrowserAccessConfig, BrowserError, CacheLimits, CachedPage, ChallengeInput,
    DomainThrottle, FailureKind, PageCache, PageExtraction, PageMode, PublisherId, PublisherPolicy,
    RateLimitPolicy, SearchExtraction, SearchPolicy, SearchResultItem, SearchSource,
    all_publisher_policies, build_search_url, cache_key, detect_challenge,
    extract_page_with_access, extract_search_page, publisher_for_url, publisher_policy,
    random_jitter, search_policy, search_source_for_url, validate_public_http_url,
    validate_search_url,
};
use dailypaper_collector::{BrowserPageFetcher, BrowserPageRequest, BrowserPageResult};
use dailypaper_storage::Storage;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value as JsonValue;
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    webview::{NewWindowResponse, PageLoadEvent, PermissionResponse},
};
use tokio::sync::{broadcast, oneshot};
use url::Url;

const BROWSER_WINDOW_LABEL: &str = "publisher-collector";
const CACHE_RELATIVE_PATH: &str = "browser/cache.json";
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(30);
const EVAL_TIMEOUT: Duration = Duration::from_secs(8);
const EXTRACT_TIMEOUT: Duration = Duration::from_secs(10);
const SETTLE_DELAY: Duration = Duration::from_millis(450);
const PROBE_INTERVAL: Duration = Duration::from_millis(500);
const RENDER_POLL_INTERVAL: Duration = Duration::from_millis(400);
const RENDER_WAIT: Duration = Duration::from_secs(4);
const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;
const MAX_SEARCH_RESULTS: usize = 20;
const MIN_URL_CONTENT_TEXT_CHARS: usize = 160;
const SEARCH_CACHE_MAX_ENTRIES: usize = 24;
const SEARCH_CACHE_MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const SEARCH_CACHE_TTL_SECS: u64 = 15 * 60;
const DEFAULT_MAX_PAGES: u32 = 1;
const MAX_PAGES_LIMIT: u32 = 20;

const PROBE_SCRIPT: &str = r#"(function () {
  try {
    return {
      ok: true,
      url: String(window.location.href),
      readyState: String(document.readyState || "")
    };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
})()"#;

const SNAPSHOT_SCRIPT: &str = r#"(function () {
  try {
    var root = document.documentElement;
    var html = root ? root.outerHTML : "";
    var tooLarge = html.length > 4000000;
    var body = document.body;
    var bodyText = body ? String(body.innerText || body.textContent || "").trim() : "";
    return {
      ok: true,
      url: String(window.location.href),
      title: String(document.title || ""),
      tooLarge: tooLarge,
      html: tooLarge ? "" : html,
      bodyTextLength: bodyText.length,
      hasPasswordField: Boolean(document.querySelector('input[type="password"]')),
      hasCaptchaWidget: Boolean(document.querySelector('.g-recaptcha,.h-captcha,iframe[src*="captcha"],iframe[src*="challenges.cloudflare.com"],input[name*="captcha"]'))
    };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
})()"#;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserPageSource {
    Cache,
    Network,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserPageResponse {
    pub publisher: PublisherId,
    pub mode: PageMode,
    pub url: String,
    pub final_url: String,
    pub source: BrowserPageSource,
    pub fetched_at_unix: u64,
    pub expires_at_unix: u64,
    pub extraction: PageExtraction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserPublisherInfo {
    pub id: String,
    pub display_name: String,
    pub allowed_hosts: Vec<String>,
    pub min_interval_ms: u64,
    pub jitter_ms: u64,
    pub automated_access: String,
    pub policy_reason: Option<String>,
    pub alternative: Option<String>,
}

#[derive(Default)]
struct CacheSlot {
    path: Option<PathBuf>,
    cache: PageCache,
}

#[derive(Copy, Clone, Debug)]
struct AuthorizedHostRatePolicy;

static AUTHORIZED_HOST_POLICY: AuthorizedHostRatePolicy = AuthorizedHostRatePolicy;

impl RateLimitPolicy for AuthorizedHostRatePolicy {
    fn min_interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn jitter(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn base_backoff(&self) -> Duration {
        Duration::from_secs(120)
    }

    fn max_backoff(&self) -> Duration {
        Duration::from_secs(2 * 60 * 60)
    }

    fn challenge_backoff(&self) -> Duration {
        Duration::from_secs(30 * 60)
    }

    fn max_challenge_backoff(&self) -> Duration {
        Duration::from_secs(12 * 60 * 60)
    }
}

#[derive(Clone, Debug)]
enum BrowserAccessPolicy {
    Publisher(&'static PublisherPolicy),
    Search(&'static SearchPolicy),
    AuthorizedHost { host: String },
}

impl BrowserAccessPolicy {
    fn validate_url(&self, access: &BrowserAccessConfig, url: &Url) -> Result<(), BrowserError> {
        match self {
            Self::Publisher(policy) => access.ensure_url_access(policy, url),
            Self::Search(policy) => validate_search_url(policy.source, url),
            Self::AuthorizedHost { host } => {
                validate_public_http_url(url)?;
                let actual = normalized_url_host(url)?;
                if actual == *host && access.allows_override_for_host(&actual) {
                    Ok(())
                } else {
                    Err(BrowserError::HostNotAllowed {
                        publisher: "授权白名单",
                        host: actual,
                    })
                }
            }
        }
    }

    fn reserve(&self, throttle: &mut DomainThrottle, domain: &str, now: Instant) -> Duration {
        match self {
            Self::Publisher(policy) => {
                throttle.reserve(domain, *policy, now, random_jitter(policy.jitter))
            }
            Self::Search(policy) => {
                throttle.reserve(domain, *policy, now, random_jitter(policy.jitter))
            }
            Self::AuthorizedHost { .. } => throttle.reserve(
                domain,
                &AUTHORIZED_HOST_POLICY,
                now,
                random_jitter(AUTHORIZED_HOST_POLICY.jitter()),
            ),
        }
    }

    fn record_failure(
        &self,
        throttle: &mut DomainThrottle,
        domain: &str,
        now: Instant,
        kind: FailureKind,
    ) -> Duration {
        match self {
            Self::Publisher(policy) => throttle.record_failure(domain, *policy, now, kind),
            Self::Search(policy) => throttle.record_failure(domain, *policy, now, kind),
            Self::AuthorizedHost { .. } => {
                throttle.record_failure(domain, &AUTHORIZED_HOST_POLICY, now, kind)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct NavigationScope {
    policy: BrowserAccessPolicy,
    access: BrowserAccessConfig,
}

#[derive(Clone, Debug)]
struct SearchCacheEntry {
    source: String,
    final_url: String,
    title: Option<String>,
    total: Option<u64>,
    results: Vec<LiteratureSearchItem>,
    html: String,
    fetched_at_unix: u64,
    expires_at_unix: u64,
}

impl SearchCacheEntry {
    fn into_response(self, include_html: bool) -> LiteratureSearchResponse {
        LiteratureSearchResponse {
            source: self.source,
            final_url: Some(self.final_url),
            title: self.title,
            total: self.total,
            results: self.results,
            html: include_html.then_some(self.html),
        }
    }
}

#[derive(Default)]
struct SearchCache {
    entries: BTreeMap<String, SearchCacheEntry>,
    total_bytes: usize,
}

impl SearchCache {
    fn get(&mut self, key: &str, now_unix: u64) -> Option<SearchCacheEntry> {
        let expired = self
            .entries
            .get(key)
            .is_some_and(|entry| entry.expires_at_unix <= now_unix);
        if expired {
            self.remove(key);
            return None;
        }
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: String, entry: SearchCacheEntry) {
        let size = search_cache_entry_bytes(&entry);
        if self.entries.len() >= SEARCH_CACHE_MAX_ENTRIES
            && !self.entries.contains_key(&key)
            && let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| (entry.fetched_at_unix, entry.final_url.as_str()))
                .map(|(key, _)| key.clone())
        {
            self.remove(&oldest);
        }
        self.remove(&key);
        if size > MAX_HTML_BYTES
            || self.total_bytes.saturating_add(size) > SEARCH_CACHE_MAX_TOTAL_BYTES
        {
            return;
        }
        self.total_bytes = self.total_bytes.saturating_add(size);
        self.entries.insert(key, entry);
    }

    fn remove(&mut self, key: &str) {
        if let Some(entry) = self.entries.remove(key) {
            self.total_bytes = self
                .total_bytes
                .saturating_sub(search_cache_entry_bytes(&entry));
        }
    }
}

fn search_cache_entry_bytes(entry: &SearchCacheEntry) -> usize {
    entry.html.len()
        + entry.final_url.len()
        + entry.source.len()
        + entry.title.as_deref().map_or(0, str::len)
        + entry
            .results
            .iter()
            .map(|item| {
                item.title.len()
                    + item.authors.iter().map(String::len).sum::<usize>()
                    + item.journal.as_deref().map_or(0, str::len)
                    + item.year.as_deref().map_or(0, str::len)
                    + item.doi.as_deref().map_or(0, str::len)
                    + item.pmid.as_deref().map_or(0, str::len)
                    + item.url.as_deref().map_or(0, str::len)
                    + item.snippet.as_deref().map_or(0, str::len)
            })
            .sum::<usize>()
        + 256
}

pub struct BrowserRuntimeState {
    operation: tokio::sync::Mutex<()>,
    throttle: Mutex<DomainThrottle>,
    cache: Mutex<CacheSlot>,
    search_cache: Mutex<SearchCache>,
    page_load_tx: broadcast::Sender<Url>,
    access: BrowserAccessConfig,
    navigation_scope: Arc<RwLock<Option<NavigationScope>>>,
}

impl BrowserRuntimeState {
    pub fn new() -> Self {
        Self::with_access(BrowserAccessConfig::enforce())
    }

    pub fn from_env() -> Self {
        match BrowserAccessConfig::from_env() {
            Ok(access) => Self::with_access(access),
            Err(error) => {
                eprintln!(
                    "DailyPaper browser access config invalid; enforcing publisher policy: {error}"
                );
                Self::new()
            }
        }
    }

    fn with_access(access: BrowserAccessConfig) -> Self {
        let (page_load_tx, _) = broadcast::channel(32);
        Self {
            operation: tokio::sync::Mutex::new(()),
            throttle: Mutex::new(DomainThrottle::new()),
            cache: Mutex::new(CacheSlot::default()),
            search_cache: Mutex::new(SearchCache::default()),
            page_load_tx,
            access,
            navigation_scope: Arc::new(RwLock::new(None)),
        }
    }
}

impl Default for BrowserRuntimeState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
struct ValidatedBrowserRequest {
    publisher: PublisherId,
    mode: PageMode,
    url: Url,
    policy: &'static PublisherPolicy,
    access: BrowserAccessConfig,
}

impl ValidatedBrowserRequest {
    fn fetch_request(&self) -> ValidatedFetchRequest {
        ValidatedFetchRequest {
            url: self.url.clone(),
            policy: BrowserAccessPolicy::Publisher(self.policy),
            access: self.access.clone(),
        }
    }
}

#[derive(Clone, Debug)]
struct ValidatedFetchRequest {
    url: Url,
    policy: BrowserAccessPolicy,
    access: BrowserAccessConfig,
}

impl ValidatedFetchRequest {
    fn ensure_url_allowed(&self, url: &Url) -> Result<(), BrowserError> {
        self.policy.validate_url(&self.access, url)
    }
}

struct FetchedPage {
    final_url: Url,
    extraction: PageExtraction,
    source: BrowserPageSource,
    fetched_at_unix: u64,
    expires_at_unix: u64,
}

#[derive(Clone, Copy, Debug)]
struct BrowserExtractOptions {
    force_refresh: bool,
    max_pages: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageProbe {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    url: String,
    #[serde(default)]
    ready_state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageSnapshot {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    too_large: bool,
    #[serde(default)]
    html: String,
    #[serde(default)]
    body_text_length: usize,
    #[serde(default)]
    has_password_field: bool,
    #[serde(default)]
    has_captcha_widget: bool,
    #[serde(default)]
    error: Option<String>,
}

struct WindowResetGuard<'a> {
    window: &'a WebviewWindow,
}

impl Drop for WindowResetGuard<'_> {
    fn drop(&mut self) {
        if let Ok(blank) = Url::parse("about:blank") {
            let _ = self.window.navigate(blank);
        }
    }
}

#[tauri::command]
pub fn get_browser_publishers() -> Vec<BrowserPublisherInfo> {
    all_publisher_policies()
        .iter()
        .map(|policy| {
            let (automated_access, policy_reason, alternative) = match &policy.access {
                AutomatedAccess::Allowed => ("allowed", None, None),
                AutomatedAccess::PolicyDenied {
                    reason,
                    alternative,
                } => (
                    "policy_denied",
                    Some((*reason).to_owned()),
                    Some((*alternative).to_owned()),
                ),
            };
            BrowserPublisherInfo {
                id: policy.id.as_str().to_owned(),
                display_name: policy.display_name.to_owned(),
                allowed_hosts: policy
                    .allowed_hosts
                    .iter()
                    .map(|host| (*host).to_owned())
                    .collect(),
                min_interval_ms: duration_millis(policy.min_interval),
                jitter_ms: duration_millis(policy.jitter),
                automated_access: automated_access.to_owned(),
                policy_reason,
                alternative,
            }
        })
        .collect()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn browser_extract_page(
    app: AppHandle,
    storage: State<'_, Storage>,
    state: State<'_, Arc<BrowserRuntimeState>>,
    publisher: String,
    mode: String,
    url: String,
    force_refresh: Option<bool>,
    max_pages: Option<u32>,
) -> Result<BrowserPageResponse, String> {
    let max_pages = resolve_max_pages(max_pages).map_err(|error| error.to_string())?;
    extract_browser_page(
        &app,
        storage.inner(),
        state.inner().as_ref(),
        &publisher,
        &mode,
        &url,
        BrowserExtractOptions {
            force_refresh: force_refresh.unwrap_or(false),
            max_pages,
        },
    )
    .await
    .map_err(|error| error.to_string())
}

/// Tauri WebView implementation of the collector's browser page fetcher.
///
/// The bridge shares the managed [`BrowserRuntimeState`] with the IPC command
/// so serialization, rate limits, cooldowns and the on-disk cache apply across
/// manual probes and scheduled collector runs.
pub struct BrowserPageBridge {
    app: AppHandle,
    storage: Arc<Storage>,
    state: Arc<BrowserRuntimeState>,
}

impl BrowserPageBridge {
    pub fn new(app: AppHandle, storage: Arc<Storage>, state: Arc<BrowserRuntimeState>) -> Self {
        Self {
            app,
            storage,
            state,
        }
    }
}

impl BrowserPageFetcher for BrowserPageBridge {
    fn fetch_page<'a>(
        &'a self,
        request: BrowserPageRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrowserPageResult, String>> + Send + 'a>> {
        Box::pin(async move {
            let max_pages =
                resolve_max_pages(Some(request.max_pages)).map_err(|error| error.to_string())?;
            let response = extract_browser_page(
                &self.app,
                self.storage.as_ref(),
                self.state.as_ref(),
                request.publisher.as_str(),
                request.mode.as_str(),
                &request.url,
                BrowserExtractOptions {
                    force_refresh: request.force_refresh,
                    max_pages,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
            Ok(BrowserPageResult {
                publisher: response.publisher,
                mode: response.mode,
                url: response.url,
                final_url: response.final_url,
                extraction: response.extraction,
            })
        })
    }
}

async fn extract_browser_page(
    app: &AppHandle,
    storage: &Storage,
    state: &BrowserRuntimeState,
    publisher: &str,
    mode: &str,
    url: &str,
    options: BrowserExtractOptions,
) -> Result<BrowserPageResponse, BrowserError> {
    let initial_request = validate_browser_request(publisher, mode, url, &state.access)?;
    let _operation = state.operation.lock().await;
    let cache_path = storage
        .private_file_path(CACHE_RELATIVE_PATH)
        .map_err(|_| BrowserError::Cache("浏览器缓存路径无效".to_owned()))?;
    ensure_cache_loaded(state, &cache_path).await;

    let mut request = initial_request.clone();
    let mut visited = HashSet::new();
    let mut aggregate: Option<PageExtraction> = None;
    let mut source = BrowserPageSource::Cache;
    let mut fetched_at_unix = 0;
    let mut expires_at_unix = u64::MAX;
    let mut page_count = 0u32;

    let final_url = loop {
        visited.insert(request.url.as_str().to_owned());
        let page =
            fetch_single_page(app, state, &cache_path, &request, options.force_refresh).await?;
        visited.insert(page.final_url.as_str().to_owned());
        page_count = page_count.saturating_add(1);
        if page.source == BrowserPageSource::Network {
            source = BrowserPageSource::Network;
        }
        fetched_at_unix = fetched_at_unix.max(page.fetched_at_unix);
        expires_at_unix = expires_at_unix.min(page.expires_at_unix);

        let next_request = match aggregate.as_mut() {
            Some(existing) => {
                existing.merge_list_page(&page.extraction);
                if page_count >= options.max_pages
                    || request.mode != PageMode::List
                    || page_reached_total(existing)
                {
                    None
                } else {
                    next_page_request(&request, existing, &visited)
                }
            }
            None => {
                let next = if page_count >= options.max_pages
                    || request.mode != PageMode::List
                    || page_reached_total(&page.extraction)
                {
                    None
                } else {
                    next_page_request(&request, &page.extraction, &visited)
                };
                aggregate = Some(page.extraction);
                next
            }
        };
        let Some(next) = next_request else {
            break page.final_url;
        };
        request = next;
    };

    let extraction = aggregate.ok_or_else(|| {
        BrowserError::EmptyPage(format!(
            "未提取到 {} 内容：{final_url}",
            initial_request.mode.as_str()
        ))
    })?;
    Ok(BrowserPageResponse {
        publisher: initial_request.publisher,
        mode: initial_request.mode,
        url: initial_request.url.to_string(),
        final_url: final_url.to_string(),
        source,
        fetched_at_unix,
        expires_at_unix,
        extraction,
    })
}

fn resolve_max_pages(max_pages: Option<u32>) -> Result<u32, BrowserError> {
    let max_pages = max_pages.unwrap_or(DEFAULT_MAX_PAGES);
    if (1..=MAX_PAGES_LIMIT).contains(&max_pages) {
        Ok(max_pages)
    } else {
        Err(BrowserError::InvalidConfig(format!(
            "maxPages 必须在 1 到 {MAX_PAGES_LIMIT} 之间"
        )))
    }
}

async fn fetch_single_page(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    cache_path: &Path,
    request: &ValidatedBrowserRequest,
    force_refresh: bool,
) -> Result<FetchedPage, BrowserError> {
    let key = cache_key(request.publisher, request.mode, request.url.as_str());
    let now_unix = current_unix();
    if !force_refresh {
        let cached = {
            let mut slot = lock_cache(state);
            slot.cache.get(&key, now_unix)
        };
        if let Some(cached) = cached.filter(|page| cached_page_is_valid(page, request)) {
            return Ok(FetchedPage {
                final_url: Url::parse(&cached.final_url)?,
                extraction: cached.extraction,
                source: BrowserPageSource::Cache,
                fetched_at_unix: cached.fetched_at_unix,
                expires_at_unix: cached.expires_at_unix,
            });
        }
    }

    let domain = request
        .url
        .host_str()
        .ok_or_else(|| BrowserError::InvalidUrl("URL 缺少主机名".to_owned()))?
        .to_owned();
    let now = Instant::now();
    let cooldown = lock_throttle(state).cooldown_remaining(&domain, now);
    if !cooldown.is_zero() {
        return Err(BrowserError::Cooldown(cooldown.as_secs().max(1)));
    }
    let delay = {
        let mut throttle = lock_throttle(state);
        throttle.reserve(
            &domain,
            request.policy,
            now,
            random_jitter(request.policy.jitter),
        )
    };
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }

    match fetch_network_page(app, state, request).await {
        Ok((final_url, extraction)) => {
            lock_throttle(state).record_success(&domain);
            let fetched_at_unix = current_unix();
            let expires_at_unix =
                fetched_at_unix.saturating_add(request.mode.default_cache_ttl_secs());
            let cached = CachedPage {
                publisher: request.publisher,
                mode: request.mode,
                url: request.url.to_string(),
                final_url: final_url.to_string(),
                fetched_at_unix,
                expires_at_unix,
                extraction: extraction.clone(),
            };
            {
                let mut slot = lock_cache(state);
                slot.cache.insert(cached.clone(), fetched_at_unix);
            }
            persist_cache(state, cache_path).await;
            Ok(FetchedPage {
                final_url,
                extraction,
                source: BrowserPageSource::Network,
                fetched_at_unix,
                expires_at_unix,
            })
        }
        Err(BrowserError::Challenge {
            kind,
            url,
            retry_after_seconds,
        }) => {
            let effective = {
                let mut throttle = lock_throttle(state);
                let now = Instant::now();
                throttle.record_failure(&domain, request.policy, now, FailureKind::Challenge);
                throttle.enforce_cooldown(&domain, now, Duration::from_secs(retry_after_seconds))
            };
            Err(BrowserError::Challenge {
                kind,
                url,
                retry_after_seconds: effective.as_secs().max(1),
            })
        }
        Err(error) => {
            if is_transient_failure(&error) {
                lock_throttle(state).record_failure(
                    &domain,
                    request.policy,
                    Instant::now(),
                    FailureKind::Transient,
                );
            }
            Err(error)
        }
    }
}

fn validate_browser_request(
    publisher: &str,
    mode: &str,
    url: &str,
    access: &BrowserAccessConfig,
) -> Result<ValidatedBrowserRequest, BrowserError> {
    let publisher = PublisherId::parse(publisher)?;
    let mode = PageMode::parse(mode)?;
    let policy = publisher_policy(publisher);
    let mut url =
        Url::parse(url.trim()).map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
    url.set_fragment(None);
    access.ensure_url_access(policy, &url)?;
    Ok(ValidatedBrowserRequest {
        publisher,
        mode,
        url,
        policy,
        access: access.clone(),
    })
}

async fn ensure_cache_loaded(state: &BrowserRuntimeState, path: &Path) {
    let needs_load = lock_cache(state).path.as_deref() != Some(path);
    if !needs_load {
        return;
    }
    let load_path = path.to_path_buf();
    let cache = match tokio::task::spawn_blocking(move || {
        PageCache::load_from_path(&load_path, CacheLimits::default())
    })
    .await
    {
        Ok(Ok(cache)) => cache,
        _ => {
            eprintln!("browser cache load failed; continuing with empty cache");
            PageCache::new(CacheLimits::default())
        }
    };
    let mut slot = lock_cache(state);
    slot.path = Some(path.to_path_buf());
    slot.cache = cache;
}

async fn persist_cache(state: &BrowserRuntimeState, path: &Path) {
    let cache = lock_cache(state).cache.clone();
    let save_path = path.to_path_buf();
    let result = tokio::task::spawn_blocking(move || cache.save_to_path(&save_path)).await;
    if !matches!(result, Ok(Ok(()))) {
        eprintln!("browser cache save failed");
    }
}

fn cached_page_is_valid(cached: &CachedPage, request: &ValidatedBrowserRequest) -> bool {
    cached.publisher == request.publisher
        && cached.mode == request.mode
        && cached.url == request.url.as_str()
        && cached.extraction.has_content_for(request.mode)
        && Url::parse(&cached.final_url).is_ok_and(|url| {
            request
                .access
                .ensure_url_access(request.policy, &url)
                .is_ok()
        })
        && cached
            .extraction
            .next_page_url
            .as_deref()
            .is_none_or(|raw| {
                Url::parse(raw).is_ok_and(|url| {
                    request
                        .access
                        .ensure_url_access(request.policy, &url)
                        .is_ok()
                })
            })
}

fn next_page_request(
    current: &ValidatedBrowserRequest,
    extraction: &PageExtraction,
    visited: &HashSet<String>,
) -> Option<ValidatedBrowserRequest> {
    let mut url = Url::parse(extraction.next_page_url.as_deref()?).ok()?;
    url.set_fragment(None);
    current
        .access
        .ensure_url_access(current.policy, &url)
        .ok()?;
    if visited.contains(url.as_str()) {
        return None;
    }
    Some(ValidatedBrowserRequest {
        publisher: current.publisher,
        mode: current.mode,
        url,
        policy: current.policy,
        access: current.access.clone(),
    })
}

fn page_reached_total(extraction: &PageExtraction) -> bool {
    extraction
        .total_items
        .is_some_and(|total| total > 0 && extraction.articles.len() as u64 >= total)
}

async fn fetch_network_page(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    request: &ValidatedBrowserRequest,
) -> Result<(Url, PageExtraction), BrowserError> {
    let fetch_request = request.fetch_request();
    let mut load_rx = state.page_load_tx.subscribe();
    set_navigation_scope(state, &fetch_request);
    let window = acquire_collector_window(app, state, &fetch_request).await?;
    let _reset = WindowResetGuard { window: &window };

    if let Err(error) = wait_for_page_load(&window, &mut load_rx, &fetch_request).await {
        if should_recreate_window(&error) {
            let _ = window.destroy();
        }
        return Err(error);
    }

    tokio::time::sleep(SETTLE_DELAY).await;
    let result = capture_and_extract(&window, request).await;
    if let Err(error) = &result
        && should_recreate_window(error)
    {
        let _ = window.destroy();
    }
    result
}

async fn acquire_collector_window(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    request: &ValidatedFetchRequest,
) -> Result<WebviewWindow, BrowserError> {
    if let Some(existing) = app.get_webview_window(BROWSER_WINDOW_LABEL) {
        if reset_window_to_blank(&existing).await && existing.navigate(request.url.clone()).is_ok()
        {
            return Ok(existing);
        }
        let _ = existing.destroy();
    }
    build_collector_window(app, state, request)
}

async fn reset_window_to_blank(window: &WebviewWindow) -> bool {
    let Ok(blank) = Url::parse("about:blank") else {
        return false;
    };
    if window.url().is_ok_and(|url| url == blank) {
        return true;
    }
    if window.navigate(blank.clone()).is_err() {
        return false;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        if window.url().is_ok_and(|url| url == blank) {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn build_collector_window(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    request: &ValidatedFetchRequest,
) -> Result<WebviewWindow, BrowserError> {
    let nav_scope = Arc::clone(&state.navigation_scope);
    let page_tx = state.page_load_tx.clone();
    WebviewWindowBuilder::new(
        app,
        BROWSER_WINDOW_LABEL,
        WebviewUrl::External(request.url.clone()),
    )
    .title("DailyPaper Publisher Collector")
    .inner_size(1280.0, 900.0)
    .visible(false)
    .focused(false)
    .decorations(false)
    .resizable(false)
    .skip_taskbar(true)
    .incognito(true)
    .devtools(false)
    .on_navigation(move |url| {
        nav_scope
            .read()
            .ok()
            .is_some_and(|scope| allows_navigation(scope.as_ref(), url))
    })
    .on_new_window(|_, _| NewWindowResponse::Deny)
    .on_download(|_, _| false)
    .on_permission_request(|_, _| PermissionResponse::Deny)
    .on_page_load(move |_window, payload| {
        if payload.event() == PageLoadEvent::Finished {
            let _ = page_tx.send(payload.url().clone());
        }
    })
    .build()
    .map_err(|error| BrowserError::Window(error.to_string()))
}

fn set_navigation_scope(state: &BrowserRuntimeState, request: &ValidatedFetchRequest) {
    *state
        .navigation_scope
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(NavigationScope {
        policy: request.policy.clone(),
        access: request.access.clone(),
    });
}

fn allows_navigation(scope: Option<&NavigationScope>, url: &Url) -> bool {
    url.as_str() == "about:blank"
        || scope.is_some_and(|scope| scope.policy.validate_url(&scope.access, url).is_ok())
}

async fn wait_for_page_load(
    window: &WebviewWindow,
    rx: &mut broadcast::Receiver<Url>,
    request: &ValidatedFetchRequest,
) -> Result<Url, BrowserError> {
    let started = tokio::time::Instant::now();
    let deadline = started + PAGE_LOAD_TIMEOUT;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(BrowserError::LoadTimeout(request.url.to_string()));
        }
        let wait = (deadline - now).min(PROBE_INTERVAL);
        tokio::select! {
            signal = rx.recv() => match signal {
                Ok(url) => {
                    if url.as_str() == "about:blank" {
                        continue;
                    }
                    request.ensure_url_allowed(&url)?;
                    return Ok(url);
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => {
                    return Err(BrowserError::Window("页面加载事件通道已关闭".to_owned()));
                }
            },
            _ = tokio::time::sleep(wait) => {
                if tokio::time::Instant::now().duration_since(started) < PROBE_INTERVAL {
                    continue;
                }
                let Ok(probe) =
                    eval_json::<PageProbe>(window, PROBE_SCRIPT, Duration::from_secs(3)).await
                else {
                    continue;
                };
                if !probe.ok
                    || !probe.ready_state.eq_ignore_ascii_case("complete")
                    || probe.url.is_empty()
                    || probe.url == "about:blank"
                {
                    continue;
                }
                let Ok(url) = Url::parse(&probe.url) else {
                    continue;
                };
                request.ensure_url_allowed(&url)?;
                return Ok(url);
            }
        }
    }
}

async fn capture_and_extract(
    window: &WebviewWindow,
    request: &ValidatedBrowserRequest,
) -> Result<(Url, PageExtraction), BrowserError> {
    let fetch_request = request.fetch_request();
    let deadline = tokio::time::Instant::now() + RENDER_WAIT;
    let mut last_html = String::new();
    let mut have_extracted = false;

    loop {
        let snapshot = capture_page_snapshot(window, &fetch_request).await?;
        let final_url = Url::parse(&snapshot.url)
            .map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
        fetch_request.ensure_url_allowed(&final_url)?;

        if snapshot.too_large || snapshot.html.len() > MAX_HTML_BYTES {
            return Err(BrowserError::Extract(format!(
                "页面 HTML 超过大小上限（{MAX_HTML_BYTES} 字节）"
            )));
        }

        if !have_extracted || snapshot.html != last_html {
            let extraction = extract_html(
                request.publisher,
                request.mode,
                final_url.to_string(),
                snapshot.html.clone(),
                request.access.clone(),
            )
            .await?;
            let has_content = extraction.has_content_for(request.mode);
            let title = if snapshot.title.is_empty() {
                extraction.title.as_deref().unwrap_or("")
            } else {
                snapshot.title.as_str()
            };
            if let Some(detection) = detect_challenge(&ChallengeInput {
                final_url: &snapshot.url,
                title,
                html: &snapshot.html,
                has_password_field: snapshot.has_password_field,
                has_captcha_widget: snapshot.has_captcha_widget,
                has_content,
            }) {
                return Err(BrowserError::Challenge {
                    kind: detection.kind,
                    url: snapshot.url,
                    retry_after_seconds: detection.retry_after_seconds,
                });
            }
            if has_content {
                return Ok((final_url, extraction));
            }
            last_html = snapshot.html;
            have_extracted = true;
        }

        if tokio::time::Instant::now() >= deadline {
            return Err(BrowserError::EmptyPage(format!(
                "未提取到 {} 内容：{final_url}",
                request.mode.as_str()
            )));
        }
        tokio::time::sleep(RENDER_POLL_INTERVAL).await;
    }
}

async fn capture_page_snapshot(
    window: &WebviewWindow,
    request: &ValidatedFetchRequest,
) -> Result<PageSnapshot, BrowserError> {
    let snapshot = eval_json::<PageSnapshot>(window, SNAPSHOT_SCRIPT, EVAL_TIMEOUT).await?;
    if !snapshot.ok {
        return Err(BrowserError::Extract(
            snapshot
                .error
                .unwrap_or_else(|| "页面脚本执行失败".to_owned()),
        ));
    }
    if snapshot.url.is_empty() || snapshot.url == "about:blank" {
        return Err(BrowserError::EmptyPage("页面停留在空白页".to_owned()));
    }
    let url =
        Url::parse(&snapshot.url).map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
    request.ensure_url_allowed(&url)?;
    if snapshot.too_large || snapshot.html.len() > MAX_HTML_BYTES {
        return Err(BrowserError::Extract(format!(
            "页面 HTML 超过大小上限（{MAX_HTML_BYTES} 字节）"
        )));
    }
    Ok(snapshot)
}

async fn extract_html(
    publisher: PublisherId,
    mode: PageMode,
    final_url: String,
    html: String,
    access: BrowserAccessConfig,
) -> Result<PageExtraction, BrowserError> {
    let url_for_timeout = final_url.clone();
    let joined = tokio::time::timeout(
        EXTRACT_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            extract_page_with_access(publisher, mode, &final_url, &html, &access)
        }),
    )
    .await
    .map_err(|_| BrowserError::ExtractTimeout(url_for_timeout))?;
    joined.map_err(|error| BrowserError::Extract(format!("HTML 解析任务失败：{error}")))?
}

fn normalized_url_key(url: &Url) -> String {
    let mut normalized = url.clone();
    normalized.set_fragment(None);
    normalized.to_string()
}

fn normalized_url_host(url: &Url) -> Result<String, BrowserError> {
    let host = url
        .host_str()
        .ok_or_else(|| BrowserError::InvalidUrl("URL 缺少主机名".to_owned()))?;
    Ok(host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase())
}

fn map_search_result(item: SearchResultItem) -> LiteratureSearchItem {
    LiteratureSearchItem {
        title: item.title,
        authors: item.authors,
        journal: item.journal,
        year: item.year,
        doi: item.doi,
        pmid: item.pmid,
        url: item.url,
        snippet: item.snippet,
    }
}

fn resolve_search_query_request(
    source: SearchSource,
    query: &str,
    access: &BrowserAccessConfig,
) -> Result<ValidatedFetchRequest, BrowserError> {
    let url = build_search_url(source, query, MAX_SEARCH_RESULTS)?;
    validate_search_url(source, &url)?;
    Ok(ValidatedFetchRequest {
        url,
        policy: BrowserAccessPolicy::Search(search_policy(source)),
        access: access.clone(),
    })
}

fn resolve_literature_url_request(
    raw_url: &str,
    access: &BrowserAccessConfig,
) -> Result<ValidatedFetchRequest, BrowserError> {
    let mut url =
        Url::parse(raw_url.trim()).map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
    url.set_fragment(None);
    validate_public_http_url(&url)?;
    if let Some(source) = search_source_for_url(&url) {
        validate_search_url(source, &url)?;
        return Ok(ValidatedFetchRequest {
            url,
            policy: BrowserAccessPolicy::Search(search_policy(source)),
            access: access.clone(),
        });
    }
    if let Some(publisher) = publisher_for_url(&url) {
        let policy = publisher_policy(publisher);
        access.ensure_url_access(policy, &url)?;
        return Ok(ValidatedFetchRequest {
            url,
            policy: BrowserAccessPolicy::Publisher(policy),
            access: access.clone(),
        });
    }
    let host = normalized_url_host(&url)?;
    if access.allows_override_for_host(&host) {
        return Ok(ValidatedFetchRequest {
            url,
            policy: BrowserAccessPolicy::AuthorizedHost { host },
            access: access.clone(),
        });
    }
    Err(BrowserError::HostNotAllowed {
        publisher: "文献搜索",
        host,
    })
}

fn cached_search_entry_is_allowed(
    entry: &SearchCacheEntry,
    request: &ValidatedFetchRequest,
) -> bool {
    Url::parse(&entry.final_url).is_ok_and(|url| request.ensure_url_allowed(&url).is_ok())
}

async fn extract_search_html(
    source: SearchSource,
    final_url: String,
    html: String,
    limit: usize,
) -> Result<SearchExtraction, BrowserError> {
    let url_for_timeout = final_url.clone();
    let joined = tokio::time::timeout(
        EXTRACT_TIMEOUT,
        tokio::task::spawn_blocking(move || extract_search_page(source, &final_url, &html, limit)),
    )
    .await
    .map_err(|_| BrowserError::ExtractTimeout(url_for_timeout))?;
    joined.map_err(|error| BrowserError::Extract(format!("搜索 HTML 解析任务失败：{error}")))?
}

async fn fetch_with_throttle<T, Fut>(
    state: &BrowserRuntimeState,
    request: &ValidatedFetchRequest,
    fetch: Fut,
) -> Result<T, BrowserError>
where
    Fut: Future<Output = Result<T, BrowserError>>,
{
    let domain = request
        .url
        .host_str()
        .ok_or_else(|| BrowserError::InvalidUrl("URL 缺少主机名".to_owned()))?
        .to_owned();
    let now = Instant::now();
    let cooldown = lock_throttle(state).cooldown_remaining(&domain, now);
    if !cooldown.is_zero() {
        return Err(BrowserError::Cooldown(cooldown.as_secs().max(1)));
    }
    let delay = {
        let mut throttle = lock_throttle(state);
        request.policy.reserve(&mut throttle, &domain, now)
    };
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }

    match fetch.await {
        Ok(value) => {
            lock_throttle(state).record_success(&domain);
            Ok(value)
        }
        Err(BrowserError::Challenge {
            kind,
            url,
            retry_after_seconds,
        }) => {
            let effective = {
                let mut throttle = lock_throttle(state);
                let now = Instant::now();
                request
                    .policy
                    .record_failure(&mut throttle, &domain, now, FailureKind::Challenge);
                throttle.enforce_cooldown(&domain, now, Duration::from_secs(retry_after_seconds))
            };
            Err(BrowserError::Challenge {
                kind,
                url,
                retry_after_seconds: effective.as_secs().max(1),
            })
        }
        Err(error) => {
            if is_transient_failure(&error) {
                request.policy.record_failure(
                    &mut lock_throttle(state),
                    &domain,
                    Instant::now(),
                    FailureKind::Transient,
                );
            }
            Err(error)
        }
    }
}

async fn fetch_search_query(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    source: SearchSource,
    query: &str,
    limit: usize,
) -> Result<SearchCacheEntry, BrowserError> {
    let requested_limit = limit.clamp(1, MAX_SEARCH_RESULTS);
    let request = resolve_search_query_request(source, query, &state.access)?;
    let cache_key = normalized_url_key(&request.url);
    let _operation = state.operation.lock().await;
    let now_unix = current_unix();
    if let Some(mut cached) = lock_search_cache(state).get(&cache_key, now_unix)
        && cached_search_entry_is_allowed(&cached, &request)
    {
        cached.results.truncate(requested_limit);
        return Ok(cached);
    }

    let mut entry = fetch_with_throttle(
        state,
        &request,
        fetch_search_network(app, state, &request, source, MAX_SEARCH_RESULTS),
    )
    .await?;
    lock_search_cache(state).insert(cache_key, entry.clone());
    entry.results.truncate(requested_limit);
    Ok(entry)
}

async fn fetch_search_network(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    request: &ValidatedFetchRequest,
    source: SearchSource,
    limit: usize,
) -> Result<SearchCacheEntry, BrowserError> {
    let mut load_rx = state.page_load_tx.subscribe();
    set_navigation_scope(state, request);
    let window = acquire_collector_window(app, state, request).await?;
    let _reset = WindowResetGuard { window: &window };

    if let Err(error) = wait_for_page_load(&window, &mut load_rx, request).await {
        if should_recreate_window(&error) {
            let _ = window.destroy();
        }
        return Err(error);
    }

    tokio::time::sleep(SETTLE_DELAY).await;
    let result = capture_search_result(&window, request, source, limit).await;
    if let Err(error) = &result
        && should_recreate_window(error)
    {
        let _ = window.destroy();
    }
    result
}

async fn capture_search_result(
    window: &WebviewWindow,
    request: &ValidatedFetchRequest,
    source: SearchSource,
    limit: usize,
) -> Result<SearchCacheEntry, BrowserError> {
    let deadline = tokio::time::Instant::now() + RENDER_WAIT;
    let mut last_html = String::new();

    loop {
        let snapshot = capture_page_snapshot(window, request).await?;
        let final_url = Url::parse(&snapshot.url)
            .map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
        request.ensure_url_allowed(&final_url)?;
        let title = snapshot.title.trim().to_owned();

        if snapshot.html != last_html {
            let extraction =
                extract_search_html(source, final_url.to_string(), snapshot.html.clone(), limit)
                    .await?;
            let has_content = extraction.recognized;
            if let Some(detection) = detect_challenge(&ChallengeInput {
                final_url: &snapshot.url,
                title: &title,
                html: &snapshot.html,
                has_password_field: snapshot.has_password_field,
                has_captcha_widget: snapshot.has_captcha_widget,
                has_content,
            }) {
                return Err(BrowserError::Challenge {
                    kind: detection.kind,
                    url: snapshot.url,
                    retry_after_seconds: detection.retry_after_seconds,
                });
            }
            if has_content {
                let fetched_at_unix = current_unix();
                return Ok(SearchCacheEntry {
                    source: source.as_str().to_owned(),
                    final_url: final_url.to_string(),
                    title: (!title.is_empty()).then_some(title),
                    total: extraction.total_items,
                    results: extraction
                        .results
                        .into_iter()
                        .map(map_search_result)
                        .collect(),
                    html: snapshot.html,
                    fetched_at_unix,
                    expires_at_unix: fetched_at_unix.saturating_add(SEARCH_CACHE_TTL_SECS),
                });
            }
            last_html = snapshot.html;
        }

        if tokio::time::Instant::now() >= deadline {
            return Err(BrowserError::EmptyPage(format!(
                "未提取到 {} 搜索结果：{final_url}",
                source.as_str()
            )));
        }
        tokio::time::sleep(RENDER_POLL_INTERVAL).await;
    }
}

async fn fetch_rendered_url(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    raw_url: &str,
) -> Result<SearchCacheEntry, BrowserError> {
    let request = resolve_literature_url_request(raw_url, &state.access)?;
    let cache_key = normalized_url_key(&request.url);
    let _operation = state.operation.lock().await;
    let now_unix = current_unix();
    if let Some(cached) = lock_search_cache(state).get(&cache_key, now_unix)
        && cached_search_entry_is_allowed(&cached, &request)
    {
        return Ok(cached);
    }

    let entry = fetch_with_throttle(
        state,
        &request,
        fetch_rendered_url_network(app, state, &request),
    )
    .await?;
    lock_search_cache(state).insert(cache_key, entry.clone());
    Ok(entry)
}

async fn fetch_rendered_url_network(
    app: &AppHandle,
    state: &BrowserRuntimeState,
    request: &ValidatedFetchRequest,
) -> Result<SearchCacheEntry, BrowserError> {
    let mut load_rx = state.page_load_tx.subscribe();
    set_navigation_scope(state, request);
    let window = acquire_collector_window(app, state, request).await?;
    let _reset = WindowResetGuard { window: &window };

    if let Err(error) = wait_for_page_load(&window, &mut load_rx, request).await {
        if should_recreate_window(&error) {
            let _ = window.destroy();
        }
        return Err(error);
    }

    tokio::time::sleep(SETTLE_DELAY).await;
    let result = capture_rendered_url(&window, request).await;
    if let Err(error) = &result
        && should_recreate_window(error)
    {
        let _ = window.destroy();
    }
    result
}

async fn capture_rendered_url(
    window: &WebviewWindow,
    request: &ValidatedFetchRequest,
) -> Result<SearchCacheEntry, BrowserError> {
    let deadline = tokio::time::Instant::now() + RENDER_WAIT;
    let mut last_html = String::new();
    let mut last_extraction: Option<SearchExtraction> = None;
    let mut last_has_content = false;

    loop {
        let snapshot = capture_page_snapshot(window, request).await?;
        let final_url = Url::parse(&snapshot.url)
            .map_err(|error| BrowserError::InvalidUrl(error.to_string()))?;
        request.ensure_url_allowed(&final_url)?;
        let title = snapshot.title.trim().to_owned();

        if snapshot.html != last_html {
            let source = search_source_for_url(&final_url);
            last_extraction = match source {
                Some(source) => extract_search_html(
                    source,
                    final_url.to_string(),
                    snapshot.html.clone(),
                    MAX_SEARCH_RESULTS,
                )
                .await
                .ok(),
                None => None,
            };
            last_has_content = last_extraction.as_ref().is_some_and(|item| item.recognized)
                || snapshot.body_text_length >= MIN_URL_CONTENT_TEXT_CHARS;
            if let Some(detection) = detect_challenge(&ChallengeInput {
                final_url: &snapshot.url,
                title: &title,
                html: &snapshot.html,
                has_password_field: snapshot.has_password_field,
                has_captcha_widget: snapshot.has_captcha_widget,
                has_content: last_has_content,
            }) {
                return Err(BrowserError::Challenge {
                    kind: detection.kind,
                    url: snapshot.url,
                    retry_after_seconds: detection.retry_after_seconds,
                });
            }
            last_html = snapshot.html.clone();
        }

        let timed_out = tokio::time::Instant::now() >= deadline;
        if !snapshot.html.trim().is_empty() && (last_has_content || timed_out) {
            let source = search_source_for_url(&final_url)
                .map(SearchSource::as_str)
                .unwrap_or("url");
            let (total, results) = last_extraction
                .map(|extraction| {
                    (
                        extraction.total_items,
                        extraction
                            .results
                            .into_iter()
                            .map(map_search_result)
                            .collect(),
                    )
                })
                .unwrap_or((None, Vec::new()));
            let fetched_at_unix = current_unix();
            return Ok(SearchCacheEntry {
                source: source.to_owned(),
                final_url: final_url.to_string(),
                title: (!title.is_empty()).then_some(title),
                total,
                results,
                html: snapshot.html,
                fetched_at_unix,
                expires_at_unix: fetched_at_unix.saturating_add(SEARCH_CACHE_TTL_SECS),
            });
        }

        if timed_out {
            return Err(BrowserError::EmptyPage(format!(
                "未获得渲染后的页面：{final_url}"
            )));
        }
        tokio::time::sleep(RENDER_POLL_INTERVAL).await;
    }
}

pub struct BrowserLiteratureSearch {
    app: AppHandle,
    state: Arc<BrowserRuntimeState>,
}

impl BrowserLiteratureSearch {
    pub fn new(app: AppHandle, state: Arc<BrowserRuntimeState>) -> Self {
        Self { app, state }
    }
}

impl LiteratureSearch for BrowserLiteratureSearch {
    fn search<'a>(
        &'a self,
        request: LiteratureSearchRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LiteratureSearchResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            match request {
                LiteratureSearchRequest::Query {
                    query,
                    source,
                    limit,
                } => {
                    let source = match source {
                        LiteratureSearchSource::PubMed => SearchSource::PubMed,
                        LiteratureSearchSource::CrossRef => SearchSource::CrossRef,
                        LiteratureSearchSource::Nature => SearchSource::Nature,
                    };
                    let entry = fetch_search_query(&self.app, &self.state, source, &query, limit)
                        .await
                        .map_err(|error| error.to_string())?;
                    Ok(entry.into_response(false))
                }
                LiteratureSearchRequest::Url { url } => {
                    let entry = fetch_rendered_url(&self.app, &self.state, &url)
                        .await
                        .map_err(|error| error.to_string())?;
                    Ok(entry.into_response(true))
                }
            }
        })
    }
}

async fn eval_json<T: DeserializeOwned>(
    window: &WebviewWindow,
    script: &str,
    timeout: Duration,
) -> Result<T, BrowserError> {
    let (tx, rx) = oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(tx)));
    window
        .eval_with_callback(script.to_owned(), move |raw| {
            let mut guard = sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(tx) = guard.take() {
                let _ = tx.send(raw);
            }
        })
        .map_err(|error| BrowserError::Window(error.to_string()))?;
    let raw = tokio::time::timeout(timeout, rx)
        .await
        .map_err(|_| BrowserError::ExtractTimeout("WebView 脚本执行超时".to_owned()))?
        .map_err(|_| BrowserError::Extract("WebView 脚本回调已关闭".to_owned()))?;
    parse_eval_value(&raw)
}

fn parse_eval_value<T: DeserializeOwned>(raw: &str) -> Result<T, BrowserError> {
    let value = serde_json::from_str::<JsonValue>(raw)
        .map_err(|error| BrowserError::Extract(format!("无法解析 WebView 返回数据：{error}")))?;
    let value = match value {
        JsonValue::String(encoded) => {
            serde_json::from_str::<JsonValue>(&encoded).map_err(|error| {
                BrowserError::Extract(format!("无法解析 WebView 返回的 JSON 字符串：{error}"))
            })?
        }
        other => other,
    };
    serde_json::from_value(value)
        .map_err(|error| BrowserError::Extract(format!("WebView 返回数据结构无效：{error}")))
}

fn should_recreate_window(error: &BrowserError) -> bool {
    matches!(
        error,
        BrowserError::LoadTimeout(_) | BrowserError::ExtractTimeout(_) | BrowserError::Window(_)
    )
}

fn is_transient_failure(error: &BrowserError) -> bool {
    matches!(
        error,
        BrowserError::LoadTimeout(_)
            | BrowserError::ExtractTimeout(_)
            | BrowserError::Extract(_)
            | BrowserError::EmptyPage(_)
            | BrowserError::Window(_)
    )
}

fn lock_throttle(state: &BrowserRuntimeState) -> std::sync::MutexGuard<'_, DomainThrottle> {
    state
        .throttle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock_cache(state: &BrowserRuntimeState) -> std::sync::MutexGuard<'_, CacheSlot> {
    state
        .cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock_search_cache(state: &BrowserRuntimeState) -> std::sync::MutexGuard<'_, SearchCache> {
    state
        .search_cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn duration_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn current_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dailypaper_browser::{ArticleMetadata, RobotsMode};

    fn cache_entry(final_url: &str, fetched_at: u64, expires_at: u64) -> SearchCacheEntry {
        SearchCacheEntry {
            source: "pubmed".to_owned(),
            final_url: final_url.to_owned(),
            title: None,
            total: None,
            results: Vec::new(),
            html: format!("<html>{final_url}</html>"),
            fetched_at_unix: fetched_at,
            expires_at_unix: expires_at,
        }
    }

    #[test]
    fn literature_search_query_requests_use_official_sources() {
        let enforce = BrowserAccessConfig::enforce();
        for (source, host, path, query_key) in [
            (SearchSource::PubMed, "pubmed.ncbi.nlm.nih.gov", "/", "term"),
            (
                SearchSource::CrossRef,
                "search.crossref.org",
                "/search/works",
                "q",
            ),
            (SearchSource::Nature, "www.nature.com", "/search", "q"),
        ] {
            let request =
                resolve_search_query_request(source, "CRISPR delivery", &enforce).unwrap();
            assert_eq!(request.url.host_str(), Some(host));
            assert_eq!(request.url.path(), path);
            assert_eq!(request.url.fragment(), None);
            assert_eq!(
                request
                    .url
                    .query_pairs()
                    .find(|(key, _)| key == query_key)
                    .unwrap()
                    .1,
                "CRISPR delivery"
            );
            assert!(matches!(
                request.policy,
                BrowserAccessPolicy::Search(policy) if policy.source == source
            ));
            assert!(request.ensure_url_allowed(&request.url).is_ok());
        }
        assert!(matches!(
            resolve_search_query_request(SearchSource::PubMed, "   ", &enforce),
            Err(BrowserError::InvalidConfig(_))
        ));
    }

    #[test]
    fn literature_url_requests_apply_search_publisher_and_authorized_host_policies() {
        let enforce = BrowserAccessConfig::enforce();

        let nature_search = resolve_literature_url_request(
            "https://www.nature.com/search?q=CRISPR#results",
            &enforce,
        )
        .unwrap();
        assert_eq!(nature_search.url.fragment(), None);
        assert!(matches!(
            nature_search.policy,
            BrowserAccessPolicy::Search(policy) if policy.source == SearchSource::Nature
        ));

        for raw_url in [
            "https://link.springer.com/article/10.1007/s00000-000-0000-0",
            "https://www.nature.com/articles/s41586-024-00000-0",
        ] {
            let request = resolve_literature_url_request(raw_url, &enforce).unwrap();
            assert!(matches!(
                request.policy,
                BrowserAccessPolicy::Publisher(policy)
                    if policy.id == PublisherId::SpringerNature
            ));
            assert!(request.ensure_url_allowed(&request.url).is_ok());
        }

        let science_direct = resolve_literature_url_request(
            "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
            &enforce,
        );
        assert!(matches!(
            science_direct,
            Err(BrowserError::PolicyDenied { .. })
        ));

        let off = BrowserAccessConfig::from_values(
            Some("off"),
            Some("www.sciencedirect.com, example.org"),
        )
        .unwrap();
        let authorized_science_direct = resolve_literature_url_request(
            "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
            &off,
        )
        .unwrap();
        assert!(matches!(
            authorized_science_direct.policy,
            BrowserAccessPolicy::Publisher(policy) if policy.id == PublisherId::Elsevier
        ));

        assert!(matches!(
            resolve_literature_url_request("https://example.org/article", &enforce),
            Err(BrowserError::HostNotAllowed { .. })
        ));
        let authorized =
            resolve_literature_url_request("https://example.org/article", &off).unwrap();
        assert!(matches!(
            authorized.policy,
            BrowserAccessPolicy::AuthorizedHost { ref host } if host == "example.org"
        ));
        assert!(authorized.ensure_url_allowed(&authorized.url).is_ok());
        assert!(matches!(
            resolve_literature_url_request("https://unlisted.example/article", &off),
            Err(BrowserError::HostNotAllowed { .. })
        ));

        assert!(matches!(
            resolve_literature_url_request("file:///etc/passwd", &enforce),
            Err(BrowserError::UnsupportedScheme(_))
        ));
        assert!(matches!(
            resolve_literature_url_request("https://user:pass@example.org/", &enforce),
            Err(BrowserError::InvalidUrl(_))
        ));
        assert!(matches!(
            resolve_literature_url_request("https://example.org:8443/", &enforce),
            Err(BrowserError::InvalidUrl(_))
        ));
    }

    #[test]
    fn normalized_url_cache_keys_drop_fragments() {
        let url = Url::parse("https://www.nature.com/search?q=CRISPR#results").unwrap();
        assert_eq!(
            normalized_url_key(&url),
            "https://www.nature.com/search?q=CRISPR"
        );
    }

    #[test]
    fn search_cache_expires_entries_and_evicts_the_oldest() {
        let mut cache = SearchCache::default();
        cache.insert(
            "expired".to_owned(),
            cache_entry("https://expired.example/", 1, 10),
        );
        assert!(cache.get("expired", 9).is_some());
        assert!(cache.get("expired", 10).is_none());
        assert_eq!(cache.total_bytes, 0);

        for index in 0..SEARCH_CACHE_MAX_ENTRIES {
            cache.insert(
                format!("k{index}"),
                cache_entry(
                    &format!("https://example.org/{index}"),
                    index as u64,
                    u64::MAX,
                ),
            );
        }
        cache.insert(
            "k-new".to_owned(),
            cache_entry("https://example.org/new", 1_000, u64::MAX),
        );
        assert_eq!(cache.entries.len(), SEARCH_CACHE_MAX_ENTRIES);
        assert!(!cache.entries.contains_key("k0"));
        assert!(cache.entries.contains_key("k1"));
        assert!(cache.entries.contains_key("k-new"));
    }

    #[test]
    fn validates_requests_and_enforces_publisher_policy() {
        let enforce = BrowserAccessConfig::enforce();
        let request = validate_browser_request(
            "mdpi",
            "article",
            "https://www.mdpi.com/2073-4425/18/1/48#section",
            &enforce,
        )
        .unwrap();
        assert_eq!(request.publisher, PublisherId::Mdpi);
        assert_eq!(request.mode, PageMode::Article);
        assert_eq!(
            request.url.as_str(),
            "https://www.mdpi.com/2073-4425/18/1/48"
        );

        assert!(matches!(
            validate_browser_request("mdpi", "invalid", "https://www.mdpi.com/", &enforce),
            Err(BrowserError::InvalidMode(_))
        ));
        assert!(matches!(
            validate_browser_request("mdpi", "list", "https://evil.example/", &enforce),
            Err(BrowserError::HostNotAllowed { .. })
        ));
        assert!(matches!(
            validate_browser_request(
                "sciencedirect",
                "article",
                "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
                &enforce
            ),
            Err(BrowserError::PolicyDenied { .. })
        ));
    }

    #[test]
    fn robots_override_requires_configured_authorized_host() {
        let denied_url = "https://www.sciencedirect.com/science/article/pii/S0000000000000001";

        let off =
            BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com")).unwrap();
        let request =
            validate_browser_request("sciencedirect", "article", denied_url, &off).unwrap();
        assert_eq!(request.policy.id, PublisherId::Elsevier);
        assert!(
            request
                .access
                .ensure_url_access(request.policy, &request.url)
                .is_ok()
        );

        let sibling =
            Url::parse("https://sciencedirect.com/science/article/pii/S0000000000000001").unwrap();
        assert!(matches!(
            request.access.ensure_url_access(request.policy, &sibling),
            Err(BrowserError::PolicyDenied { .. })
        ));

        let off_without_hosts = BrowserAccessConfig::from_values(Some("off"), None).unwrap();
        assert!(matches!(
            validate_browser_request("sciencedirect", "article", denied_url, &off_without_hosts),
            Err(BrowserError::PolicyDenied { .. })
        ));
    }

    #[test]
    fn navigation_scope_uses_effective_policy_and_host_whitelist() {
        let blank = Url::parse("about:blank").unwrap();
        let allowed =
            Url::parse("https://www.sciencedirect.com/science/article/pii/S0000000000000001")
                .unwrap();
        let sibling =
            Url::parse("https://sciencedirect.com/science/article/pii/S0000000000000001").unwrap();

        assert!(allows_navigation(None, &blank));
        assert!(!allows_navigation(None, &allowed));

        let enforced = NavigationScope {
            policy: BrowserAccessPolicy::Publisher(publisher_policy(PublisherId::Elsevier)),
            access: BrowserAccessConfig::enforce(),
        };
        assert!(!allows_navigation(Some(&enforced), &allowed));

        let authorized = NavigationScope {
            policy: BrowserAccessPolicy::Publisher(publisher_policy(PublisherId::Elsevier)),
            access: BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com"))
                .unwrap(),
        };
        assert!(allows_navigation(Some(&authorized), &allowed));
        assert!(!allows_navigation(Some(&authorized), &sibling));
        assert!(allows_navigation(Some(&authorized), &blank));
    }

    #[test]
    fn cached_pages_are_checked_against_effective_policy() {
        let off =
            BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com")).unwrap();
        let request = validate_browser_request(
            "sciencedirect",
            "article",
            "https://www.sciencedirect.com/science/article/pii/S0000000000000001",
            &off,
        )
        .unwrap();
        let extraction = extract_page_with_access(
            request.publisher,
            request.mode,
            request.url.as_str(),
            r#"<meta name="citation_title" content="Cached paper">"#,
            &off,
        )
        .unwrap();
        let mut cached = CachedPage {
            publisher: request.publisher,
            mode: request.mode,
            url: request.url.to_string(),
            final_url: request.url.to_string(),
            fetched_at_unix: 1,
            expires_at_unix: u64::MAX,
            extraction,
        };
        assert!(cached_page_is_valid(&cached, &request));

        cached.extraction.next_page_url =
            Some("https://www.sciencedirect.com/browse?page=2".to_owned());
        assert!(cached_page_is_valid(&cached, &request));

        cached.extraction.next_page_url =
            Some("https://sciencedirect.com/browse?page=2".to_owned());
        assert!(!cached_page_is_valid(&cached, &request));

        cached.extraction.next_page_url = Some("https://evil.example/browse?page=2".to_owned());
        assert!(!cached_page_is_valid(&cached, &request));
        cached.extraction.next_page_url = None;

        cached.final_url =
            "https://sciencedirect.com/science/article/pii/S0000000000000001".to_owned();
        assert!(!cached_page_is_valid(&cached, &request));
    }

    #[test]
    fn max_pages_is_bounded_to_safe_range() {
        assert_eq!(resolve_max_pages(None).unwrap(), 1);
        assert_eq!(resolve_max_pages(Some(1)).unwrap(), 1);
        assert_eq!(resolve_max_pages(Some(20)).unwrap(), 20);
        assert!(matches!(
            resolve_max_pages(Some(0)),
            Err(BrowserError::InvalidConfig(_))
        ));
        assert!(matches!(
            resolve_max_pages(Some(21)),
            Err(BrowserError::InvalidConfig(_))
        ));
    }

    #[test]
    fn list_pagination_stops_once_reported_total_is_reached() {
        let mut extraction = PageExtraction::default();
        assert!(!page_reached_total(&extraction));

        extraction.total_items = Some(0);
        extraction.articles = vec![ArticleMetadata::default()];
        assert!(!page_reached_total(&extraction));

        extraction.total_items = Some(1);
        assert!(page_reached_total(&extraction));

        extraction.total_items = Some(3);
        extraction.articles.push(ArticleMetadata::default());
        assert!(!page_reached_total(&extraction));
        extraction.articles.push(ArticleMetadata::default());
        assert!(page_reached_total(&extraction));
    }

    #[test]
    fn pagination_rejects_off_domain_unauthorized_and_visited_urls() {
        let enforce = BrowserAccessConfig::enforce();
        let request = validate_browser_request(
            "mdpi",
            "list",
            "https://www.mdpi.com/search?journal=genes",
            &enforce,
        )
        .unwrap();
        let visited = HashSet::from([request.url.to_string()]);
        let with_next = |next: &str| PageExtraction {
            next_page_url: Some(next.to_owned()),
            ..PageExtraction::default()
        };

        let next = next_page_request(
            &request,
            &with_next("https://www.mdpi.com/search?journal=genes&page=2#results"),
            &visited,
        )
        .unwrap();
        assert_eq!(
            next.url.as_str(),
            "https://www.mdpi.com/search?journal=genes&page=2"
        );
        assert!(
            next_page_request(
                &request,
                &with_next("https://www.mdpi.com/search?journal=genes#results"),
                &visited,
            )
            .is_none()
        );
        assert!(
            next_page_request(
                &request,
                &with_next("https://evil.example/search?page=2"),
                &visited,
            )
            .is_none()
        );

        let off =
            BrowserAccessConfig::from_values(Some("off"), Some("www.sciencedirect.com")).unwrap();
        let authorized = validate_browser_request(
            "sciencedirect",
            "list",
            "https://www.sciencedirect.com/browse/journals-and-books",
            &off,
        )
        .unwrap();
        assert!(
            next_page_request(
                &authorized,
                &with_next("https://sciencedirect.com/browse/journals-and-books?page=2"),
                &HashSet::new(),
            )
            .is_none()
        );
    }

    #[test]
    fn runtime_state_defaults_to_robots_enforcement() {
        assert_eq!(
            BrowserRuntimeState::new().access.robots_mode(),
            RobotsMode::Enforce
        );
    }

    #[test]
    fn parses_object_and_json_string_callback_payloads() {
        let direct = parse_eval_value::<PageProbe>(
            r#"{"ok":true,"url":"https://www.mdpi.com/","readyState":"complete"}"#,
        )
        .unwrap();
        assert!(direct.ok);
        assert_eq!(direct.url, "https://www.mdpi.com/");
        assert_eq!(direct.ready_state, "complete");

        let encoded = serde_json::to_string(
            r#"{"ok":true,"url":"https://www.mdpi.com/","readyState":"loading"}"#,
        )
        .unwrap();
        let decoded = parse_eval_value::<PageProbe>(&encoded).unwrap();
        assert_eq!(decoded.ready_state, "loading");
    }

    #[test]
    fn publisher_listing_marks_sciencedirect_denied() {
        let policies = get_browser_publishers();
        assert_eq!(policies.len(), 5);
        let elsevier = policies
            .iter()
            .find(|policy| policy.id == "elsevier")
            .unwrap();
        assert_eq!(elsevier.automated_access, "policy_denied");
        assert!(
            elsevier
                .policy_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("robots.txt"))
        );
        assert!(
            elsevier
                .alternative
                .as_deref()
                .is_some_and(|value| value.contains("API/TDM"))
        );
        assert!(
            policies
                .iter()
                .filter(|policy| policy.id != "elsevier")
                .all(|policy| policy.automated_access == "allowed")
        );
    }

    #[test]
    fn classifies_recoverable_errors() {
        assert!(is_transient_failure(&BrowserError::LoadTimeout(
            "x".to_owned()
        )));
        assert!(is_transient_failure(&BrowserError::EmptyPage(
            "x".to_owned()
        )));
        assert!(is_transient_failure(&BrowserError::Extract("x".to_owned())));
        assert!(should_recreate_window(&BrowserError::ExtractTimeout(
            "x".to_owned()
        )));
        assert!(!should_recreate_window(&BrowserError::EmptyPage(
            "x".to_owned()
        )));
    }
}
