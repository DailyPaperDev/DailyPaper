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
        openalex: format!("{}/openalex/works", server.base_url),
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
                    {"given": "Ada", "family": "Lovelace", "ORCID": "https://orcid.org/0000-0002-1825-0097"},
                    {"name": "Consortium"}
                ],
                "container-title": ["Journal of Flowers"],
                "ISSN": ["1234-5678", "8765-4321"],
                "publisher": "Flower Press",
                "type": "journal-article",
                "language": "en",
                "volume": "42",
                "issue": "2",
                "page": "101-120",
                "published-print": {"date-parts": [[2025, 3, 4]]},
                "published-online": {"date-parts": [[2025, 2, 20]]},
                "abstract": "<jats:p>Hello <jats:italic>world</jats:italic> &amp; friends.</jats:p>",
                "URL": "https://example.org/paper",
                "subject": ["Botany", "Genomics"],
                "reference": [
                    {
                        "key": "ref-1",
                        "DOI": "10.1000/ref.1",
                        "author": "A Author",
                        "journal-title": "Reference Journal",
                        "year": "2020",
                        "volume": "9",
                        "issue": "1",
                        "first-page": "10",
                        "last-page": "20",
                        "unstructured": "Author, A. Reference work. Reference Journal 9, 10–20 (2020)."
                    }
                ]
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
    assert_eq!(metadata.issn, "1234-5678, 8765-4321");
    assert_eq!(metadata.publisher, "Flower Press");
    assert_eq!(metadata.article_type, "journal-article");
    assert_eq!(metadata.language, "en");
    assert_eq!(metadata.published_online, "2025-02-20");
    assert_eq!(metadata.published_print, "2025-03-04");
    assert_eq!(metadata.author_links.len(), 1);
    assert_eq!(metadata.author_links[0].name, "Ada Lovelace");
    assert_eq!(
        metadata.author_links[0].url,
        "https://orcid.org/0000-0002-1825-0097"
    );
    assert_eq!(metadata.references.len(), 1);
    let reference = &metadata.references[0];
    assert_eq!(reference.key, "ref-1");
    assert_eq!(reference.doi, "10.1000/ref.1");
    assert_eq!(reference.title, "Reference work");
    assert_eq!(reference.author, "A Author");
    assert_eq!(reference.journal, "Reference Journal");
    assert_eq!(reference.year, "2020");
    assert_eq!(reference.volume, "9");
    assert_eq!(reference.issue, "1");
    assert_eq!(reference.pages, "10-20");
    assert_eq!(
        reference.unstructured,
        "Author, A. Reference work. Reference Journal 9, 10–20 (2020)."
    );
    assert_eq!(reference.url, "https://doi.org/10.1000/ref.1");
}

#[tokio::test]
async fn extracts_reference_titles_from_crossref_unstructured_citations() {
    let server = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "message": {
                "DOI": "10.1000/refs",
                "title": ["Reference collection paper"],
                "reference": [
                    {
                        "key": "a",
                        "DOI": "10.1/a",
                        "journal-title": "Science",
                        "unstructured": "Ståhl, P. L. et al. Visualization and analysis of gene expression in tissue sections by spatial transcriptomics. Science 353, 78–82 (2016)."
                    },
                    {
                        "key": "b",
                        "article-title": "Explicit Reference Title",
                        "journal-title": "Cell",
                        "unstructured": "Unstructured fallback must not override article-title."
                    },
                    {
                        "key": "c",
                        "DOI": "10.1/c",
                        "journal-title": "Nat. Rev. Genet.",
                        "unstructured": "Vogel, C. & Marcotte, E. M. Insights into the regulation of protein abundance from proteomic and transcriptomic analyses. Nat. Rev. Genet. 13, 227–232 (2012)."
                    },
                    {
                        "key": "d",
                        "DOI": "10.1/d",
                        "journal-title": "Science",
                        "unstructured": "Chen, K. H., Boettiger, A. N., Moffitt, J. R., Wang, S. & Zhuang, X. RNA imaging. Spatially resolved, highly multiplexed RNA profiling in single cells. Science 348, aaa6090 (2015)."
                    },
                    {
                        "key": "e",
                        "journal-title": "Cell",
                        "unstructured": "Zeng, H. What is a cell type and how to define it? Cell 185, 2739–2755 (2022)."
                    },
                    {
                        "key": "f",
                        "journal-title": "Nature",
                        "unstructured": "The Tabula Muris Consortium. A single-cell transcriptomic atlas characterizes ageing tissues in the mouse. Nature 583, 590–595 (2020)."
                    }
                ]
            }
        })
        .to_string(),
    )])
    .await;
    let lookup = lookup_metadata_by_doi_with_endpoints("10.1000/refs", &endpoints(&server)).await;
    assert!(lookup.ok);
    let metadata = lookup.metadata.unwrap();
    let references = metadata.references;
    assert_eq!(references.len(), 6);
    assert_eq!(
        references[0].title,
        "Visualization and analysis of gene expression in tissue sections by spatial transcriptomics"
    );
    assert_eq!(references[0].journal, "Science");
    assert_eq!(references[1].title, "Explicit Reference Title");
    assert_eq!(references[1].journal, "Cell");
    assert_eq!(
        references[2].title,
        "Insights into the regulation of protein abundance from proteomic and transcriptomic analyses"
    );
    assert_eq!(references[2].journal, "Nat. Rev. Genet.");
    assert_eq!(
        references[3].title,
        "RNA imaging. Spatially resolved, highly multiplexed RNA profiling in single cells"
    );
    assert_eq!(
        references[4].title,
        "What is a cell type and how to define it?"
    );
    assert_eq!(references[4].journal, "Cell");
    assert_eq!(
        references[5].title,
        "A single-cell transcriptomic atlas characterizes ageing tissues in the mouse"
    );
    assert_eq!(references[5].journal, "Nature");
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

