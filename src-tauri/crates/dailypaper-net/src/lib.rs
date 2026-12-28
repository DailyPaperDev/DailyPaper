//! Shared proxy detection and dynamically refreshed HTTP clients.
//!
//! The desktop app can switch system proxies while it is running. Every
//! network-facing part of the app therefore builds its [`reqwest::Client`]
//! through [`SharedClient`], which re-detects the active proxy and rebuilds
//! the client (or reuses its cached pool) when the configuration changes.

use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use reqwest::{NoProxy, Proxy};
use url::Url;

const LOOPBACK_NO_PROXY_ENTRIES: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
const DEFAULT_REFRESH_INTERVAL: Duration = Duration::from_secs(2);

/// Effective proxy configuration used for outgoing requests.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProxySettings {
    pub http_proxy: Option<String>,
    pub https_proxy: Option<String>,
    pub all_proxy: Option<String>,
    pub no_proxy: Option<String>,
}

impl fmt::Debug for ProxySettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print proxy URLs directly: they can embed credentials.
        formatter
            .debug_struct("ProxySettings")
            .field("http_proxy", &self.http_proxy.as_deref().map(redact_url))
            .field("https_proxy", &self.https_proxy.as_deref().map(redact_url))
            .field("all_proxy", &self.all_proxy.as_deref().map(redact_url))
            .field("no_proxy", &self.no_proxy)
            .finish()
    }
}

impl ProxySettings {
    /// Whether any HTTP(S) proxy is configured.
    pub fn is_enabled(&self) -> bool {
        self.http_proxy.is_some() || self.https_proxy.is_some() || self.all_proxy.is_some()
    }

    /// Detect the active proxy from environment variables first, then from
    /// platform system settings.
    pub fn detect() -> Self {
        let env = Self::from_env();
        if env.is_enabled() {
            return env;
        }
        match Self::detect_system() {
            Some(mut system) => {
                system.no_proxy =
                    merge_no_proxy_values([system.no_proxy.as_deref(), env.no_proxy.as_deref()]);
                system
            }
            None => env,
        }
    }

    /// Parse proxy settings from the current process environment.
    pub fn from_env() -> Self {
        Self::from_env_lookup(|key| std::env::var(key).ok())
    }

    fn from_env_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let first_proxy = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| lookup(key).and_then(|value| normalize_proxy_url(Some(&value))))
        };
        let all_proxy = first_proxy(&["ALL_PROXY", "all_proxy"]);
        let http_proxy = first_proxy(&["HTTP_PROXY", "http_proxy"]).or_else(|| all_proxy.clone());
        let https_proxy =
            first_proxy(&["HTTPS_PROXY", "https_proxy"]).or_else(|| all_proxy.clone());
        let no_proxy = ["NO_PROXY", "no_proxy"].into_iter().find_map(|key| {
            lookup(key)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        });
        Self {
            http_proxy,
            https_proxy,
            all_proxy,
            no_proxy,
        }
    }

    /// Apply this proxy configuration to a reqwest client builder.
    ///
    /// Explicitly configuring proxy/no_proxy also disables reqwest's own
    /// process-lifetime system proxy lookup, so stale detection cannot stick.
    /// Explicit HTTP/HTTPS proxy rules are used because reqwest's custom proxy
    /// matcher does not apply its `no_proxy` exclusion list.
    pub fn apply(&self, mut builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        let no_proxy_entries = self.merged_no_proxy_entries();
        if no_proxy_entries.iter().any(|entry| entry == "*") {
            return builder.no_proxy();
        }
        let no_proxy = NoProxy::from_string(&no_proxy_entries.join(","));
        let http_url = self.effective_proxy_url(self.http_proxy.as_deref());
        let https_url = self.effective_proxy_url(self.https_proxy.as_deref());
        if http_url.is_none() && https_url.is_none() {
            return builder.no_proxy();
        }
        if let (Some(http), Some(https)) = (&http_url, &https_url)
            && http == https
        {
            match Proxy::all(http.clone()) {
                Ok(proxy) => return builder.proxy(proxy.no_proxy(no_proxy)),
                Err(error) => log_invalid_proxy_rule("all", error),
            }
        }
        let mut configured = false;
        if let Some(url) = http_url {
            match Proxy::http(url) {
                Ok(proxy) => {
                    builder = builder.proxy(proxy.no_proxy(no_proxy.clone()));
                    configured = true;
                }
                Err(error) => log_invalid_proxy_rule("http", error),
            }
        }
        if let Some(url) = https_url {
            match Proxy::https(url) {
                Ok(proxy) => {
                    builder = builder.proxy(proxy.no_proxy(no_proxy));
                    configured = true;
                }
                Err(error) => log_invalid_proxy_rule("https", error),
            }
        }
        if configured {
            builder
        } else {
            builder.no_proxy()
        }
    }

    fn effective_proxy_url(&self, explicit: Option<&str>) -> Option<Url> {
        explicit
            .and_then(parse_proxy_url)
            .or_else(|| self.all_proxy.as_deref().and_then(parse_proxy_url))
    }

    fn merged_no_proxy_entries(&self) -> Vec<String> {
        let mut entries: Vec<String> = self
            .no_proxy
            .as_deref()
            .into_iter()
            .flat_map(no_proxy_entries)
            .collect();
        for host in LOOPBACK_NO_PROXY_ENTRIES {
            if !entries.iter().any(|entry| entry.eq_ignore_ascii_case(host)) {
                entries.push(host.to_owned());
            }
        }
        entries
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    fn detect_system() -> Option<Self> {
        detect_platform_proxy()
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    fn detect_system() -> Option<Self> {
        None
    }
}

fn log_invalid_proxy_rule(scheme: &str, error: reqwest::Error) {
    tracing::warn!(
        scheme,
        error = %error.without_url(),
        "代理规则初始化失败，已忽略该规则"
    );
}

fn validated_proxy_url(raw: &str) -> Option<Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("http://{raw}")
    };
    let mut parsed = Url::parse(&with_scheme).ok()?;
    match parsed.scheme() {
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h" => {}
        "socks" => {
            parsed.set_scheme("socks5").ok()?;
        }
        _ => return None,
    }
    parsed.host_str()?;
    Some(parsed)
}

