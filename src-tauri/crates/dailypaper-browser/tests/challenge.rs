use dailypaper_browser::{ChallengeInput, ChallengeKind, detect_challenge};

fn input<'a>(html: &'a str, title: &'a str) -> ChallengeInput<'a> {
    ChallengeInput {
        final_url: "https://www.mdpi.com/2073-4425/18/1/48",
        title,
        html,
        has_password_field: false,
        has_captcha_widget: false,
        has_content: false,
    }
}

#[test]
fn detects_cloudflare_challenges() {
    let detection = detect_challenge(&input(
        "<html><body><div id=\"cf-challenge-running\">Checking your browser before accessing</div></body></html>",
        "Just a moment...",
    ))
    .unwrap();
    assert_eq!(detection.kind, ChallengeKind::Cloudflare);
    assert_eq!(detection.retry_after_seconds, 300);
}

#[test]
fn cloudflare_runtime_marker_does_not_reject_loaded_content() {
    let mut page = input(
        "<script src=\"/cdn-cgi/challenge-platform/h/b/orchestrate\"></script><article>Real content</article>",
        "Real article",
    );
    page.has_content = true;
    assert!(detect_challenge(&page).is_none());
}

#[test]
fn detects_captcha_login_access_denied_and_rate_limit() {
    let mut captcha = input("<div class=\"g-recaptcha\"></div>", "Verification");
    assert_eq!(
        detect_challenge(&captcha).unwrap().kind,
        ChallengeKind::Captcha
    );
    captcha.has_captcha_widget = true;
    assert_eq!(
        detect_challenge(&captcha).unwrap().kind,
        ChallengeKind::Captcha
    );

    let mut login = input("<form><input type=\"password\"></form>", "Sign in");
    login.has_password_field = true;
    assert_eq!(
        detect_challenge(&login).unwrap().kind,
        ChallengeKind::LoginRequired
    );

    assert_eq!(
        detect_challenge(&input("<p>403 Forbidden</p>", "403 Forbidden"))
            .unwrap()
            .kind,
        ChallengeKind::AccessDenied
    );
    assert_eq!(
        detect_challenge(&input("<p>Too Many Requests</p>", "429"))
            .unwrap()
            .kind,
        ChallengeKind::RateLimited
    );
}

#[test]
fn real_content_with_denied_terms_is_not_a_challenge() {
    let mut page = input(
        "<article>References: access denied errors are reported in the appendix. Too many requests are discussed.</article>",
        "Research article",
    );
    page.has_content = true;
    assert!(detect_challenge(&page).is_none());
}

#[test]
fn normal_page_is_not_a_challenge() {
    assert!(
        detect_challenge(&input(
            "<html><title>Article</title><body>Paper</body></html>",
            "Article"
        ))
        .is_none()
    );
}
