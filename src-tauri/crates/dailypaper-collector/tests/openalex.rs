use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use dailypaper_collector::{
    CollectRequest, CollectorConfig, HttpFetcher, HttpOptions, JournalGroups, OpenAlexProvider,
    SourceConfig, TagRule, dedup_keys,
};
use serde_json::{Value, json};
use url::Url;

mod support;

use support::{MockResponse, MockServer};

fn config(base_url: &str, journals: &[(&str, &str)], supplemental: &[&str]) -> CollectorConfig {
    let mut core = Vec::new();
    let mut extended = Vec::new();
    let mut journal_issns = BTreeMap::new();
    for (index, (journal, issns)) in journals.iter().enumerate() {
        if index == 0 {
            core.push((*journal).to_owned());
        } else {
            extended.push((*journal).to_owned());
        }
        journal_issns.insert(
            (*journal).to_owned(),
            issns
                .split(',')
                .map(|issn| issn.trim().to_owned())
                .collect(),
        );
    }
    CollectorConfig {
        keywords: vec!["genome".to_owned(), "variant calling".to_owned()],
        journals: JournalGroups { core, extended },
        journal_issns,
        tag_rules: vec![TagRule {
            tag: "基因组".to_owned(),
            keywords: vec!["genome".to_owned()],
        }],
        sources: BTreeMap::from([(
            "openalex".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: base_url.to_owned(),
                categories: Vec::new(),
                journals: supplemental.iter().map(|name| (*name).to_owned()).collect(),
                ..Default::default()
            },
        )]),
        schedule: Default::default(),
        timeout_seconds: 5,
        retries: 0,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        max_per_source: 25,
        concurrency: 16,
        window_days: 7,
        min_abstract_chars: 40,
        contact_email: "collector@example.org".to_owned(),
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

fn request(limit: usize) -> CollectRequest {
    CollectRequest {
        since: "2026-12-13".to_owned(),
        until: "2026-12-21".to_owned(),
        limit,
        collected_date: "2026-12-21".to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    id: &str,
    doi: &str,
    title: &str,
    date: &str,
    journal: &str,
    issns: &[&str],
    abstract_index: Option<Value>,
    work_type: &str,
) -> Value {
    let mut object = json!({
        "id": format!("https://openalex.org/{id}"),
        "doi": doi,
        "title": title,
        "publication_date": date,
        "authorships": [{"author": {"display_name": "Ada Lovelace"}}],
        "primary_location": {
            "landing_page_url": format!("https://example.org/{id}"),
            "source": {
                "display_name": journal,
                "issn": issns
            }
        },
        "type": work_type
    });
    if let Some(index) = abstract_index {
        object["abstract_inverted_index"] = index;
    }
    object
}

fn abstract_index() -> Value {
    json!({
        "Genome": [0],
        "sequencing": [1],
        "variant": [2],
        "calling": [3],
        "enables": [4],
        "accurate": [5],
        "analysis": [6],
        "for": [7],
        "this": [8],
        "paper": [9],
        "and": [10],
        "more": [11],
        "results": [12],
        "in": [13],
        "genomics": [14]
    })
}

fn query_pairs(target: &str) -> BTreeMap<String, String> {
    Url::parse(&format!("http://localhost{target}"))
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

#[tokio::test]
async fn collects_supplemental_candidates_with_missing_abstracts_and_metadata() {
    let payload = json!({
        "meta": {"count": 4},
        "results": [
            work(
                "W1",
                "https://doi.org/10.1103/PhysRevD.1.1",
                "  Genome sequencing   paper  ",
                "2026-12-20",
                "Physical Review D",
                &["2470-0010", "2470-0029"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W2",
                "10.1000/no-abstract",
                "Variant calling without an abstract",
                "2026-12-19",
                "Physical Review D",
                &["2470-0010"],
                None,
                "article"
            ),
            work(
                "W3",
                "10.1000/paratext",
                "Genome paratext",
                "2026-12-18",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "paratext"
            ),
            work(
                "W4",
                "10.1000/unknown",
                "Genome unknown journal",
                "2026-12-18",
                "Unknown Journal",
                &["0000-0000"],
                Some(abstract_index()),
                "article"
            )
        ]
    });
    let server = MockServer::start(vec![MockResponse::json(200, payload.to_string())]).await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[
                ("Physical Review D", "2470-0010,2470-0029"),
                ("Robotics", "2218-6581"),
            ],
            &["Physical Review D", "Robotics"],
        ),
        fetcher(),
    );
    let report = provider.collect(&request(10)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 2);
    assert_eq!(report.candidates.len(), 2);
    let paper = &report.candidates[0];
    assert_eq!(paper.source, "openalex");
    assert_eq!(paper.source_id, "W1");
    assert_eq!(paper.source_url, "https://example.org/W1");
    assert_eq!(paper.doi, "10.1103/physrevd.1.1");
    assert_eq!(paper.journal, "Physical Review D");
    assert_eq!(paper.journal_group, "core");
    assert_eq!(paper.published, "2026-12-20");
    assert_eq!(
        paper.abstract_text,
        "Genome sequencing variant calling enables accurate analysis for this paper and more results in genomics"
    );
    assert_eq!(paper.authors, vec!["Ada Lovelace"]);
    assert_eq!(paper.issn, "2470-0010");
    assert!(paper.tags.contains(&"基因组".to_owned()));
    assert_eq!(paper.extra["openalexId"], json!("W1"));
    assert_eq!(paper.extra["sourceDisplayName"], json!("Physical Review D"));
    assert_eq!(paper.extra["type"], json!("article"));

    let no_abstract = &report.candidates[1];
    assert_eq!(no_abstract.source_id, "W2");
    assert_eq!(no_abstract.abstract_text, "");
    assert_eq!(no_abstract.journal, "Physical Review D");

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let query = query_pairs(&requests[0].target);
    assert_eq!(
        query.get("filter").map(String::as_str),
        Some(
            "primary_location.source.issn:2470-0010|2470-0029|2218-6581,from_publication_date:2026-12-13,to_publication_date:2026-12-21,type:article,title_and_abstract.search:\"genome\"|\"variant calling\""
        )
    );
    assert_eq!(query.get("per-page").map(String::as_str), Some("200"));
    assert_eq!(
        query.get("sort").map(String::as_str),
        Some("publication_date:desc")
    );
    assert!(
        query
            .get("select")
            .is_some_and(|value| value.contains("abstract_inverted_index"))
    );
    assert_eq!(
        query.get("mailto").map(String::as_str),
        Some("collector@example.org")
    );
}

#[tokio::test]
async fn preserves_short_supplemental_abstracts() {
    let payload = json!({
        "results": [work(
            "W1",
            "10.1000/short",
            "Genome short abstract",
            "2026-12-20",
            "Physical Review D",
            &["2470-0010"],
            Some(json!({"Genome": [0], "variant": [1]})),
            "article"
        )]
    });
    let server = MockServer::start(vec![MockResponse::json(200, payload.to_string())]).await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[("Physical Review D", "2470-0010")],
            &["Physical Review D"],
        ),
        fetcher(),
    );
    let report = provider.collect(&request(10)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].abstract_text, "Genome variant");
}