fn normalize_proxy_url(raw: Option<&str>) -> Option<String> {
    let parsed = validated_proxy_url(raw?)?;
    let normalized = parsed.to_string();
    Some(match normalized.strip_suffix('/') {
        Some(trimmed) if parsed.path() == "/" && parsed.query().is_none() => trimmed.to_owned(),
        _ => normalized,
    })
}

fn parse_proxy_url(raw: &str) -> Option<Url> {
    Url::parse(&normalize_proxy_url(Some(raw))?).ok()
}

fn redact_url(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut parsed) => {
            if !parsed.username().is_empty() {
                let _ = parsed.set_username("REDACTED");
            }
            if parsed.password().is_some() {
                let _ = parsed.set_password(Some("REDACTED"));
            }
            parsed.to_string()
        }
        Err(_) => "REDACTED".to_owned(),
    }
}

fn normalize_no_proxy_entry(entry: &str) -> Option<String> {
    let entry = entry.trim();
    if entry.is_empty() || is_ignored_no_proxy_token(entry) {
        return None;
    }
    if entry == "*" {
        return Some("*".to_owned());
    }
    if let Some(rest) = entry.strip_prefix("*.") {
        let host = strip_no_proxy_port(rest);
        if !host.is_empty() {
            return Some(format!(".{host}"));
        }
        return None;
    }
    if let Some(cidr) = ipv4_wildcard_to_cidr(entry) {
        return Some(cidr);
    }
    let host = strip_no_proxy_port(entry);
    let host = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    if host.is_empty() || is_ignored_no_proxy_token(host) {
        return None;
    }
    Some(host.to_owned())
}

fn is_ignored_no_proxy_token(entry: &str) -> bool {
    entry.eq_ignore_ascii_case("<local>") || entry.eq_ignore_ascii_case("<-loopback>")
}

fn strip_no_proxy_port(entry: &str) -> &str {
    if let Some(rest) = entry.strip_prefix('[')
        && let Some((host, suffix)) = rest.split_once(']')
    {
        if suffix.is_empty()
            || suffix
                .strip_prefix(':')
                .is_some_and(|port| port.parse::<u16>().is_ok())
        {
            return host;
        }
        return entry;
    }
    if entry.matches(':').count() == 1
        && let Some((host, port)) = entry.rsplit_once(':')
        && port.parse::<u16>().is_ok()
    {
        return host;
    }
    entry
}

