use std::{collections::BTreeSet, env, time::Duration};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::BrowserError;

pub const ROBOTS_MODE_ENV: &str = "DAILYPAPER_BROWSER_ROBOTS";
pub const AUTHORIZED_HOSTS_ENV: &str = "DAILYPAPER_BROWSER_AUTHORIZED_HOSTS";

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RobotsMode {
    #[default]
    Enforce,
    Off,
}

impl RobotsMode {
    pub fn parse(value: &str) -> Result<Self, BrowserError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "enforce" => Ok(Self::Enforce),
            "off" => Ok(Self::Off),
            _ => Err(BrowserError::InvalidConfig(format!(
                "{ROBOTS_MODE_ENV} 仅支持 enforce 或 off：{value}"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enforce => "enforce",
            Self::Off => "off",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublisherId {
    Frontiers,
    Mdpi,
    SpringerNature,
    Elsevier,
    Wiley,
}

impl PublisherId {
    pub fn parse(value: &str) -> Result<Self, BrowserError> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "frontiers" | "frontiersin" => Ok(Self::Frontiers),
            "mdpi" => Ok(Self::Mdpi),
            "springer" | "springer_nature" | "springernature" | "nature" => {
                Ok(Self::SpringerNature)
            }
            "elsevier" | "sciencedirect" | "science_direct" => Ok(Self::Elsevier),
            "wiley" | "wiley_online_library" => Ok(Self::Wiley),
            _ => Err(BrowserError::UnknownPublisher(value.to_owned())),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Frontiers => "frontiers",
            Self::Mdpi => "mdpi",
            Self::SpringerNature => "springer_nature",
            Self::Elsevier => "elsevier",
            Self::Wiley => "wiley",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutomatedAccess {
    Allowed,
    PolicyDenied {
        reason: &'static str,
        alternative: &'static str,
    },
}

#[derive(Clone, Debug)]
pub struct PublisherPolicy {
    pub id: PublisherId,
    pub display_name: &'static str,
    pub allowed_hosts: &'static [&'static str],
    pub min_interval: Duration,
    pub jitter: Duration,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
    pub challenge_backoff: Duration,
    pub max_challenge_backoff: Duration,
    pub access: AutomatedAccess,
}

const PUBLISHER_POLICIES: [PublisherPolicy; 5] = [
    PublisherPolicy {
        id: PublisherId::Frontiers,
        display_name: "Frontiers",
        allowed_hosts: &["www.frontiersin.org", "frontiersin.org"],
        min_interval: Duration::from_secs(2),
        jitter: Duration::from_millis(500),
        base_backoff: Duration::from_secs(30),
        max_backoff: Duration::from_secs(30 * 60),
        challenge_backoff: Duration::from_secs(5 * 60),
        max_challenge_backoff: Duration::from_secs(2 * 60 * 60),
        access: AutomatedAccess::Allowed,
    },
    PublisherPolicy {
        id: PublisherId::Mdpi,
        display_name: "MDPI",
        allowed_hosts: &["www.mdpi.com", "mdpi.com"],
        min_interval: Duration::from_secs(3),
        jitter: Duration::from_millis(750),
        base_backoff: Duration::from_secs(45),
        max_backoff: Duration::from_secs(45 * 60),
        challenge_backoff: Duration::from_secs(10 * 60),
        max_challenge_backoff: Duration::from_secs(4 * 60 * 60),
        access: AutomatedAccess::Allowed,
    },
    PublisherPolicy {
        id: PublisherId::SpringerNature,
        display_name: "Springer Nature",
        allowed_hosts: &[
            "link.springer.com",
            "www.springer.com",
            "springer.com",
            "www.nature.com",
            "nature.com",
        ],
        min_interval: Duration::from_secs(4),
        jitter: Duration::from_millis(900),
        base_backoff: Duration::from_secs(60),
        max_backoff: Duration::from_secs(60 * 60),
        challenge_backoff: Duration::from_secs(15 * 60),
        max_challenge_backoff: Duration::from_secs(6 * 60 * 60),
        access: AutomatedAccess::Allowed,
    },
    PublisherPolicy {
        id: PublisherId::Elsevier,
        display_name: "Elsevier / ScienceDirect",
        allowed_hosts: &["www.sciencedirect.com", "sciencedirect.com"],
        min_interval: Duration::from_secs(5),
        jitter: Duration::from_secs(1),
        base_backoff: Duration::from_secs(120),
        max_backoff: Duration::from_secs(2 * 60 * 60),
        challenge_backoff: Duration::from_secs(30 * 60),
        max_challenge_backoff: Duration::from_secs(12 * 60 * 60),
        access: AutomatedAccess::PolicyDenied {
            reason: "ScienceDirect robots.txt 对所有 User-agent 设置 Disallow: /",
            alternative: "请使用 Elsevier API/TDM 官方授权渠道",
        },
    },
    PublisherPolicy {
        id: PublisherId::Wiley,
        display_name: "Wiley Online Library",
        allowed_hosts: &["onlinelibrary.wiley.com", "wiley.com"],
        min_interval: Duration::from_secs(5),
        jitter: Duration::from_secs(1),
        base_backoff: Duration::from_secs(90),
        max_backoff: Duration::from_secs(90 * 60),
        challenge_backoff: Duration::from_secs(15 * 60),
        max_challenge_backoff: Duration::from_secs(6 * 60 * 60),
        access: AutomatedAccess::Allowed,
    },
];

pub fn publisher_policy(id: PublisherId) -> &'static PublisherPolicy {
    PUBLISHER_POLICIES
        .iter()
        .find(|policy| policy.id == id)
        .expect("every publisher id has a policy")
}

pub fn all_publisher_policies() -> &'static [PublisherPolicy] {
    &PUBLISHER_POLICIES
}

pub fn publisher_for_url(url: &Url) -> Option<PublisherId> {
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    PUBLISHER_POLICIES
        .iter()
        .find(|policy| {
            policy
                .allowed_hosts
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&host))
        })
        .map(|policy| policy.id)
}