#[tokio::test]
async fn follows_up_on_missing_journals_when_combined_page_is_truncated() {
    let first_results = (0..200)
        .map(|index| {
            work(
                &format!("P{index}"),
                &format!("10.1000/prd-{index}"),
                &format!("Genome PRD {index}"),
                "2026-12-20",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "article",
            )
        })
        .collect::<Vec<_>>();
    let first_payload = json!({
        "meta": {"count": 201},
        "results": first_results
    });
    let second_payload = json!({
        "meta": {"count": 1},
        "results": [work(
            "R1",
            "10.1000/robotics-1",
            "Genome Robotics paper",
            "2026-12-18",
            "Robotics",
            &["2218-6581"],
            Some(abstract_index()),
            "article"
        )]
    });
    let server = MockServer::start(vec![
        MockResponse::json(200, first_payload.to_string()),
        MockResponse::json(200, second_payload.to_string()),
    ])
    .await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[
                ("Physical Review D", "2470-0010,2470-0029"),
                ("Robotics", "2218-6581"),
            ],
            &["Physical Review D", "Robotics"],
        ),
        fetcher(),
    );
    let report = provider.collect(&request(5)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 2);
    assert!(
        report
            .candidates
            .iter()
            .any(|paper| paper.journal == "Robotics")
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    let first_filter = query_pairs(&requests[0].target)
        .get("filter")
        .cloned()
        .unwrap_or_default();
    assert!(first_filter.contains("2470-0010"));
    assert!(first_filter.contains("2218-6581"));
    let follow_up_filter = query_pairs(&requests[1].target)
        .get("filter")
        .cloned()
        .unwrap_or_default();
    assert!(follow_up_filter.starts_with("primary_location.source.issn:2218-6581,"));
    assert!(!follow_up_filter.contains("2470-0010"));
}