fn ipv4_wildcard_to_cidr(entry: &str) -> Option<String> {
    let parts: Vec<&str> = entry.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    let wildcard = parts.iter().position(|part| *part == "*")?;
    if wildcard == 0 || parts[wildcard..].iter().any(|part| *part != "*") {
        return None;
    }
    let mut octets = [0u8; 4];
    for (index, part) in parts[..wildcard].iter().enumerate() {
        octets[index] = part.parse().ok()?;
    }
    Some(format!(
        "{}.{}.{}.{}/{}",
        octets[0],
        octets[1],
        octets[2],
        octets[3],
        wildcard * 8
    ))
}

fn no_proxy_entries(raw: &str) -> impl Iterator<Item = String> + '_ {
    raw.split([',', ';']).filter_map(normalize_no_proxy_entry)
}

fn merge_no_proxy_values<'a>(values: impl IntoIterator<Item = Option<&'a str>>) -> Option<String> {
    join_no_proxy(values.into_iter().flatten().flat_map(no_proxy_entries))
}

fn join_no_proxy(entries: impl IntoIterator<Item = String>) -> Option<String> {
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.trim();
        if !entry.is_empty()
            && !result
                .iter()
                .any(|item: &String| item.eq_ignore_ascii_case(entry))
        {
            result.push(entry.to_owned());
        }
    }
    if result.is_empty() {
        None
    } else {
        Some(result.join(","))
    }
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn run_command(program: &str, args: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn detect_platform_proxy() -> Option<ProxySettings> {
    #[cfg(windows)]
    {
        return detect_windows_proxy();
    }
    #[cfg(target_os = "macos")]
    {
        return detect_macos_proxy();
    }
    #[cfg(target_os = "linux")]
    {
        return detect_linux_proxy();
    }
    #[allow(unreachable_code)]
    None
}

#[cfg(windows)]
fn detect_windows_proxy() -> Option<ProxySettings> {
    let output = run_command(
        "reg",
        &[
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ],
    )?;
    parse_windows_registry_proxy(&output)
}

#[cfg(any(windows, test))]
fn parse_windows_registry_proxy(output: &str) -> Option<ProxySettings> {
    let mut enabled = false;
    let mut server = None;
    let mut overrides = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("ProxyEnable") {
            if rest
                .split_whitespace()
                .last()
                .and_then(parse_registry_dword)
                .is_some_and(|value| value != 0)
            {
                enabled = true;
            }
        } else if let Some(rest) = trimmed.strip_prefix("ProxyServer")
            && let Some(value) = parse_registry_string(rest)
        {
            server = Some(value);
        } else if let Some(rest) = trimmed.strip_prefix("ProxyOverride")
            && let Some(value) = parse_registry_string(rest)
        {
            overrides = Some(value);
        }
    }
    if !enabled {
        return None;
    }
    let server = server?;
    let (http_proxy, https_proxy, all_proxy) = parse_windows_proxy_server(&server);
    let no_proxy = overrides.and_then(|raw| join_no_proxy(no_proxy_entries(&raw)));
    let settings = ProxySettings {
        http_proxy,
        https_proxy,
        all_proxy,
        no_proxy,
    };
    settings.is_enabled().then_some(settings)
}

#[cfg(any(windows, test))]
fn parse_registry_dword(value: &str) -> Option<u64> {
    let value = value.trim();
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()
    } else {
        value.parse().ok()
    }
}

#[cfg(any(windows, test))]
fn parse_registry_string(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    let value = rest
        .strip_prefix("REG_SZ")
        .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))
        .unwrap_or(rest)
        .trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(any(windows, test))]
fn parse_windows_proxy_server(raw: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut http = None;
    let mut https = None;
    let mut socks = None;
    let mut single_proxy = None;
    for part in raw
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        if let Some((key, value)) = part.split_once('=') {
            match key.trim().to_ascii_lowercase().as_str() {
                "http" => http = normalize_proxy_url(Some(value)),
                "https" => https = normalize_proxy_url(Some(value)),
                "socks" => socks = normalize_socks_url(value),
                _ => {}
            }
        } else if single_proxy.is_none() {
            single_proxy = normalize_proxy_url(Some(part));
        }
    }
    if http.is_none()
        && https.is_none()
        && socks.is_none()
        && let Some(proxy) = single_proxy
    {
        http = Some(proxy.clone());
        https = Some(proxy);
    }
    (http, https, socks)
}

#[cfg(any(windows, test))]
fn normalize_socks_url(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.contains("://") {
        normalize_proxy_url(Some(value))
    } else {
        normalize_proxy_url(Some(&format!("socks5://{value}")))
    }
}

