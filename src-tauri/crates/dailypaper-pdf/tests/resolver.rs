mod support;

use dailypaper_pdf::{PdfErrorCategory, resolve_landing_page};
use support::{MockResponse, MockServer};

const PDF_BODY: &[u8] = b"%PDF-1.4\nresolved fixture\n%%EOF\n";

#[tokio::test]
async fn follows_meta_refresh_and_extracts_citation_pdf_url() {
    let server = MockServer::start(vec![
        MockResponse::html(
            200,
            "<html><head><meta http-equiv=\"refresh\" content=\"0; URL='/next'\"></head></html>",
        ),
        MockResponse::html(
            200,
            "<html><head><meta name=\"citation_pdf_url\" content=\"/files/paper.pdf\"></head></html>",
        ),
        MockResponse::pdf(200, PDF_BODY.to_vec()),
    ])
    .await;
    let landing = format!("{}/landing", server.base_url);

    let resolved = resolve_landing_page(&landing, false).await.unwrap();

    assert_eq!(resolved.page_url, format!("{}/next", server.base_url));
    assert_eq!(
        resolved.pdf_urls,
        vec![format!("{}/files/paper.pdf", server.base_url)]
    );
    assert_eq!(
        server
            .requests()
            .iter()
            .map(|request| request.path.as_str())
            .collect::<Vec<_>>(),
        vec!["/landing", "/next"]
    );
}

#[tokio::test]
async fn recognizes_pdf_served_as_octet_stream() {
    let server = MockServer::start(vec![MockResponse::text(
        200,
        "application/octet-stream",
        PDF_BODY.to_vec(),
    )])
    .await;

    let landing_url = format!("{}/direct", server.base_url);
    let resolved = resolve_landing_page(&landing_url, false).await.unwrap();

    assert_eq!(resolved.page_url, landing_url);
    assert_eq!(resolved.pdf_urls, vec![landing_url]);
}

#[tokio::test]
async fn reports_when_landing_page_has_no_pdf_link() {
    let server = MockServer::start(vec![MockResponse::html(
        200,
        "<html><body>No PDF here</body></html>",
    )])
    .await;

    let error = resolve_landing_page(&server.base_url, false)
        .await
        .unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Content);
}
