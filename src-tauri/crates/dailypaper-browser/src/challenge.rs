use crate::ChallengeKind;

const CLOUDFLARE_RETRY_SECONDS: u64 = 5 * 60;
const CAPTCHA_RETRY_SECONDS: u64 = 15 * 60;
const LOGIN_RETRY_SECONDS: u64 = 30 * 60;
const ACCESS_DENIED_RETRY_SECONDS: u64 = 15 * 60;
const RATE_LIMIT_RETRY_SECONDS: u64 = 2 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChallengeDetection {
    pub kind: ChallengeKind,
    pub detail: &'static str,
    pub retry_after_seconds: u64,
}

pub struct ChallengeInput<'a> {
    pub final_url: &'a str,
    pub title: &'a str,
    pub html: &'a str,
    pub has_password_field: bool,
    pub has_captcha_widget: bool,
    pub has_content: bool,
}

pub fn detect_challenge(input: &ChallengeInput<'_>) -> Option<ChallengeDetection> {
    let title = input.title.trim().to_ascii_lowercase();
    let url = input.final_url.to_ascii_lowercase();

    let cloudflare_marker = contains_any_ascii_ci(
        input.html,
        &[
            "cf-browser-verification",
            "cf-challenge-running",
            "challenge-platform/h/b/orchestrate",
            "__cf_chl_",
            "/cdn-cgi/challenge-platform",
            "checking your browser before accessing",
        ],
    ) || url.contains("/cdn-cgi/challenge-platform")
        || url.contains("__cf_chl_");
    let cloudflare_title = title.contains("attention required")
        || title.starts_with("just a moment")
        || title.contains("checking your browser");
    if cloudflare_title || (!input.has_content && cloudflare_marker) {
        return Some(ChallengeDetection {
            kind: ChallengeKind::Cloudflare,
            detail: "Cloudflare challenge",
            retry_after_seconds: CLOUDFLARE_RETRY_SECONDS,
        });
    }

    let captcha_marker = contains_any_ascii_ci(
        input.html,
        &[
            "g-recaptcha",
            "h-captcha",
            "cf-turnstile",
            "verify you are human",
            "confirm you are not a robot",
        ],
    );
    if !input.has_content
        && (input.has_captcha_widget
            || captcha_marker
            || title.contains("captcha")
            || url.contains("/captcha"))
    {
        return Some(ChallengeDetection {
            kind: ChallengeKind::Captcha,
            detail: "CAPTCHA verification",
            retry_after_seconds: CAPTCHA_RETRY_SECONDS,
        });
    }

    let login_title = title.contains("sign in")
        || title.contains("signin")
        || title.contains("log in")
        || title.contains("login")
        || title.contains("登录");
    let login_url = url.contains("/login")
        || url.contains("/signin")
        || url.contains("/auth/")
        || url.contains("/account/login");
    if !input.has_content && input.has_password_field && (login_title || login_url) {
        return Some(ChallengeDetection {
            kind: ChallengeKind::LoginRequired,
            detail: "authentication required",
            retry_after_seconds: LOGIN_RETRY_SECONDS,
        });
    }

    let access_denied = !input.has_content
        && (title.contains("403 forbidden")
            || title.contains("access denied")
            || title.contains("request blocked")
            || contains_any_ascii_ci(
                input.html,
                &[
                    "you don't have permission to access",
                    "error 403",
                    "403 forbidden",
                    "access denied",
                ],
            ));
    if access_denied {
        return Some(ChallengeDetection {
            kind: ChallengeKind::AccessDenied,
            detail: "access denied",
            retry_after_seconds: ACCESS_DENIED_RETRY_SECONDS,
        });
    }

    let rate_limited = !input.has_content
        && (title.contains("429")
            || title.contains("too many requests")
            || contains_any_ascii_ci(input.html, &["too many requests", "rate limit exceeded"]));
    if rate_limited {
        return Some(ChallengeDetection {
            kind: ChallengeKind::RateLimited,
            detail: "upstream rate limit",
            retry_after_seconds: RATE_LIMIT_RETRY_SECONDS,
        });
    }

    None
}

fn contains_any_ascii_ci(haystack: &str, needles: &[&str]) -> bool {
    needles
        .iter()
        .any(|needle| contains_ascii_ci(haystack, needle))
}

fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.len() > haystack.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}
