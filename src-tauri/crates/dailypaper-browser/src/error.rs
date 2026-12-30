use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeKind {
    Cloudflare,
    Captcha,
    LoginRequired,
    AccessDenied,
    RateLimited,
}

impl ChallengeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cloudflare => "cloudflare",
            Self::Captcha => "captcha",
            Self::LoginRequired => "login_required",
            Self::AccessDenied => "access_denied",
            Self::RateLimited => "rate_limited",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BrowserError {
    #[error("不支持的发布商：{0}")]
    UnknownPublisher(String),
    #[error("无效的浏览器采集模式：{0}（可选：article、list、journal）")]
    InvalidMode(String),
    #[error("无效的浏览器采集配置：{0}")]
    InvalidConfig(String),
    #[error("URL 格式无效：{0}")]
    InvalidUrl(String),
    #[error("不支持 URL scheme：{0}")]
    UnsupportedScheme(String),
    #[error("URL 不属于 {publisher} 允许的域名：{host}")]
    HostNotAllowed {
        publisher: &'static str,
        host: String,
    },
    #[error("策略禁止自动访问 {publisher}：{reason}；{alternative}")]
    PolicyDenied {
        publisher: &'static str,
        reason: &'static str,
        alternative: &'static str,
    },
    #[error("检测到访问挑战（{}）：{url}，请在 {retry_after_seconds} 秒后重试", kind.as_str())]
    Challenge {
        kind: ChallengeKind,
        url: String,
        retry_after_seconds: u64,
    },
    #[error("页面加载超时：{0}")]
    LoadTimeout(String),
    #[error("页面提取超时：{0}")]
    ExtractTimeout(String),
    #[error("页面提取失败：{0}")]
    Extract(String),
    #[error("浏览器 WebView 错误：{0}")]
    Window(String),
    #[error("页面内容为空：{0}")]
    EmptyPage(String),
    #[error("采集请求处于冷却期，请 {0} 秒后重试")]
    Cooldown(u64),
    #[error("缓存错误：{0}")]
    Cache(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Url(#[from] url::ParseError),
}