#[tokio::test]
async fn falls_back_to_openalex_when_crossref_is_rate_limited() {
    let server = MockServer::start(vec![
        MockResponse::text(429, "text/plain", "rate limited"),
        MockResponse::json(
            200,
            json!({
                "doi": "https://doi.org/10.1000/oa.1",
                "title": "OpenAlex Paper",
                "authorships": [
                    {"author": {"display_name": "Ada Lovelace", "orcid": "https://orcid.org/0000-0002-1825-0097"}},
                    {"author": {"display_name": "Grace Hopper"}}
                ],
                "primary_location": {
                    "landing_page_url": "https://example.org/oa-paper",
                    "source": {
                        "display_name": "Journal of OpenAlex",
                        "issn": ["1111-2222", "3333-4444"],
                        "host_organization_name": "OpenAlex Press"
                    }
                },
                "type": "article",
                "language": "en",
                "publication_date": "2025-03-04",
                "biblio": {
                    "volume": "12",
                    "issue": "3",
                    "first_page": "10",
                    "last_page": "20"
                },
                "abstract_inverted_index": {
                    "Hello": [0],
                    "world": [1]
                },
                "keywords": [{"display_name": "Botany"}],
                "referenced_works": ["https://openalex.org/W1", "https://openalex.org/W2"]
            })
            .to_string(),
        ),
    ])
    .await;
    let lookup = lookup_metadata_by_doi_with_endpoints("10.1000/OA.1", &endpoints(&server)).await;
    assert!(lookup.ok);
    assert!(lookup.found);
    assert_eq!(lookup.source.as_deref(), Some("OpenAlex"));
    let metadata = lookup.metadata.unwrap();
    assert_eq!(metadata.doi, "10.1000/oa.1");
    assert_eq!(metadata.title, "OpenAlex Paper");
    assert_eq!(metadata.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(metadata.journal, "Journal of OpenAlex");
    assert_eq!(metadata.published, "2025-03-04");
    assert_eq!(metadata.volume, "12");
    assert_eq!(metadata.issue, "3");
    assert_eq!(metadata.pages, "10-20");
    assert_eq!(metadata.abstract_text.as_deref(), Some("Hello world"));
    assert_eq!(
        metadata.url.as_deref(),
        Some("https://example.org/oa-paper")
    );
    assert_eq!(metadata.keywords, vec!["Botany"]);
    assert_eq!(metadata.issn, "1111-2222, 3333-4444");
    assert_eq!(metadata.publisher, "OpenAlex Press");
    assert_eq!(metadata.article_type, "article");
    assert_eq!(metadata.language, "en");
    assert_eq!(metadata.author_links.len(), 1);
    assert_eq!(metadata.author_links[0].name, "Ada Lovelace");
    assert_eq!(
        metadata.author_links[0].url,
        "https://orcid.org/0000-0002-1825-0097"
    );
    assert_eq!(metadata.references.len(), 2);
    assert_eq!(metadata.references[0].url, "https://openalex.org/W1");
}

#[tokio::test]
async fn falls_back_to_openalex_search_when_crossref_is_unavailable() {
    let server = MockServer::start(vec![
        MockResponse::text(503, "text/plain", "down"),
        MockResponse::json(
            200,
            json!({
                "results": [{
                    "doi": "https://doi.org/10.1000/search-oa",
                    "title": "Search Fallback",
                    "authorships": [{"author": {"display_name": "Alan Turing"}}],
                    "publication_year": 2024
                }]
            })
            .to_string(),
        ),
    ])
    .await;
    let found =
        lookup_metadata_by_query_with_endpoints("Search Fallback Turing", &endpoints(&server))
            .await;
    assert!(found.ok);
    assert!(found.found);
    assert_eq!(found.source.as_deref(), Some("OpenAlex"));
    let metadata = found.metadata.unwrap();
    assert_eq!(metadata.doi, "10.1000/search-oa");
    assert_eq!(metadata.title, "Search Fallback");
    assert_eq!(metadata.authors, vec!["Alan Turing"]);
    assert_eq!(metadata.published, "2024");
    assert_eq!(
        metadata.url.as_deref(),
        Some("https://doi.org/10.1000/search-oa")
    );
}

#[tokio::test]
async fn reports_primary_crossref_error_when_fallback_also_fails() {
    let server = MockServer::start(vec![
        MockResponse::text(429, "text/plain", "rate limited"),
        MockResponse::text(503, "text/plain", "down"),
    ])
    .await;
    let result = lookup_metadata_by_doi_with_endpoints("10.1000/error", &endpoints(&server)).await;
    assert!(!result.ok);
    assert!(!result.found);
    assert_eq!(
        result.error.as_deref(),
        Some("元信息服务暂时不可用，请稍后重试")
    );
}

#[test]
fn default_endpoints_omit_placeholder_mailto() {
    let endpoints = CrossrefEndpoints::default();
    assert_eq!(endpoints.works, "https://api.crossref.org/works");
    assert_eq!(endpoints.openalex, "https://api.openalex.org/works");
    assert!(endpoints.mailto.is_empty());
}