#[cfg(target_os = "macos")]
fn detect_macos_proxy() -> Option<ProxySettings> {
    let output = run_command("scutil", &["--proxy"])?;
    parse_macos_scutil_proxy(&output)
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_scutil_proxy(output: &str) -> Option<ProxySettings> {
    let mut http_enabled = false;
    let mut https_enabled = None;
    let mut socks_enabled = false;
    let mut http_proxy = String::new();
    let mut http_port = String::new();
    let mut https_proxy = String::new();
    let mut https_port = String::new();
    let mut socks_proxy = String::new();
    let mut socks_port = String::new();
    let mut exceptions = Vec::new();
    let mut in_exceptions = false;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("ExceptionsList") {
            in_exceptions = true;
            continue;
        }
        if in_exceptions {
            if trimmed == "}" {
                in_exceptions = false;
                continue;
            }
            if let Some((_, value)) = trimmed.split_once(':') {
                let value = value.trim();
                if !value.is_empty() && value != "{" {
                    exceptions.push(value.trim_matches('"').to_owned());
                }
            }
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"');
        match key {
            "HTTPEnable" => http_enabled = value == "1",
            "HTTPSEnable" => https_enabled = Some(value == "1"),
            "SOCKSEnable" => socks_enabled = value == "1",
            "HTTPProxy" => http_proxy = value.to_owned(),
            "HTTPPort" => http_port = value.to_owned(),
            "HTTPSProxy" => https_proxy = value.to_owned(),
            "HTTPSPort" => https_port = value.to_owned(),
            "SOCKSProxy" => socks_proxy = value.to_owned(),
            "SOCKSPort" => socks_port = value.to_owned(),
            _ => {}
        }
    }
    let http = http_enabled
        .then(|| host_port_url("http", &http_proxy, &http_port))
        .flatten();
    let https = match https_enabled {
        Some(true) => host_port_url("http", &https_proxy, &https_port),
        Some(false) => None,
        None => http.clone(),
    };
    let socks = socks_enabled
        .then(|| host_port_url("socks5", &socks_proxy, &socks_port))
        .flatten();
    let settings = ProxySettings {
        http_proxy: http,
        https_proxy: https,
        all_proxy: socks,
        no_proxy: join_no_proxy(
            exceptions
                .iter()
                .filter_map(|entry| normalize_no_proxy_entry(entry)),
        ),
    };
    settings.is_enabled().then_some(settings)
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn host_port_url(scheme: &str, host: &str, port: &str) -> Option<String> {
    let host = host.trim();
    let port = port.trim();
    if host.is_empty() {
        return None;
    }
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let value = if port.is_empty() || port == "0" {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}:{port}")
    };
    normalize_proxy_url(Some(&value))
}

#[cfg(target_os = "linux")]
fn detect_linux_proxy() -> Option<ProxySettings> {
    let mode = run_command("gsettings", &["get", "org.gnome.system.proxy", "mode"])?;
    if unquote_gsettings(&mode) != "manual" {
        return None;
    }
    let read_host_port = |schema: &str| -> Option<String> {
        let host = run_command("gsettings", &["get", schema, "host"])
            .map(|value| unquote_gsettings(&value))
            .unwrap_or_default();
        let port = run_command("gsettings", &["get", schema, "port"])
            .map(|value| value.trim().to_owned())
            .unwrap_or_default();
        host_port_url("http", &host, &port)
    };
    let http = read_host_port("org.gnome.system.proxy.http");
    let https = read_host_port("org.gnome.system.proxy.https").or_else(|| http.clone());
    let socks_host = run_command(
        "gsettings",
        &["get", "org.gnome.system.proxy.socks", "host"],
    )
    .map(|value| unquote_gsettings(&value))
    .unwrap_or_default();
    let socks_port = run_command(
        "gsettings",
        &["get", "org.gnome.system.proxy.socks", "port"],
    )
    .map(|value| value.trim().to_owned())
    .unwrap_or_default();
    let all = host_port_url("socks5", &socks_host, &socks_port);
    let no_proxy = run_command(
        "gsettings",
        &["get", "org.gnome.system.proxy", "ignore-hosts"],
    )
    .and_then(|value| {
        let entries: Vec<String> = value
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(|entry| entry.trim().trim_matches('\'').trim_matches('"').to_owned())
            .filter_map(|entry| normalize_no_proxy_entry(&entry))
            .collect();
        join_no_proxy(entries)
    });
    let settings = ProxySettings {
        http_proxy: http,
        https_proxy: https,
        all_proxy: all,
        no_proxy,
    };
    settings.is_enabled().then_some(settings)
}

#[cfg(target_os = "linux")]
fn unquote_gsettings(value: &str) -> String {
    value
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
        .trim()
        .to_owned()
}

struct GlobalProxyState {
    settings: ProxySettings,
    generation: u64,
    checked_at: Option<Instant>,
}

fn global_proxy_state() -> &'static Mutex<GlobalProxyState> {
    static STATE: OnceLock<Mutex<GlobalProxyState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(GlobalProxyState {
            settings: ProxySettings::default(),
            generation: 0,
            checked_at: None,
        })
    })
}

