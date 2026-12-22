use serde_json::json;

mod support;

use dailypaper_collector::{CollectorHttpError, HttpFetcher, HttpOptions};
use support::{MockResponse, MockServer};

fn fetcher(retries: u32) -> HttpFetcher {
    HttpFetcher::new(HttpOptions {
        timeout_seconds: 5,
        retries,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        user_agent: "DailyPaper-test".to_owned(),
    })
    .unwrap()
}

#[tokio::test]
async fn retries_transient_statuses_and_parses_json() {
    let server = MockServer::start(vec![
        MockResponse::text(503, "busy"),
        MockResponse::json(200, json!({"ok": true}).to_string()),
    ])
    .await;
    let value = fetcher(2)
        .get_json(&format!("{}/search", server.base_url))
        .await
        .unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn does_not_retry_client_errors_and_supports_post_get_fallback() {
    let server = MockServer::start(vec![
        MockResponse::text(404, "missing"),
        MockResponse::text(405, "method"),
        MockResponse::json(200, json!({"result": []}).to_string()),
    ])
    .await;
    let error = fetcher(2)
        .get_json(&format!("{}/missing", server.base_url))
        .await
        .unwrap_err();
    assert_eq!(error, CollectorHttpError::Status(404));
    assert_eq!(server.requests().len(), 1);

    let form = vec![("db".to_owned(), "pubmed".to_owned())];
    let value = fetcher(0)
        .post_form_json_with_get_fallback(&format!("{}/esearch", server.base_url), &form)
        .await
        .unwrap();
    assert_eq!(value["result"], json!([]));
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1].method, "POST");
    assert!(requests[1].body.contains("db=pubmed"));
    assert_eq!(requests[2].method, "GET");
    assert!(requests[2].target.contains("db=pubmed"));
}

#[tokio::test]
async fn returns_safe_errors_for_network_and_invalid_json() {
    let server = MockServer::start(vec![MockResponse::text(200, "not json")]).await;
    assert_eq!(
        fetcher(0)
            .get_json(&format!("{}/bad", server.base_url))
            .await
            .unwrap_err(),
        CollectorHttpError::InvalidResponse
    );
    assert_eq!(
        fetcher(0)
            .get_text("http://127.0.0.1:1/unreachable")
            .await
            .unwrap_err(),
        CollectorHttpError::Network
    );
}
