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
    assert!(best.ok);
    assert!(best.is_oa);
    assert_eq!(
        best.pdf_url.as_deref(),
        Some("https://example.org/best.pdf")
    );
    assert_eq!(best.oa_url.as_deref(), Some("https://example.org/landing"));
    assert_eq!(best.source.as_deref(), Some("OpenAlex"));
    assert_eq!(best.error, None);

    let from_locations = lookup_open_access_with_endpoints("10.1000/def", &targets).await;
    assert!(from_locations.ok);
    assert!(from_locations.is_oa);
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
    assert!(first.ok);
    assert!(first.is_oa);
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
    assert!(second.ok);
    assert_eq!(second.pdf_url, None);
    assert_eq!(
        second.oa_url.as_deref(),
        Some("https://example.org/best-page")
    );
    assert_eq!(second.source.as_deref(), Some("Unpaywall"));
}

#[tokio::test]
async fn merges_all_locations_and_prefers_publisher_pdf_over_preprints() {
    let openalex = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "open_access": {"is_oa": true},
            "best_oa_location": {
                "pdf_url": "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf",
                "landing_page_url": "https://www.biorxiv.org/content/10.1101/2026.01.01.1",
                "version": "submittedVersion",
                "source": {"display_name": "bioRxiv", "type": "repository"}
            },
            "locations": [
                {
                    "pdf_url": "https://arxiv.org/pdf/2601.00001",
                    "landing_page_url": "https://arxiv.org/abs/2601.00001",
                    "version": "submittedVersion",
                    "source": {"display_name": "arXiv", "type": "repository"}
                }
            ]
        })
        .to_string(),
    )])
    .await;
    let unpaywall = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "is_oa": true,
            "best_oa_location": {
                "url_for_pdf": "https://www.nature.com/articles/s41586-026-0001-1.pdf",
                "url_for_landing_page": "https://www.nature.com/articles/s41586-026-0001-1",
                "journal_name": "Nature",
                "host_type": "publisher",
                "version": "publishedVersion"
            },
            "oa_locations": [
                {
                    "url_for_pdf": "https://repository.example.edu/accepted.pdf",
                    "url_for_landing_page": "https://repository.example.edu/items/1",
                    "journal_name": "Nature",
                    "host_type": "repository",
                    "version": "acceptedVersion"
                }
            ]
        })
        .to_string(),
    )])
    .await;
    let targets = endpoints(&openalex.base_url, &unpaywall.base_url);

    let result = lookup_open_access_with_endpoints("10.1038/s41586-026-0001-1", &targets).await;
    assert!(result.ok);
    assert!(result.is_oa);
    assert_eq!(
        result.pdf_url.as_deref(),
        Some("https://www.nature.com/articles/s41586-026-0001-1.pdf")
    );
    assert_eq!(
        result.oa_url.as_deref(),
        Some("https://www.nature.com/articles/s41586-026-0001-1")
    );
    assert_eq!(result.source.as_deref(), Some("Unpaywall"));
    assert_eq!(result.candidates.len(), 4);
    assert_eq!(
        result.candidates[0].url,
        "https://www.nature.com/articles/s41586-026-0001-1.pdf"
    );
    assert!(!result.candidates[0].is_preprint);
    assert!(
        result
            .candidates
            .iter()
            .any(|candidate| { candidate.url == "https://repository.example.edu/accepted.pdf" })
    );
    let preprint_index = result
        .candidates
        .iter()
        .position(|candidate| candidate.is_preprint)
        .expect("preprint candidate");
    let repository_index = result
        .candidates
        .iter()
        .position(|candidate| candidate.url == "https://repository.example.edu/accepted.pdf")
        .expect("repository candidate");
    assert!(preprint_index > repository_index);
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