fn lock_proxy_state() -> std::sync::MutexGuard<'static, GlobalProxyState> {
    global_proxy_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Return the currently detected proxy configuration, refreshing it when the
/// cached result is stale.
pub fn current_proxy_settings() -> ProxySettings {
    let is_stale = {
        let state = lock_proxy_state();
        state
            .checked_at
            .is_none_or(|checked| checked.elapsed() >= DEFAULT_REFRESH_INTERVAL)
    };
    if is_stale {
        refresh_proxy();
    }
    lock_proxy_state().settings.clone()
}

/// Re-detect proxy settings immediately. Returns `true` if they changed.
pub fn refresh_proxy() -> bool {
    let detected = ProxySettings::detect();
    let mut state = lock_proxy_state();
    state.checked_at = Some(Instant::now());
    let changed = state.generation == 0 || state.settings != detected;
    state.settings = detected;
    if changed {
        state.generation = state.generation.saturating_add(1);
        tracing::info!(
            proxy_enabled = state.settings.is_enabled(),
            http_proxy = state.settings.http_proxy.is_some(),
            https_proxy = state.settings.https_proxy.is_some(),
            all_proxy = state.settings.all_proxy.is_some(),
            no_proxy_entries = state.settings.merged_no_proxy_entries().len(),
            "自动检测到代理配置更新"
        );
    }
    changed
}

/// Spawn a background task that periodically refreshes proxy detection, so
/// system proxy changes take effect even while no request is in flight.
pub fn spawn_proxy_watcher(interval: Duration) -> tokio::task::JoinHandle<()> {
    let interval = if interval.is_zero() {
        DEFAULT_REFRESH_INTERVAL
    } else {
        interval
    };
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(interval).await;
            refresh_proxy();
        }
    })
}

type ClientConfigurator = dyn Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync;
type ProxySource = dyn Fn() -> ProxySettings + Send + Sync;

struct CachedClient {
    settings: ProxySettings,
    client: reqwest::Client,
}

/// A reqwest client wrapper that rebuilds itself when proxy settings change.
#[derive(Clone)]
pub struct SharedClient {
    source: Arc<ProxySource>,
    configure: Arc<ClientConfigurator>,
    inner: Arc<RwLock<Option<CachedClient>>>,
}

impl SharedClient {
    /// Create a shared client that follows global auto-detected proxy
    /// settings, applying `configure` before proxy configuration on each
    /// rebuild.
    pub fn new<F>(configure: F) -> Self
    where
        F: Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync + 'static,
    {
        Self::with_source(current_proxy_settings, configure)
    }

    /// Create a shared client backed by a custom proxy source (mainly for
    /// tests and deterministic callers).
    pub fn with_source<S, F>(source: S, configure: F) -> Self
    where
        S: Fn() -> ProxySettings + Send + Sync + 'static,
        F: Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync + 'static,
    {
        Self {
            source: Arc::new(source),
            configure: Arc::new(configure),
            inner: Arc::new(RwLock::new(None)),
        }
    }

