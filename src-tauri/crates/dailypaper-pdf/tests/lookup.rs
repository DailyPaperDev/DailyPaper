mod support;

use dailypaper_pdf::{OpenAccessEndpoints, lookup_open_access_with_endpoints};
use serde_json::json;
use support::{MockResponse, MockServer};

fn endpoints(openalex: &str, unpaywall: &str) -> OpenAccessEndpoints {
    OpenAccessEndpoints {
        openalex: format!("{openalex}/works/https://doi.org/"),
        unpaywall: format!("{unpaywall}/v2/"),
        mailto: "research@example.org".to_owned(),
    }
}

#[tokio::test]
async fn prefers_openalex_pdf_links_and_falls_back_to_location_lists() {
    let unpaywall = MockServer::start(Vec::new()).await;
    let openalex = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {
                    "pdf_url": "https://example.org/best.pdf",
                    "landing_page_url": "https://example.org/landing"
                },
                "locations": []
            })
            .to_string(),
        ),
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {},
                "locations": [
                    {"pdf_url": null, "landing_page_url": "https://example.org/landing-first"},
                    {"pdf_url": "ftp://example.org/bad.pdf", "landing_page_url": null},
                    {"pdf_url": "https://example.org/from-list.pdf", "landing_page_url": "https://example.org/landing-second"}
                ]
            })
            .to_string(),
        ),
    ])
    .await;
    let targets = endpoints(&openalex.base_url, &unpaywall.base_url);

    let best = lookup_open_access_with_endpoints("10.1000/abc", &targets).await;
    assert_eq!(best.ok, true);
    assert_eq!(best.is_oa, true);
    assert_eq!(
        best.pdf_url.as_deref(),
        Some("https://example.org/best.pdf")
    );
    assert_eq!(best.oa_url.as_deref(), Some("https://example.org/landing"));
    assert_eq!(best.source.as_deref(), Some("OpenAlex"));
    assert_eq!(best.error, None);

    let from_locations = lookup_open_access_with_endpoints("10.1000/def", &targets).await;
    assert_eq!(from_locations.ok, true);
    assert_eq!(from_locations.is_oa, true);
    assert_eq!(
        from_locations.pdf_url.as_deref(),
        Some("https://example.org/from-list.pdf")
    );
    assert_eq!(
        from_locations.oa_url.as_deref(),
        Some("https://example.org/landing-first")
    );
    assert_eq!(from_locations.source.as_deref(), Some("OpenAlex"));
}

#[tokio::test]
async fn falls_back_to_unpaywall_when_openalex_has_no_links_or_404s() {
    let openalex = MockServer::start(vec![
        MockResponse::text(404, "text/plain", "not found"),
        MockResponse::json(
            200,
            json!({"open_access": {"is_oa": false}, "locations": []}).to_string(),
        ),
    ])
    .await;
    let unpaywall = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({
                "is_oa": true,
                "best_oa_location": {
                    "url_for_pdf": "https://example.org/unpaywall.pdf",
                    "url_for_landing_page": "https://example.org/unpaywall-landing",
                    "url": "https://example.org/ignored"
                }
            })
            .to_string(),
        ),
        MockResponse::json(
            200,
            json!({
                "is_oa": true,
                "best_oa_location": {
                    "url_for_pdf": null,
                    "url_for_landing_page": null,
                    "url": "https://example.org/best-page"
                }
            })
            .to_string(),
        ),
    ])
    .await;
    let targets = endpoints(&openalex.base_url, &unpaywall.base_url);

    let first = lookup_open_access_with_endpoints("10.1000/missing", &targets).await;
    assert_eq!(first.ok, true);
    assert_eq!(first.is_oa, true);
    assert_eq!(
        first.pdf_url.as_deref(),
        Some("https://example.org/unpaywall.pdf")
    );
    assert_eq!(
        first.oa_url.as_deref(),
        Some("https://example.org/unpaywall-landing")
    );
    assert_eq!(first.source.as_deref(), Some("Unpaywall"));

    let second = lookup_open_access_with_endpoints("10.1000/landing", &targets).await;
    assert_eq!(second.ok, true);
    assert_eq!(second.pdf_url, None);
    assert_eq!(
        second.oa_url.as_deref(),
        Some("https://example.org/best-page")
    );
    assert_eq!(second.source.as_deref(), Some("Unpaywall"));
}

#[tokio::test]
async fn returns_safe_unavailable_and_non_oa_results() {
    let unavailable_openalex = MockServer::start(vec![
        MockResponse::text(500, "text/plain", "upstream error"),
        MockResponse::json(200, json!({"open_access": {"is_oa": false}}).to_string()),
    ])
    .await;
    let unavailable_unpaywall = MockServer::start(vec![
        MockResponse::text(500, "text/plain", "upstream error"),
        MockResponse::text(404, "text/plain", "not found"),
    ])
    .await;
    let targets = endpoints(
        &unavailable_openalex.base_url,
        &unavailable_unpaywall.base_url,
    );

    let unavailable = lookup_open_access_with_endpoints("10.1000/down", &targets).await;
    assert!(!unavailable.ok);
    assert!(!unavailable.is_oa);
    assert!(unavailable.pdf_url.is_none());
    assert!(unavailable.oa_url.is_none());
    assert!(unavailable.source.is_none());
    assert_eq!(
        unavailable.error.as_deref(),
        Some("开放获取服务暂时不可用，请稍后重试")
    );

    let not_oa = lookup_open_access_with_endpoints("10.1000/closed", &targets).await;
    assert!(not_oa.ok);
    assert!(!not_oa.is_oa);
    assert_eq!(not_oa.source.as_deref(), Some("OpenAlex"));
    assert!(not_oa.pdf_url.is_none());
    assert!(not_oa.oa_url.is_none());
    assert_eq!(not_oa.error, None);
}
