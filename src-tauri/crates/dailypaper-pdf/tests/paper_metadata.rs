mod support;

use dailypaper_pdf::{
    CrossrefEndpoints, extract_doi, lookup_metadata_by_doi_with_endpoints,
    lookup_metadata_by_query_with_endpoints,
};
use serde_json::json;
use support::{MockResponse, MockServer};

fn endpoints(server: &MockServer) -> CrossrefEndpoints {
    CrossrefEndpoints {
        works: format!("{}/works", server.base_url),
        mailto: "tests@example.org".to_owned(),
    }
}

#[tokio::test]
async fn parses_crossref_doi_metadata_and_markup_abstract() {
    let server = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "message": {
                "DOI": "10.1000/ABC.1",
                "title": ["A Flower Paper"],
                "author": [
                    {"given": "Ada", "family": "Lovelace"},
                    {"name": "Consortium"}
                ],
                "container-title": ["Journal of Flowers"],
                "volume": "42",
                "issue": "2",
                "page": "101-120",
                "published-print": {"date-parts": [[2025, 3, 4]]},
                "abstract": "<jats:p>Hello <jats:italic>world</jats:italic> &amp; friends.</jats:p>",
                "URL": "https://example.org/paper",
                "subject": ["Botany", "Genomics"]
            }
        })
        .to_string(),
    )])
    .await;
    let lookup =
        lookup_metadata_by_doi_with_endpoints("https://doi.org/10.1000/ABC.1", &endpoints(&server))
            .await;
    assert!(lookup.ok);
    assert!(lookup.found);
    let metadata = lookup.metadata.unwrap();
    assert_eq!(metadata.doi, "10.1000/abc.1");
    assert_eq!(metadata.title, "A Flower Paper");
    assert_eq!(metadata.authors, vec!["Ada Lovelace", "Consortium"]);
    assert_eq!(metadata.journal, "Journal of Flowers");
    assert_eq!(metadata.published, "2025-03-04");
    assert_eq!(
        metadata.abstract_text.as_deref(),
        Some("Hello world & friends.")
    );
    assert_eq!(metadata.url.as_deref(), Some("https://example.org/paper"));
    assert_eq!(metadata.keywords, vec!["Botany", "Genomics"]);
    assert_eq!(metadata.volume, "42");
    assert_eq!(metadata.issue, "2");
    assert_eq!(metadata.pages, "101-120");
}

#[tokio::test]
async fn handles_missing_doi_and_searches_by_query() {
    let not_found = MockServer::start(vec![MockResponse::text(404, "text/plain", "missing")]).await;
    let missing =
        lookup_metadata_by_doi_with_endpoints("10.1000/missing", &endpoints(&not_found)).await;
    assert!(missing.ok);
    assert!(!missing.found);
    assert!(missing.metadata.is_none());

    let server = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "message": {
                "items": [{
                    "DOI": "10.1000/search",
                    "title": ["Search Result"],
                    "author": [{"given": "Grace", "family": "Hopper"}],
                    "issued": {"date-parts": [[2024]]}
                }]
            }
        })
        .to_string(),
    )])
    .await;
    let found =
        lookup_metadata_by_query_with_endpoints("Search Result Hopper", &endpoints(&server)).await;
    assert!(found.ok);
    assert!(found.found);
    let metadata = found.metadata.unwrap();
    assert_eq!(metadata.title, "Search Result");
    assert_eq!(metadata.published, "2024");
    assert_eq!(metadata.authors, vec!["Grace Hopper"]);
}

#[tokio::test]
async fn surfaces_safe_network_errors() {
    let server = MockServer::start(vec![MockResponse::text(503, "text/plain", "down")]).await;
    let result = lookup_metadata_by_doi_with_endpoints("10.1000/error", &endpoints(&server)).await;
    assert!(!result.ok);
    assert!(!result.found);
    assert!(result.error.is_some());
}

#[test]
fn extracts_doi_from_metadata_text() {
    assert_eq!(
        extract_doi("Title doi:10.1038/s41586-020-2649-2.").as_deref(),
        Some("10.1038/s41586-020-2649-2")
    );
    assert_eq!(
        extract_doi("https://doi.org/10.1101/2025.01.01.000001").as_deref(),
        Some("10.1101/2025.01.01.000001")
    );
    assert_eq!(extract_doi("no identifier here"), None);
}
