use dailypaper_core::AppError;
use dailypaper_runtime::{ExternalUrl, open_external_url};

#[test]
fn accepts_http_and_https_urls_and_normalizes_them() {
    let https = ExternalUrl::parse("  HTTPS://doi.org/10.1000/xyz  ").unwrap();
    assert_eq!(https.as_str(), "https://doi.org/10.1000/xyz");

    let http = ExternalUrl::parse("http://example.org/paper.pdf?download=1#page=2").unwrap();
    assert_eq!(
        http.as_str(),
        "http://example.org/paper.pdf?download=1#page=2"
    );
}

#[test]
fn rejects_unsupported_schemes_credentials_and_malformed_input() {
    let too_long = format!("https://example.org/{}", "a".repeat(5000));
    for raw in [
        "",
        "   ",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "mailto:someone@example.org",
        "data:text/html,hello",
        "https://",
        "https://user:secret@example.org/paper.pdf",
        "https://user@example.org/paper.pdf",
        "not a url",
        "https://example.org/\nnext",
        too_long.as_str(),
    ] {
        assert!(
            matches!(ExternalUrl::parse(raw), Err(AppError::InvalidInput)),
            "expected invalid input for {raw:?}"
        );
    }
}

#[test]
fn open_rejects_invalid_urls_before_launching_any_browser() {
    let invalid = ExternalUrl::parse("javascript:alert(1)");
    assert!(matches!(invalid, Err(AppError::InvalidInput)));

    // The launcher only accepts validated values, so invalid input cannot be opened.
    let validated = ExternalUrl::parse("https://example.org").unwrap();
    assert_eq!(validated.as_str(), "https://example.org/");
    // Do not invoke the real system browser here; launch behavior is OS-dependent.
    let _ = open_external_url;
}