impl PublisherPolicy {
    pub fn ensure_automated_access(&self) -> Result<(), BrowserError> {
        match &self.access {
            AutomatedAccess::Allowed => Ok(()),
            AutomatedAccess::PolicyDenied {
                reason,
                alternative,
            } => Err(BrowserError::PolicyDenied {
                publisher: self.display_name,
                reason,
                alternative,
            }),
        }
    }

    pub fn allows_url(&self, url: &Url) -> bool {
        validate_publisher_url(self, url).is_ok()
    }
}

pub fn validate_publisher_url(policy: &PublisherPolicy, url: &Url) -> Result<(), BrowserError> {
    validate_allowed_url(policy.display_name, policy.allowed_hosts, url)
}

pub(crate) fn validate_allowed_url(
    display_name: &'static str,
    allowed_hosts: &[&'static str],
    url: &Url,
) -> Result<(), BrowserError> {
    validate_public_http_url(url)?;
    let host = normalized_host(url)?;
    if allowed_hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(&host))
    {
        Ok(())
    } else {
        Err(BrowserError::HostNotAllowed {
            publisher: display_name,
            host,
        })
    }
}

pub fn validate_public_http_url(url: &Url) -> Result<(), BrowserError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(BrowserError::UnsupportedScheme(url.scheme().to_owned()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(BrowserError::InvalidUrl(
            "URL 不能包含用户名或密码".to_owned(),
        ));
    }
    if let Some(port) = url.port() {
        let default_port = match url.scheme() {
            "http" => 80,
            "https" => 443,
            _ => 0,
        };
        if port != default_port {
            return Err(BrowserError::InvalidUrl(format!(
                "不允许访问非标准端口：{port}"
            )));
        }
    }
    normalized_host(url)?;
    Ok(())
}

fn normalized_host(url: &Url) -> Result<String, BrowserError> {
    let host = url
        .host_str()
        .ok_or_else(|| BrowserError::InvalidUrl("URL 缺少主机名".to_owned()))?;
    Ok(host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserAccessConfig {
    robots: RobotsMode,
    authorized_hosts: BTreeSet<String>,
}

impl BrowserAccessConfig {
    pub fn enforce() -> Self {
        Self::default()
    }

    pub fn from_env() -> Result<Self, BrowserError> {
        let robots = env_value(ROBOTS_MODE_ENV)?;
        let authorized_hosts = env_value(AUTHORIZED_HOSTS_ENV)?;
        Self::from_values(robots.as_deref(), authorized_hosts.as_deref())
    }

    pub fn from_values(
        robots: Option<&str>,
        authorized_hosts: Option<&str>,
    ) -> Result<Self, BrowserError> {
        let robots = match robots {
            Some(value) if !value.trim().is_empty() => RobotsMode::parse(value)?,
            _ => RobotsMode::Enforce,
        };
        let mut config = Self {
            robots,
            authorized_hosts: BTreeSet::new(),
        };
        if let Some(value) = authorized_hosts {
            for raw in value.split(',') {
                let raw = raw.trim();
                if raw.is_empty() {
                    continue;
                }
                config
                    .authorized_hosts
                    .insert(normalize_configured_host(raw)?);
            }
        }
        Ok(config)
    }

    pub fn from_parts<I, S>(robots: RobotsMode, authorized_hosts: I) -> Result<Self, BrowserError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut config = Self {
            robots,
            authorized_hosts: BTreeSet::new(),
        };
        for raw in authorized_hosts {
            let value = raw.as_ref().trim();
            if value.is_empty() {
                continue;
            }
            config
                .authorized_hosts
                .insert(normalize_configured_host(value)?);
        }
        Ok(config)
    }

    pub fn robots_mode(&self) -> RobotsMode {
        self.robots
    }

    pub fn is_host_authorized(&self, host: &str) -> bool {
        let host = host.trim();
        let host = host.strip_suffix('.').unwrap_or(host);
        let normalized = host.to_ascii_lowercase();
        !normalized.is_empty() && self.authorized_hosts.contains(&normalized)
    }

    pub fn allows_override_for_host(&self, host: &str) -> bool {
        self.robots == RobotsMode::Off && self.is_host_authorized(host)
    }

    pub fn ensure_url_access(
        &self,
        policy: &PublisherPolicy,
        url: &Url,
    ) -> Result<(), BrowserError> {
        validate_publisher_url(policy, url)?;
        if matches!(policy.access, AutomatedAccess::Allowed) {
            return Ok(());
        }
        let host = normalized_host(url)?;
        if self.allows_override_for_host(&host) {
            Ok(())
        } else {
            policy.ensure_automated_access()
        }
    }
}

fn env_value(name: &str) -> Result<Option<String>, BrowserError> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(BrowserError::InvalidConfig(format!(
            "{name} 不是有效的 Unicode 文本"
        ))),
    }
}

fn normalize_configured_host(value: &str) -> Result<String, BrowserError> {
    let host = value.trim();
    let host = host.strip_suffix('.').unwrap_or(host);
    let valid = !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    if !valid {
        return Err(BrowserError::InvalidConfig(format!(
            "授权主机名无效：{value}（仅支持精确域名，不支持通配符、端口或路径）"
        )));
    }
    Ok(host.to_ascii_lowercase())
}
