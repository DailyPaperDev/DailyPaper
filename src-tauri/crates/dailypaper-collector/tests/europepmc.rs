use serde_json::json;

mod support;

use dailypaper_collector::{
    CollectRequest, CollectorConfig, EuropePmcProvider, HttpFetcher, HttpOptions, JournalGroups,
    SourceConfig, TagRule,
};
use support::{MockResponse, MockServer};

fn config(base_url: &str, issn: &[(&str, &str)]) -> CollectorConfig {
    let mut journal_issns = std::collections::BTreeMap::new();
    let mut core = Vec::new();
    for (journal, value) in issn {
        core.push((*journal).to_owned());
        journal_issns.insert(
            (*journal).to_owned(),
            value
                .split(',')
                .map(|item| item.trim().to_owned())
                .collect(),
        );
    }
    CollectorConfig {
        keywords: vec!["genome".to_owned(), "variant calling".to_owned()],
        journals: JournalGroups {
            core,
            extended: Vec::new(),
        },
        journal_issns,
        tag_rules: vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }],
        sources: std::collections::BTreeMap::from([(
            "europepmc".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: base_url.to_owned(),
            },
        )]),
        schedule: Default::default(),
        timeout_seconds: 5,
        retries: 0,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        max_per_source: 25,
        window_days: 7,
        min_abstract_chars: 40,
        contact_email: String::new(),
        user_agent: "DailyPaper-test".to_owned(),
    }
}

fn fetcher() -> HttpFetcher {
    HttpFetcher::new(HttpOptions {
        timeout_seconds: 5,
        retries: 0,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        user_agent: "DailyPaper-test".to_owned(),
    })
    .unwrap()
}

#[test]
fn builds_query_and_search_url_with_bounded_parameters() {
    let provider = EuropePmcProvider::new(config("https://epmc.example/search", &[]), fetcher());
    let query = provider.build_query("2026-12-13", "2026-12-21", "\"1234-5678\"");
    assert_eq!(
        query,
        "FIRST_PDATE:[2026-12-13 TO 2026-12-21] AND TITLE_ABS:(\"genome\" OR \"variant calling\") AND (\"1234-5678\")"
    );
    let url = provider.search_url(&query, 2, 50).unwrap();
    assert!(url.starts_with("https://epmc.example/search?"));
    assert!(url.contains("page=2"));
    assert!(url.contains("pageSize=50"));
    assert!(url.contains("resultType=core"));
    assert!(url.contains("sort=P_PDATE_D+desc"));
}

#[tokio::test]
async fn collects_candidates_with_preserved_source_metadata() {
    let abstract_text = "A long enough abstract describing nanopore genome variant calling methods and results for testing.";
    let payload = json!({
        "resultList": {
            "result": [
                {
                    "id": "PPR123",
                    "source": "PPR",
                    "pmid": "12345678",
                    "pmcid": "PMC999",
                    "title": "  Genome   paper  ",
                    "doi": "https://doi.org/10.1000/ABC.",
                    "journalTitle": "Nature",
                    "firstPublicationDate": "2026-12-19",
                    "abstractText": format!("<p>{abstract_text}</p>"),
                    "authorString": "Ada Lovelace, Grace Hopper",
                    "authorList": {
                        "author": [
                            {"fullName": "Ada Lovelace"},
                            {"firstName": "Grace", "lastName": "Hopper"},
                            {"collectiveName": "Consortium"}
                        ]
                    },
                    "journalInfo": {"journal": {"title": "Nature", "issn": "0028-0836"}},
                    "keywordList": {"keyword": ["nanopore", "long-read"]},
                    "isOpenAccess": "Y"
                },
                {
                    "id": "PPR2",
                    "title": "Untracked journal",
                    "doi": "10.1000/untracked",
                    "journalTitle": "Unknown Journal",
                    "firstPublicationDate": "2026-12-19",
                    "abstractText": abstract_text
                }
            ]
        }
    });
    let server = MockServer::start(vec![MockResponse::json(200, payload.to_string())]).await;
    let base_url = format!("{}/search", server.base_url);
    let provider = EuropePmcProvider::new(config(&base_url, &[("Nature", "0028-0836")]), fetcher());
    let report = provider
        .collect(&CollectRequest {
            since: "2026-12-13".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 5,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 2);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.source, "europepmc");
    assert_eq!(candidate.source_id, "PPR123");
    assert_eq!(
        candidate.source_url,
        "https://europepmc.org/article/PPR/PPR123"
    );
    assert_eq!(candidate.title, "Genome paper");
    assert_eq!(candidate.doi, "10.1000/abc");
    assert_eq!(candidate.journal, "Nature");
    assert_eq!(candidate.journal_group, "core");
    assert_eq!(candidate.published, "2026-12-19");
    assert_eq!(candidate.issn, "0028-0836");
    assert_eq!(
        candidate.authors,
        vec!["Ada Lovelace", "Grace Hopper", "Consortium"]
    );
    assert!(candidate.tags.contains(&"长读长".to_owned()));
    assert!(candidate.tags.contains(&"nanopore".to_owned()));
    assert_eq!(candidate.extra["pmid"], "12345678");
    assert_eq!(candidate.extra["pmcid"], "PMC999");
    assert_eq!(candidate.collected_date, "2026-12-21");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].target.contains("format=json"));
    assert!(requests[0].target.contains("query="));
}

#[tokio::test]
async fn resolves_tracked_journal_by_issn_and_reports_http_errors() {
    let abstract_text = "A long enough abstract describing nanopore genome variant calling methods and results for testing.";
    let payload = json!({
        "resultList": {"result": [{
            "id": "MED1",
            "source": "MED",
            "title": "ISSN mapped",
            "doi": "10.1000/mapped",
            "journalTitle": "Unlisted display name",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text,
            "journalInfo": {"journal": {"issn": "0092-8674"}}
        }]}
    });
    let server = MockServer::start(vec![
        MockResponse::json(200, payload.to_string()),
        MockResponse::text(404, "missing"),
        MockResponse::text(404, "missing"),
    ])
    .await;
    let base_url = format!("{}/search", server.base_url);
    let provider = EuropePmcProvider::new(config(&base_url, &[("Cell", "0092-8674")]), fetcher());
    let report = provider
        .collect(&CollectRequest {
            since: "2026-12-13".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 5,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;
    assert_eq!(report.candidates[0].journal, "Cell");
    assert_eq!(report.candidates[0].journal_group, "core");

    let failing_server = MockServer::start(vec![
        MockResponse::text(404, "missing"),
        MockResponse::text(404, "missing"),
        MockResponse::text(404, "missing"),
    ])
    .await;
    let failing = EuropePmcProvider::new(
        config(
            &format!("{}/missing", failing_server.base_url),
            &[("Nature", "0028-0836")],
        ),
        fetcher(),
    );
    let report = failing
        .collect(&CollectRequest {
            since: "2026-12-13".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 5,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;
    assert!(!report.ok());
    assert!(report.error.unwrap().contains("HTTP 404"));
}
