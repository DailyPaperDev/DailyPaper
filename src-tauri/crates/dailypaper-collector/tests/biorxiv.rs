use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{Value, json};

mod support;

use dailypaper_collector::{
    BioRxivProvider, CollectRequest, CollectionProgress, CollectorConfig, HttpFetcher, HttpOptions,
    JournalGroups, SourceConfig, TagRule,
};
use support::{MockResponse, MockServer};

const ABSTRACT: &str = "A sufficiently long abstract describing genome sequencing and nanopore variant calling results for collector tests.";

fn config(base_url: &str) -> CollectorConfig {
    CollectorConfig {
        keywords: vec!["genome".to_owned(), "variant calling".to_owned()],
        journals: JournalGroups {
            core: vec!["Nature".to_owned()],
            extended: Vec::new(),
        },
        journal_issns: BTreeMap::new(),
        tag_rules: vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }],
        sources: BTreeMap::from([(
            "biorxiv".to_owned(),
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
        concurrency: 16,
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

fn request(limit: usize) -> CollectRequest {
    CollectRequest {
        since: "2026-12-13".to_owned(),
        until: "2026-12-21".to_owned(),
        limit,
        collected_date: "2026-12-21".to_owned(),
    }
}

fn record(doi: &str, title: &str, date: &str, version: &str, abstract_text: &str) -> Value {
    json!({
        "doi": doi,
        "title": title,
        "authors": "Ada Lovelace; Grace Hopper",
        "author_corresponding": "Ada Lovelace",
        "author_corresponding_institution": "Synthetic Institute",
        "date": date,
        "version": version,
        "type": "new results",
        "license": "cc_by",
        "category": "genomics",
        "jatsxml": format!("https://www.biorxiv.org/content/{doi}.source.xml"),
        "abstract": abstract_text,
        "published": "NA",
        "server": "bioRxiv"
    })
}

fn page_response(total: u64, records: Vec<Value>) -> String {
    json!({
        "messages": [{
            "status": "ok",
            "category": "all",
            "interval": "2026-12-13:2026-12-21",
            "cursor": 0,
            "count": records.len(),
            "total": total.to_string()
        }],
        "collection": records
    })
    .to_string()
}

#[tokio::test]
async fn filters_keywords_deduplicates_versions_and_preserves_metadata() {
    let payload = page_response(
        4,
        vec![
            record(
                "https://doi.org/10.1101/2026.12.19.1",
                "Old genome version",
                "2026-12-18",
                "1",
                ABSTRACT,
            ),
            record(
                "10.1101/2026.12.19.1",
                "Latest genome version",
                "2026-12-19",
                "2",
                ABSTRACT,
            ),
            record(
                "10.1101/2026.12.20.2",
                "Short abstract genome paper",
                "2026-12-20",
                "1",
                "Too short genome",
            ),
            record(
                "10.1101/2026.12.20.3",
                "Unrelated topic",
                "2026-12-20",
                "1",
                "This sufficiently long abstract discusses synthetic chemistry without the configured query words at all.",
            ),
        ],
    );
    let server = MockServer::start(vec![MockResponse::json(200, payload)]).await;
    let progress = Arc::new(CollectionProgress::with_sources(["biorxiv".to_owned()]));
    progress.begin_source("biorxiv");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider =
        BioRxivProvider::new(config(&server.base_url), fetcher()).with_progress(progress);
    let report = provider.collect(&request(5)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 3);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.source, "biorxiv");
    assert_eq!(candidate.source_id, "10.1101/2026.12.19.1");
    assert_eq!(
        candidate.source_url,
        "https://www.biorxiv.org/content/10.1101/2026.12.19.1v2"
    );
    assert_eq!(candidate.title, "Latest genome version");
    assert_eq!(candidate.doi, "10.1101/2026.12.19.1");
    assert_eq!(candidate.journal, "bioRxiv");
    assert_eq!(candidate.journal_group, "extended");
    assert_eq!(candidate.published, "2026-12-19");
    assert_eq!(candidate.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(candidate.extra["category"], "genomics");
    assert_eq!(candidate.extra["version"], "2");
    assert_eq!(candidate.extra["journal"], "bioRxiv");
    assert!(
        !candidate
            .extra
            .as_object()
            .unwrap()
            .contains_key("publishedDoi")
    );
    assert!(candidate.tags.contains(&"长读长".to_owned()));

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target, "/2026-12-13/2026-12-21/0");

    let snapshots = seen.lock().unwrap();
    let messages = snapshots
        .iter()
        .filter_map(|snapshot| snapshot.sources.first())
        .map(|source| source.message.clone())
        .collect::<Vec<_>>();
    for expected in [
        "bioRxiv 正在检索预印本…",
        "bioRxiv 获取中：1/1 页完成",
        "bioRxiv 筛选完成：候选 1 篇",
    ] {
        assert!(
            messages.iter().any(|message| message == expected),
            "missing progress message {expected:?} in {messages:?}"
        );
    }
    let last_source = snapshots
        .last()
        .and_then(|snapshot| snapshot.sources.first())
        .unwrap();
    assert_eq!(last_source.percent, 90);
    assert_eq!(last_source.raw_hits, 3);
    assert_eq!(last_source.candidates, 1);
}

#[tokio::test]
async fn fetches_pages_concurrently_and_applies_limit_after_sorting() {
    let mut first_page = Vec::new();
    let mut second_page = Vec::new();
    let mut third_page = Vec::new();
    for index in 0..30 {
        first_page.push(record(
            &format!("10.1101/2026.12.13.{index:03}"),
            &format!("Genome paper {index}"),
            "2026-12-13",
            "1",
            ABSTRACT,
        ));
    }
    for index in 30..60 {
        second_page.push(record(
            &format!("10.1101/2026.12.19.{index:03}"),
            &format!("Genome paper {index}"),
            "2026-12-19",
            "1",
            ABSTRACT,
        ));
    }
    third_page.push(record(
        "10.1101/2026.12.20.999",
        "Newest genome paper",
        "2026-12-20",
        "1",
        ABSTRACT,
    ));
    let server = MockServer::start(vec![
        MockResponse::json(200, page_response(61, first_page)),
        MockResponse::json(200, page_response(61, second_page))
            .with_delay(Duration::from_millis(120)),
        MockResponse::json(200, page_response(61, third_page))
            .with_delay(Duration::from_millis(120)),
    ])
    .await;
    let progress = Arc::new(CollectionProgress::with_sources(["biorxiv".to_owned()]));
    progress.begin_source("biorxiv");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider =
        BioRxivProvider::new(config(&server.base_url), fetcher()).with_progress(progress);
    let report = provider.collect(&request(4)).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 3);
    assert_eq!(report.raw_hits, 61);
    assert_eq!(report.candidates.len(), 4);
    assert_eq!(report.candidates[0].published, "2026-12-20");
    assert!(
        server.max_in_flight() >= 2,
        "bioRxiv pages should be fetched concurrently, max in flight: {}",
        server.max_in_flight()
    );
    let requests = server.requests();
    let targets = requests
        .iter()
        .map(|request| request.target.as_str())
        .collect::<Vec<_>>();
    for expected in [
        "/2026-12-13/2026-12-21/0",
        "/2026-12-13/2026-12-21/30",
        "/2026-12-13/2026-12-21/60",
    ] {
        assert!(
            targets.contains(&expected),
            "missing {expected:?} in {targets:?}"
        );
    }
    let snapshots = seen.lock().unwrap();
    assert!(snapshots.iter().any(|snapshot| {
        snapshot
            .sources
            .first()
            .is_some_and(|source| source.message == "bioRxiv 获取中：3/3 页完成")
    }));
}

#[tokio::test]
async fn treats_no_posts_found_as_empty_and_reports_invalid_payloads() {
    let empty = MockServer::start(vec![MockResponse::json(
        200,
        json!({"messages": [{"status": "no posts found"}]}).to_string(),
    )])
    .await;
    let provider = BioRxivProvider::new(config(&empty.base_url), fetcher());
    let report = provider.collect(&request(5)).await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 0);
    assert!(report.candidates.is_empty());

    let invalid = MockServer::start(vec![MockResponse::json(200, "[]".to_owned())]).await;
    let provider = BioRxivProvider::new(config(&invalid.base_url), fetcher());
    let report = provider.collect(&request(5)).await;
    assert_eq!(report.error.as_deref(), Some("bioRxiv 返回非对象 JSON"));
    assert!(report.candidates.is_empty());
}

#[tokio::test]
async fn skips_already_known_candidates_before_limit() {
    use std::collections::BTreeSet;

    use dailypaper_collector::dedup_keys;

    let payload = page_response(
        1,
        vec![record(
            "10.1101/2026.12.19.1",
            "Latest genome version",
            "2026-12-19",
            "2",
            ABSTRACT,
        )],
    );
    let server = MockServer::start(vec![MockResponse::json(200, payload)]).await;
    let mut known = BTreeSet::new();
    known.extend(dedup_keys("10.1101/2026.12.19.1", "Latest genome version"));
    let provider =
        BioRxivProvider::new(config(&server.base_url), fetcher()).with_known_keys(Arc::new(known));
    let report = provider.collect(&request(1)).await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.skipped_known, 1);
    assert!(report.candidates.is_empty());
    assert_eq!(report.requests, 1);
}