#[tokio::test]
async fn round_robins_supplemental_journals_before_applying_limit() {
    let payload = json!({
        "results": [
            work(
                "W1",
                "10.1000/a1",
                "Genome A1",
                "2026-12-20",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W2",
                "10.1000/a2",
                "Genome A2",
                "2026-12-19",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W3",
                "10.1000/a3",
                "Genome A3",
                "2026-12-18",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W4",
                "10.1000/b1",
                "Genome B1",
                "2026-12-17",
                "Robotics",
                &["2218-6581"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W5",
                "10.1000/b2",
                "Genome B2",
                "2026-12-16",
                "Robotics",
                &["2218-6581"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W6",
                "10.1000/a4",
                "Genome A4",
                "2026-12-15",
                "Physical Review D",
                &["2470-0010"],
                Some(abstract_index()),
                "article"
            )
        ]
    });
    let server = MockServer::start(vec![MockResponse::json(200, payload.to_string())]).await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[
                ("Physical Review D", "2470-0010"),
                ("Robotics", "2218-6581"),
            ],
            &["Physical Review D", "Robotics"],
        ),
        fetcher(),
    );
    let report = provider.collect(&request(4)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.candidates.len(), 4);
    assert_eq!(
        report
            .candidates
            .iter()
            .filter(|paper| paper.journal == "Physical Review D")
            .count(),
        2
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .filter(|paper| paper.journal == "Robotics")
            .count(),
        2
    );
    let query = query_pairs(&server.requests()[0].target);
    assert_eq!(query.get("per-page").map(String::as_str), Some("200"));
}

#[tokio::test]
async fn respects_selected_journals_limit_and_known_papers() {
    let payload = json!({
        "results": [
            work(
                "W1",
                "10.1000/known",
                "Known genome paper",
                "2026-12-20",
                "Robotics",
                &["2218-6581"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W2",
                "10.1000/fresh",
                "Fresh genome paper",
                "2026-12-19",
                "Robotics",
                &["2218-6581"],
                Some(abstract_index()),
                "article"
            ),
            work(
                "W3",
                "10.1000/older",
                "Older genome paper",
                "2026-12-18",
                "Robotics",
                &["2218-6581"],
                Some(abstract_index()),
                "article"
            )
        ]
    });
    let server = MockServer::start(vec![MockResponse::json(200, payload.to_string())]).await;
    let mut cfg = config(
        &format!("{}/works", server.base_url),
        &[
            ("Physical Review D", "2470-0010,2470-0029"),
            ("Robotics", "2218-6581"),
        ],
        &["Physical Review D", "Robotics"],
    );
    cfg = cfg.with_journals(Some(&["Robotics".to_owned()]));
    let known = Arc::new(
        dedup_keys("10.1000/known", "Known genome paper")
            .into_iter()
            .collect::<BTreeSet<_>>(),
    );
    let provider = OpenAlexProvider::new(cfg, fetcher()).with_known_keys(known);
    let report = provider.collect(&request(1)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.skipped_known, 1);
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].doi, "10.1000/fresh");
    let query = query_pairs(&server.requests()[0].target);
    let filter = query.get("filter").map(String::as_str).unwrap_or_default();
    assert!(filter.starts_with("primary_location.source.issn:2218-6581,"));
    assert!(!filter.contains("2470-0010"));
}

#[tokio::test]
async fn does_not_request_when_no_supplemental_journal_is_selected() {
    let server = MockServer::start(Vec::new()).await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[("Physical Review D", "2470-0010")],
            &["Physical Review D"],
        )
        .with_journals(Some(&["Nature".to_owned()])),
        fetcher(),
    );
    let report = provider.collect(&request(10)).await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 0);
    assert!(report.candidates.is_empty());
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn reports_http_and_payload_errors() {
    let server = MockServer::start(vec![MockResponse::text(404, "missing")]).await;
    let provider = OpenAlexProvider::new(
        config(
            &format!("{}/works", server.base_url),
            &[("Physical Review D", "2470-0010")],
            &["Physical Review D"],
        ),
        fetcher(),
    );
    let report = provider.collect(&request(5)).await;
    assert!(!report.ok());
    assert!(report.error.unwrap().contains("HTTP 404"));

    let malformed_server = MockServer::start(vec![MockResponse::json(200, "{}")]).await;
    let malformed = OpenAlexProvider::new(
        config(
            &format!("{}/works", malformed_server.base_url),
            &[("Physical Review D", "2470-0010")],
            &["Physical Review D"],
        ),
        fetcher(),
    );
    let report = malformed.collect(&request(5)).await;
    assert!(!report.ok());
    assert!(report.error.unwrap().contains("results 格式异常"));
}
