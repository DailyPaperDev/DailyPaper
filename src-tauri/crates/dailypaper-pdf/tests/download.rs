mod support;

use std::fs;

use tempfile::tempdir;

use dailypaper_pdf::{
    DOWNLOAD_TIMEOUT_SECONDS, download_pdf, download_pdf_with_policy,
    download_pdf_with_policy_and_referrer, redirect_allowed,
};
use dailypaper_pdf::{MAX_REDIRECTS, PdfErrorCategory};
use support::{MockResponse, MockServer};

const PDF_BODY: &[u8] = b"%PDF-1.4\n1 0 obj\nsynthetic fixture\n%%EOF\n";

#[test]
fn enforces_redirect_limit_and_target_safety() {
    assert!(redirect_allowed(1, "https://example.org/next.pdf", true));
    assert!(redirect_allowed(
        MAX_REDIRECTS as usize,
        "https://example.org/next.pdf",
        true
    ));
    assert!(!redirect_allowed(
        MAX_REDIRECTS as usize + 1,
        "https://example.org/next.pdf",
        true
    ));
    assert!(!redirect_allowed(1, "http://127.0.0.1/next.pdf", true));
    assert!(!redirect_allowed(
        1,
        "https://user:pw@example.org/next.pdf",
        true
    ));
    assert!(redirect_allowed(1, "http://127.0.0.1/next.pdf", false));
    const { assert!(DOWNLOAD_TIMEOUT_SECONDS >= 10) };
}

#[tokio::test]
async fn downloads_valid_pdf_atomically_without_size_cap() {
    let temp = tempdir().unwrap();
    let destination = temp.path().join("nested/pdfs/paper.pdf");
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let result = download_pdf_with_policy(
        &format!("{}/paper.pdf", server.base_url),
        &destination,
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.size, PDF_BODY.len() as u64);
    assert_eq!(fs::read(&destination).unwrap(), PDF_BODY);
    assert!(
        !fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .any(|entry| entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".part"))
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let large_body = {
        let mut body = b"%PDF-1.7\n".to_vec();
        body.resize(30 * 1024 * 1024 + 16, b'x');
        body.extend_from_slice(b"\n%%EOF\n");
        body
    };
    let large_destination = temp.path().join("large.pdf");
    let server = MockServer::start(vec![MockResponse::pdf(200, large_body.clone())]).await;
    let result = download_pdf_with_policy(
        &format!("{}/large.pdf", server.base_url),
        &large_destination,
        false,
    )
    .await
    .unwrap();
    assert_eq!(result.size, large_body.len() as u64);
    assert_eq!(fs::read(&large_destination).unwrap(), large_body);
}

#[tokio::test]
async fn sends_referrer_when_downloading_resolved_pdf() {
    let temp = tempdir().unwrap();
    let destination = temp.path().join("resolved.pdf");
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    let referrer = format!("{}/landing", server.base_url);

    download_pdf_with_policy_and_referrer(&pdf_url, &destination, false, Some(&referrer))
        .await
        .unwrap();

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/paper.pdf");
    assert_eq!(requests[0].header("referer"), Some(referrer.as_str()));
    assert_eq!(fs::read(&destination).unwrap(), PDF_BODY);
}

#[tokio::test]
async fn rejects_unsafe_urls_content_types_and_invalid_headers() {
    let temp = tempdir().unwrap();
    let destination = temp.path().join("pdfs/paper.pdf");
    let error = download_pdf("http://127.0.0.1/paper.pdf", &destination)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Url);
    assert!(!destination.exists());

    let server = MockServer::start(vec![
        MockResponse::text(
            200,
            "text/html; charset=utf-8",
            b"<html>nope</html>".to_vec(),
        ),
        MockResponse::text(200, "application/octet-stream", b"not a pdf".to_vec()),
        MockResponse::pdf(200, Vec::new()),
        MockResponse::pdf(503, b"unavailable".to_vec()),
    ])
    .await;
    let error = download_pdf_with_policy(&server.base_url, &destination, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::ContentType);
    assert!(!destination.exists());
    let error = download_pdf_with_policy(&server.base_url, &destination, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Content);
    assert!(!destination.exists());
    let error = download_pdf_with_policy(&server.base_url, &destination, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Content);
    let error = download_pdf_with_policy(&server.base_url, &destination, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Unknown);
    assert!(!destination.exists());
    assert_eq!(fs::read_dir(temp.path().join("pdfs")).unwrap().count(), 0);
}

#[tokio::test]
async fn failures_keep_existing_destination_intact() {
    let temp = tempdir().unwrap();
    let destination = temp.path().join("paper.pdf");
    fs::write(&destination, PDF_BODY).unwrap();
    let server = MockServer::start(vec![MockResponse::text(
        200,
        "text/html",
        b"<html>error</html>".to_vec(),
    )])
    .await;
    let error = download_pdf_with_policy(&server.base_url, &destination, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::ContentType);
    assert_eq!(fs::read(&destination).unwrap(), PDF_BODY);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);

    let unreachable = download_pdf_with_policy("http://127.0.0.1:1/paper.pdf", &destination, false)
        .await
        .unwrap_err();
    assert_eq!(unreachable.category, PdfErrorCategory::Unknown);
    assert_eq!(fs::read(&destination).unwrap(), PDF_BODY);
}