    /// Return a client built for the current proxy settings, rebuilding and
    /// caching it when the settings have changed.
    pub fn client(&self) -> reqwest::Client {
        let settings = (self.source)();
        {
            let guard = self
                .inner
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(cached) = guard.as_ref()
                && cached.settings == settings
            {
                return cached.client.clone();
            }
        }
        let builder = (self.configure)(reqwest::Client::builder());
        let client = match settings.apply(builder).build() {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!(
                    error = %error.without_url(),
                    proxy_enabled = settings.is_enabled(),
                    "使用当前代理重建 HTTP 客户端失败，回退到无代理客户端"
                );
                (self.configure)(reqwest::Client::builder())
                    .no_proxy()
                    .build()
                    .unwrap_or_else(|fallback_error| {
                        tracing::error!(
                            error = %fallback_error.without_url(),
                            "无代理 HTTP 客户端初始化失败，使用默认客户端"
                        );
                        reqwest::Client::builder()
                            .no_proxy()
                            .build()
                            .expect("reqwest client without proxy must build")
                    })
            }
        };
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(CachedClient {
            settings: settings.clone(),
            client: client.clone(),
        });
        client
    }

    /// Current proxy settings from this client's source.
    pub fn proxy_settings(&self) -> ProxySettings {
        (self.source)()
    }
}

