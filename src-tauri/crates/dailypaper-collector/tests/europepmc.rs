use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::json;

mod support;

use dailypaper_collector::{
    CollectRequest, CollectionProgress, CollectorConfig, EuropePmcProvider, HttpFetcher,
    HttpOptions, JournalGroups, SourceConfig, TagRule,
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
                categories: Vec::new(),
                journals: Vec::new(),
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
async fn cleans_escaped_text_in_candidates() {
    let payload = json!({
        "resultList": {
            "result": [{
                "id": r#"PPR\u0031"#,
                "source": "PPR",
                "pmid": "12345678",
                "pmcid": "PMC999",
                "title": r#"&lt;i&gt;Genome&lt;/i&gt;\n&amp; paper"#,
                "doi": "https://doi.org/10.1000/ABC.",
                "journalTitle": "Nature",
                "firstPublicationDate": "2026-12-19",
                "abstractText": r#"&lt;p&gt;A sufficiently long abstract\nwith variant\ncalling &quot;quoted&quot; \u0026 results.&lt;/p&gt;"#,
                "authorString": r#"Ada &quot;Lovelace&quot;, \u0047race Hopper"#,
                "authorList": {
                    "author": [
                        {"fullName": r#"Ada &quot;Lovelace&quot;"#},
                        {"firstName": r#"\u0047race"#, "lastName": "Hopper"},
                        {"collectiveName": "Genome &amp; Consortium"}
                    ]
                },
                "journalInfo": {"journal": {"title": "Nature", "issn": "0028-0836"}},
                "keywordList": {"keyword": [r#"variant\ncalling"#, "&amp;nbsp;"]},
                "isOpenAccess": "Y"
            }]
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
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.source_id, "PPR1");
    assert_eq!(
        candidate.source_url,
        "https://europepmc.org/article/PPR/PPR1"
    );
    assert_eq!(candidate.title, "Genome & paper");
    assert_eq!(
        candidate.abstract_text,
        "A sufficiently long abstract with variant calling \"quoted\" & results."
    );
    assert_eq!(
        candidate.authors,
        vec![
            "Ada \"Lovelace\"".to_owned(),
            "Grace Hopper".to_owned(),
            "Genome & Consortium".to_owned()
        ]
    );
    assert!(candidate.tags.contains(&"variant calling".to_owned()));
    assert!(candidate.tags.iter().all(|tag| !tag.is_empty()));
    assert_eq!(
        candidate.extra["authorString"],
        json!("Ada \"Lovelace\", Grace Hopper")
    );
    assert_eq!(candidate.extra["id"], json!("PPR1"));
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

#[tokio::test]
async fn reports_page_progress_while_collecting() {
    let abstract_text = "A long enough abstract describing nanopore genome variant calling methods and results for testing.";
    let page1 = json!({"resultList": {"result": [
        {
            "id": "P1",
            "title": "Untracked one",
            "doi": "10.1000/p1",
            "journalTitle": "Unknown A",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text
        },
        {
            "id": "P2",
            "title": "Untracked two",
            "doi": "10.1000/p2",
            "journalTitle": "Unknown B",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text
        }
    ]}});
    let page2 = json!({"resultList": {"result": [
        {
            "id": "P3",
            "title": "Tracked one",
            "doi": "10.1000/p3",
            "journalTitle": "Nature",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text
        },
        {
            "id": "P4",
            "title": "Tracked two",
            "doi": "10.1000/p4",
            "journalTitle": "Nature",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text
        }
    ]}});
    let server = MockServer::start(vec![
        MockResponse::json(200, page1.to_string()),
        MockResponse::json(200, page2.to_string()),
    ])
    .await;
    let base_url = format!("{}/search", server.base_url);
    let progress = Arc::new(CollectionProgress::with_sources(["europepmc".to_owned()]));
    progress.begin_source("europepmc");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider = EuropePmcProvider::new(config(&base_url, &[("Nature", "0028-0836")]), fetcher())
        .with_progress(progress.clone());
    let report = provider
        .collect(&CollectRequest {
            since: "2026-12-13".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 2,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 2);
    assert_eq!(report.raw_hits, 4);
    assert_eq!(report.candidates.len(), 2);
    let snapshots = seen.lock().unwrap();
    let source_messages = snapshots
        .iter()
        .filter_map(|snapshot| snapshot.sources.first())
        .map(|source| source.message.clone())
        .collect::<Vec<_>>();
    assert!(
        source_messages
            .iter()
            .any(|message| message == "Europe PMC 正在检索第 1 页…")
    );
    assert!(
        source_messages
            .iter()
            .any(|message| message == "Europe PMC 第 1 页：命中 2 条，候选 0 篇")
    );
    assert!(
        source_messages
            .iter()
            .any(|message| message.contains("正在检索第 2 页"))
    );
    assert!(
        source_messages
            .iter()
            .any(|message| message == "Europe PMC 第 2 页：命中 4 条，候选 2 篇")
    );
    let last_source = snapshots
        .last()
        .and_then(|snapshot| snapshot.sources.first())
        .expect("progress source should be present");
    assert_eq!(last_source.percent, 95);
    assert_eq!(last_source.raw_hits, 4);
    assert_eq!(last_source.candidates, 2);
}

#[tokio::test]
async fn partitions_large_queries_across_concurrent_workers_with_progress() {
    let mut journal_issns = BTreeMap::new();
    let mut core = Vec::new();
    for index in 0..320 {
        let name = format!("Journal {index}");
        let issn = format!("{:04}-{:04}", 1000 + index, 2000 + index);
        core.push(name.clone());
        journal_issns.insert(name, vec![issn]);
    }
    let mut cfg = config("http://unused.invalid/search", &[]);
    cfg.journals = JournalGroups {
        core,
        extended: Vec::new(),
    };
    cfg.journal_issns = journal_issns;
    let empty = json!({"resultList": {"result": []}}).to_string();
    let server = MockServer::start(
        (0..16)
            .map(|_| MockResponse::json(200, empty.clone()).with_delay(Duration::from_millis(120)))
            .collect(),
    )
    .await;
    cfg.sources.insert(
        "europepmc".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: format!("{}/search", server.base_url),
            categories: Vec::new(),
            journals: Vec::new(),
        },
    );
    let progress = Arc::new(CollectionProgress::with_sources(["europepmc".to_owned()]));
    progress.begin_source("europepmc");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider = EuropePmcProvider::new(cfg, fetcher()).with_progress(progress);
    let report = provider
        .collect(&CollectRequest {
            since: "2026-12-13".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 10,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 16);
    assert_eq!(server.requests().len(), 16);
    assert!(
        server.max_in_flight() >= 8,
        "partitioned queries should run with high concurrency, max in flight: {}",
        server.max_in_flight()
    );
    let snapshots = seen.lock().unwrap();
    let messages = snapshots
        .iter()
        .filter_map(|snapshot| snapshot.sources.first())
        .map(|source| source.message.clone())
        .collect::<Vec<_>>();
    assert!(
        messages
            .iter()
            .any(|message| message == "Europe PMC 分批检索：共 16 批…")
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "Europe PMC 分批检索：16/16 批完成")
    );
    let last_source = snapshots
        .last()
        .and_then(|snapshot| snapshot.sources.first())
        .unwrap();
    assert_eq!(last_source.percent, 90);
}

#[tokio::test]
async fn skips_already_known_candidates_and_continues_paging() {
    use std::collections::BTreeSet;

    use dailypaper_collector::dedup_keys;

    let abstract_text = "A long enough abstract describing nanopore genome variant calling methods and results for testing.";
    let page = json!({"resultList": {"result": [
        {
            "id": "KNOWN",
            "title": "Known paper",
            "doi": "10.1000/known",
            "journalTitle": "Nature",
            "firstPublicationDate": "2026-12-20",
            "abstractText": abstract_text
        },
        {
            "id": "NEW",
            "title": "New paper",
            "doi": "10.1000/new",
            "journalTitle": "Nature",
            "firstPublicationDate": "2026-12-19",
            "abstractText": abstract_text
        }
    ]}});
    let server = MockServer::start(vec![MockResponse::json(200, page.to_string())]).await;
    let mut known = BTreeSet::new();
    known.extend(dedup_keys("10.1000/known", "Known paper"));
    let provider = EuropePmcProvider::new(
        config(
            &format!("{}/search", server.base_url),
            &[("Nature", "0028-0836")],
        ),
        fetcher(),
    )
    .with_known_keys(Arc::new(known));
    let report = provider
        .collect(&CollectRequest {
            since: "2026-12-01".to_owned(),
            until: "2026-12-21".to_owned(),
            limit: 1,
            collected_date: "2026-12-21".to_owned(),
        })
        .await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.skipped_known, 1);
    assert_eq!(report.raw_hits, 2);
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].doi, "10.1000/new");
}
