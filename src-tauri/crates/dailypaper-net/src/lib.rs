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

const LOOPBACK_NO_PROXY: &str = "localhost,127.0.0.1,::1";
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
                if system.no_proxy.is_none() {
                    system.no_proxy = env.no_proxy;
                }
                system
            }
            None => env,
        }
    }

    /// Parse proxy settings from the current process environment.
    pub fn from_env() -> Self {
        Self::from_env_lookup(|keys| {
            keys.iter()
                .find_map(|key| std::env::var(key).ok())
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        })
    }

    fn from_env_lookup(lookup: impl Fn(&[&str]) -> Option<String>) -> Self {
        let mut settings = Self {
            http_proxy: normalize_proxy_url(
                lookup(&["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]).as_deref(),
            ),
            https_proxy: normalize_proxy_url(
                lookup(&["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]).as_deref(),
            ),
            all_proxy: normalize_proxy_url(lookup(&["ALL_PROXY", "all_proxy"]).as_deref()),
            no_proxy: lookup(&["NO_PROXY", "no_proxy"]),
        };
        if settings.http_proxy.is_none() && settings.https_proxy.is_none() {
            settings.all_proxy = settings.all_proxy.take();
        }
        settings
    }

    /// Apply this proxy configuration to a reqwest client builder.
    ///
    /// Explicitly configuring proxy/no_proxy also disables reqwest's own
    /// process-lifetime system proxy lookup, so stale detection cannot stick.
    pub fn apply(&self, builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        let http_url = self
            .http_proxy
            .as_deref()
            .or(self.all_proxy.as_deref())
            .and_then(|value| Url::parse(value).ok());
        let https_url = self
            .https_proxy
            .as_deref()
            .or(self.all_proxy.as_deref())
            .and_then(|value| Url::parse(value).ok());
        if http_url.is_none() && https_url.is_none() {
            return builder.no_proxy();
        }
        let proxy = Proxy::custom(move |url| match url.scheme() {
            "http" => http_url.clone(),
            "https" => https_url.clone(),
            _ => None,
        });
        let no_proxy = self.merged_no_proxy();
        builder.proxy(proxy.no_proxy(NoProxy::from_string(&no_proxy)))
    }

    fn merged_no_proxy(&self) -> String {
        let mut entries: Vec<String> = self
            .no_proxy
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        for host in LOOPBACK_NO_PROXY.split(',') {
            if !entries.iter().any(|entry| entry == host) {
                entries.push(host.to_owned());
            }
        }
        entries.join(",")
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

fn normalize_proxy_url(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("http://{raw}")
    };
    let parsed = Url::parse(&with_scheme).ok()?;
    parsed.host_str()?;
    let normalized = parsed.to_string();
    Some(match normalized.strip_suffix('/') {
        Some(trimmed) if parsed.path() == "/" && parsed.query().is_none() => trimmed.to_owned(),
        _ => normalized,
    })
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
    if entry.is_empty()
        || entry.eq_ignore_ascii_case("<local>")
        || entry.eq_ignore_ascii_case("<-loopback>")
    {
        return None;
    }
    if let Some(rest) = entry.strip_prefix("*.") {
        return Some(format!(".{rest}"));
    }
    Some(entry.to_owned())
}

fn join_no_proxy(entries: impl IntoIterator<Item = String>) -> Option<String> {
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.trim();
        if !entry.is_empty() && !result.iter().any(|item| item == entry) {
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
            if rest.split_whitespace().last() == Some("0x1") {
                enabled = true;
            }
        } else if let Some(rest) = trimmed.strip_prefix("ProxyServer") {
            let rest = rest
                .trim_start()
                .strip_prefix("REG_SZ")
                .unwrap_or(rest)
                .trim();
            if !rest.is_empty() {
                server = Some(rest.to_owned());
            }
        } else if let Some(rest) = trimmed.strip_prefix("ProxyOverride") {
            let rest = rest
                .trim_start()
                .strip_prefix("REG_SZ")
                .unwrap_or(rest)
                .trim();
            if !rest.is_empty() {
                overrides = Some(rest.to_owned());
            }
        }
    }
    if !enabled {
        return None;
    }
    let server = server?;
    let (http_proxy, https_proxy, all_proxy) = parse_windows_proxy_server(&server);
    let no_proxy = overrides
        .and_then(|raw| join_no_proxy(raw.split(';').filter_map(normalize_no_proxy_entry)));
    let settings = ProxySettings {
        http_proxy,
        https_proxy,
        all_proxy,
        no_proxy,
    };
    settings.is_enabled().then_some(settings)
}

#[cfg(any(windows, test))]
fn parse_windows_proxy_server(raw: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut http = None;
    let mut https = None;
    let mut socks = None;
    let mut fallback = None;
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
        } else if fallback.is_none() {
            fallback = normalize_proxy_url(Some(part));
        }
    }
    if http.is_none()
        && https.is_none()
        && socks.is_none()
        && let Some(proxy) = fallback
    {
        http = Some(proxy.clone());
        https = Some(proxy);
    }
    if https.is_none() {
        https = http.clone();
    }
    if http.is_none() && https.is_none() && socks.is_some() {
        let socks_url = socks.clone();
        return (socks_url.clone(), socks_url, socks);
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
    let mut https_enabled = false;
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
            "HTTPSEnable" => https_enabled = value == "1",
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
    let https = https_enabled
        .then(|| host_port_url("http", &https_proxy, &https_port))
        .flatten()
        .or_else(|| http.clone());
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

#[cfg(any(target_os = "linux", test))]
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
            "自动检测到代理配置更新"
        );
    }
    changed
}

/// Force a proxy refresh and return the latest settings (useful before a
/// user-triggered network action).
pub fn refresh_proxy_now() -> ProxySettings {
    refresh_proxy();
    lock_proxy_state().settings.clone()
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
        let client = settings.apply(builder).build().unwrap_or_else(|error| {
            tracing::warn!(%error, "使用当前代理重建 HTTP 客户端失败，回退到无代理客户端");
            reqwest::Client::builder()
                .no_proxy()
                .build()
                .expect("reqwest client without proxy must build")
        });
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
        let settings = ProxySettings::from_env_lookup(|keys| match keys[0] {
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
        let merged = settings.merged_no_proxy();
        assert!(merged.contains("127.0.0.1"));
        assert!(merged.contains("::1"));
    }

    #[test]
    fn all_proxy_is_used_as_fallback_for_both_schemes() {
        let settings = ProxySettings::from_env_lookup(|keys| {
            if keys.contains(&"ALL_PROXY") {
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