impl fmt::Debug for SharedClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SharedClient")
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_lookup_prefers_proxy_variables_and_normalizes_scheme() {
        let settings = ProxySettings::from_env_lookup(|key| match key {
            "HTTP_PROXY" => Some("127.0.0.1:7890".to_owned()),
            "HTTPS_PROXY" => Some("http://127.0.0.1:7890".to_owned()),
            "NO_PROXY" => Some("localhost,example.org".to_owned()),
            _ => None,
        });
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(settings.no_proxy.as_deref(), Some("localhost,example.org"));
        let merged = settings.merged_no_proxy_entries().join(",");
        assert!(merged.contains("127.0.0.1"));
        assert!(merged.contains("::1"));
    }

    #[test]
    fn all_proxy_is_used_as_fallback_for_both_schemes() {
        let settings = ProxySettings::from_env_lookup(|key| {
            if key == "ALL_PROXY" {
                Some("socks5://127.0.0.1:1080".to_owned())
            } else {
                None
            }
        });
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(
            settings.all_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
    }

    #[test]
    fn invalid_http_proxy_falls_back_to_all_proxy() {
        let settings = ProxySettings::from_env_lookup(|key| match key {
            "HTTP_PROXY" => Some("ftp://127.0.0.1:21".to_owned()),
            "ALL_PROXY" => Some("socks://127.0.0.1:1080".to_owned()),
            _ => None,
        });
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(
            settings.all_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
    }

    #[test]
    fn proxy_urls_are_validated_normalized_and_ipv6_ready() {
        assert_eq!(normalize_proxy_url(Some("ftp://127.0.0.1:21")), None);
        assert_eq!(
            normalize_proxy_url(Some("socks://127.0.0.1:1080")),
            Some("socks5://127.0.0.1:1080".to_owned())
        );
        assert_eq!(
            normalize_proxy_url(Some("[::1]:7897")),
            Some("http://[::1]:7897".to_owned())
        );
        assert_eq!(
            normalize_proxy_url(Some("https://proxy.example:8443/")),
            Some("https://proxy.example:8443".to_owned())
        );
        assert_eq!(
            host_port_url("http", "::1", "7890").as_deref(),
            Some("http://[::1]:7890")
        );
        assert_eq!(
            host_port_url("http", "[::1]", "7890").as_deref(),
            Some("http://[::1]:7890")
        );
    }

    #[test]
    fn windows_registry_parser_handles_per_scheme_values() {
        let output = "\
    ProxyEnable    REG_DWORD    0x1
    ProxyServer    REG_SZ    http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:1080
    ProxyOverride    REG_SZ    <local>;*.example.org;localhost
";
        let settings = parse_windows_registry_proxy(output).unwrap();
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("http://127.0.0.1:7891")
        );
        assert_eq!(
            settings.all_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(settings.no_proxy.as_deref(), Some(".example.org,localhost"));
    }

    #[test]
    fn windows_registry_parser_keeps_protocol_rules_independent() {
        let output = "\
    ProxyEnable    REG_DWORD    0x1
    ProxyServer    REG_SZ    HTTP=127.0.0.1:7890
";
        let settings = parse_windows_registry_proxy(output).unwrap();
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(settings.https_proxy, None);
        assert_eq!(settings.all_proxy, None);

        let output = "\
    ProxyEnable    REG_DWORD    0x1
    ProxyServer    REG_SZ    SOCKS=127.0.0.1:1080
";
        let settings = parse_windows_registry_proxy(output).unwrap();
        assert_eq!(settings.http_proxy, None);
        assert_eq!(settings.https_proxy, None);
        assert_eq!(
            settings.all_proxy.as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
    }

    #[test]
    fn windows_registry_parser_normalizes_proxy_override_wildcards() {
        let output = "\
    ProxyEnable    REG_DWORD    0x00000001
    ProxyServer    REG_SZ    127.0.0.1:7897
    ProxyOverride    REG_EXPAND_SZ    localhost;127.0.0.1;192.168.*;10.*;172.16.*;<local>
";
        let settings = parse_windows_registry_proxy(output).unwrap();
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            settings.no_proxy.as_deref(),
            Some("localhost,127.0.0.1,192.168.0.0/16,10.0.0.0/8,172.16.0.0/16")
        );
    }

    #[test]
    fn windows_registry_parser_ignores_disabled_proxy() {
        let output =
            "    ProxyEnable    REG_DWORD    0x0\n    ProxyServer    REG_SZ    127.0.0.1:7890\n";
        assert!(parse_windows_registry_proxy(output).is_none());
    }

    #[test]
    fn macos_scutil_parser_handles_http_https_and_exceptions() {
        let output = "\
<dictionary> {
  ExceptionsList : <array> {
    0 : *.local
    1 : localhost
  }
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7891
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 0
}
";
        let settings = parse_macos_scutil_proxy(output).unwrap();
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("http://127.0.0.1:7891")
        );
        assert_eq!(settings.no_proxy.as_deref(), Some(".local,localhost"));
    }

    #[test]
    fn macos_scutil_parser_honors_independent_protocol_flags() {
        let output = "\
<dictionary> {
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 0
  HTTPSPort : 7891
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 0
}
";
        let settings = parse_macos_scutil_proxy(output).unwrap();
        assert_eq!(
            settings.http_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(settings.https_proxy, None);
        assert_eq!(settings.all_proxy, None);

        let output = "\
<dictionary> {
  HTTPEnable : 0
  HTTPSEnable : 0
  SOCKSEnable : 1
  SOCKSPort : 1080
  SOCKSProxy : ::1
}
";
        let settings = parse_macos_scutil_proxy(output).unwrap();
        assert_eq!(settings.http_proxy, None);
        assert_eq!(settings.https_proxy, None);
        assert_eq!(settings.all_proxy.as_deref(), Some("socks5://[::1]:1080"));
    }

    #[test]
    fn macos_scutil_parser_falls_back_to_http_only_when_https_flag_is_absent() {
        let output = "\
<dictionary> {
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
}
";
        let settings = parse_macos_scutil_proxy(output).unwrap();
        assert_eq!(
            settings.https_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
    }

    #[test]
    fn no_proxy_entries_are_normalized_across_delimiters_and_loopback_is_merged() {
        let settings = ProxySettings {
            no_proxy: Some(
                " localhost ; *.Example.org, 10.* ; [::1] ; example.net:443 ".to_owned(),
            ),
            ..ProxySettings::default()
        };
        assert_eq!(
            settings.merged_no_proxy_entries().join(","),
            "localhost,.Example.org,10.0.0.0/8,::1,example.net,127.0.0.1"
        );
        assert_eq!(
            merge_no_proxy_values([Some("localhost;10.*"), Some("127.0.0.1,10.0.0.0/8")]),
            Some("localhost,10.0.0.0/8,127.0.0.1".to_owned())
        );
    }

    #[test]
    fn shared_client_rebuilds_when_proxy_source_changes() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let generation = Arc::new(AtomicUsize::new(0));
        let source_generation = generation.clone();
        let builds = Arc::new(AtomicUsize::new(0));
        let build_counter = builds.clone();
        let client = SharedClient::with_source(
            move || {
                if source_generation.load(Ordering::SeqCst) == 0 {
                    ProxySettings::default()
                } else {
                    ProxySettings {
                        http_proxy: Some("http://127.0.0.1:9".to_owned()),
                        https_proxy: Some("http://127.0.0.1:9".to_owned()),
                        ..ProxySettings::default()
                    }
                }
            },
            move |builder| {
                build_counter.fetch_add(1, Ordering::SeqCst);
                builder
            },
        );
        let _first = client.client();
        let _second = client.client();
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        generation.store(1, Ordering::SeqCst);
        let _third = client.client();
        assert_eq!(builds.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn debug_redacts_proxy_credentials() {
        let settings = ProxySettings {
            http_proxy: Some("http://user:secret@127.0.0.1:7890".to_owned()),
            ..ProxySettings::default()
        };
        let debug = format!("{settings:?}");
        assert!(!debug.contains("secret"));
    }
}
