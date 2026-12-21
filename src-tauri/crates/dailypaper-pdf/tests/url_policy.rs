use dailypaper_pdf::{MAX_URL_LENGTH, is_safe_url};

#[test]
fn accepts_public_http_urls_without_credentials() {
    assert!(is_safe_url("https://example.org/paper.pdf"));
    assert!(is_safe_url("http://8.8.8.8/files/paper.pdf"));
    assert!(is_safe_url("https://europepmc.org/articles/PMC123"));
}

#[test]
fn rejects_unsafe_schemes_credentials_and_local_hosts() {
    for url in [
        "",
        "ftp://example.org/paper.pdf",
        "file:///etc/passwd",
        "https://user:pass@example.org/paper.pdf",
        "https://user@example.org/paper.pdf",
        "http://localhost/paper.pdf",
        "http://127.0.0.1/paper.pdf",
        "http://10.0.0.1/paper.pdf",
        "http://192.168.1.10/paper.pdf",
        "http://169.254.169.254/latest",
        "http://172.16.0.1/paper.pdf",
        "http://[::1]/paper.pdf",
        "http://0.0.0.0/paper.pdf",
        "https://printer.local/paper.pdf",
        "not a url",
    ] {
        assert!(!is_safe_url(url), "{url}");
    }
    let long_url = format!("https://example.org/{}", "a".repeat(MAX_URL_LENGTH));
    assert!(!is_safe_url(&long_url));
}
