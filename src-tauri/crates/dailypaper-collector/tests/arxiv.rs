use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde_json::json;
use url::Url;

mod support;

use dailypaper_collector::{
    ArxivProvider, CollectRequest, CollectorConfig, HttpFetcher, HttpOptions, JournalGroups,
    SourceConfig,
};
use support::{MockResponse, MockServer};

const ABSTRACT: &str = "A sufficiently long abstract describing genome sequencing and statistical analysis methods for arXiv collector tests.";

fn config(base_url: &str, categories: &[&str], keywords: &[&str]) -> CollectorConfig {
    CollectorConfig {
        keywords: keywords.iter().map(|value| (*value).to_owned()).collect(),
        journals: JournalGroups {
            core: vec!["Nature".to_owned()],
            extended: Vec::new(),
        },
        journal_issns: BTreeMap::new(),
        tag_rules: Vec::new(),
        sources: BTreeMap::from([(
            "arxiv".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: base_url.to_owned(),
                categories: categories.iter().map(|value| (*value).to_owned()).collect(),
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

fn request(limit: usize) -> CollectRequest {
    CollectRequest {
        since: "2026-12-13".to_owned(),
        until: "2026-12-21".to_owned(),
        limit,
        collected_date: "2026-12-21".to_owned(),
    }
}

fn entry(id: &str, title: &str, abstract_text: &str, published: &str) -> String {
    format!(
        r#"<entry>
  <id>{id}</id>
  <published>{published}</published>
  <title>{title}</title>
  <summary>{abstract_text}</summary>
  <author><name>Ada Lovelace</name></author>
  <author><name>Grace Hopper</name></author>
  <arxiv:comment>12 pages, 3 figures</arxiv:comment>
  <arxiv:journal_ref>Journal of Tests 1 (2026)</arxiv:journal_ref>
  <arxiv:doi>https://doi.org/10.1000/Published.1</arxiv:doi>
  <link href="https://arxiv.org/abs/ignored" rel="alternate" type="text/html"/>
  <link title="pdf" href="https://arxiv.org/pdf/ignored.pdf" rel="related" type="application/pdf"/>
  <arxiv:primary_category term="q-bio.GN" scheme="http://arxiv.org/schemas/atom"/>
  <category term="q-bio.GN" scheme="http://arxiv.org/schemas/atom"/>
  <category term="cs.LG" scheme="http://arxiv.org/schemas/atom"/>
</entry>"#
    )
}

fn feed(total: usize, entries: &[String]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
  <opensearch:totalResults>{total}</opensearch:totalResults>
  {}
</feed>"#,
        entries.join("\n")
    )
}

fn query_pairs(target: &str) -> BTreeMap<String, String> {
    let url = Url::parse(&format!("http://localhost{target}")).unwrap();
    url.query_pairs().into_owned().collect::<BTreeMap<_, _>>()
}

#[tokio::test]
async fn builds_category_query_and_preserves_entry_metadata() {
    let id = "http://arxiv.org/abs/2412.12345v2";
    let xml = feed(
        1,
        &[entry(
            id,
            "  Genome   sequencing\nwith nanopore ",
            ABSTRACT,
            "2026-12-20T18:30:00Z",
        )],
    );
    let server = MockServer::start(vec![MockResponse::xml(200, xml)]).await;
    let cfg = config(&server.base_url, &["q-bio.GN", "cs.LG"], &["Genome"]);
    let report = ArxivProvider::new(cfg, fetcher())
        .collect(&request(10))
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 1);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.source, "arxiv");
    assert_eq!(candidate.source_id, "2412.12345");
    assert_eq!(candidate.source_url, "https://arxiv.org/abs/2412.12345");
    assert_eq!(candidate.title, "Genome sequencing with nanopore");
    assert_eq!(candidate.doi, "10.48550/arxiv.2412.12345");
    assert_eq!(candidate.journal, "arXiv");
    assert_eq!(candidate.journal_group, "extended");
    assert_eq!(candidate.published, "2026-12-20");
    assert_eq!(candidate.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(candidate.extra["doi"], json!("10.48550/arXiv.2412.12345"));
    assert_eq!(candidate.extra["category"], json!("q-bio.GN"));
    assert_eq!(candidate.extra["categories"], json!(["q-bio.GN", "cs.LG"]));
    assert_eq!(candidate.extra["version"], json!("v2"));
    assert_eq!(
        candidate.extra["publishedDoi"],
        json!("10.1000/published.1")
    );
    assert_eq!(candidate.extra["comment"], json!("12 pages, 3 figures"));
    assert_eq!(
        candidate.extra["journalRef"],
        json!("Journal of Tests 1 (2026)")
    );
    assert_eq!(
        candidate.extra["pdfUrl"],
        json!("https://arxiv.org/pdf/ignored.pdf")
    );

    let requests = server.requests();
    assert_eq!(requests[0].method, "GET");
    let query = query_pairs(&requests[0].target);
    assert_eq!(
        query.get("search_query").map(String::as_str),
        Some("(cat:q-bio.GN OR cat:cs.LG) AND submittedDate:[202612130000 TO 202612212359]")
    );
    assert_eq!(query.get("start").map(String::as_str), Some("0"));
    assert_eq!(query.get("max_results").map(String::as_str), Some("100"));
    assert_eq!(
        query.get("sortBy").map(String::as_str),
        Some("submittedDate")
    );
    assert_eq!(
        query.get("sortOrder").map(String::as_str),
        Some("descending")
    );
}

#[tokio::test]
async fn cleans_escaped_text_in_candidates() {
    let escaped_entry = r#"<entry>
  <id>http://arxiv.org/abs/2501.00001v1</id>
  <published>2026-12-20T18:30:00Z</published>
  <title>&amp;lt;i&amp;gt;Genome&amp;lt;/i&amp;gt; \n &amp;amp; nanopore</title>
  <summary>&amp;lt;p&amp;gt;A sufficiently long abstract\nwith variant\ncalling &amp;quot;quoted&amp;quot; \u0026 results.&amp;lt;/p&amp;gt;</summary>
  <author><name>Ada &amp;quot;Lovelace&amp;quot;</name></author>
  <author><name>\u0047race Hopper</name></author>
  <arxiv:comment>12 pages \n &amp;lt;b&amp;gt;draft&amp;lt;/b&amp;gt;</arxiv:comment>
  <arxiv:journal_ref>Journal &amp;amp; Tests</arxiv:journal_ref>
  <category term="q-bio.GN" scheme="http://arxiv.org/schemas/atom"/>
</entry>"#
        .to_owned();
    let xml = feed(1, &[escaped_entry]);
    let server = MockServer::start(vec![MockResponse::xml(200, xml)]).await;
    let cfg = config(
        &server.base_url,
        &["q-bio.GN"],
        &["variant calling", "genome"],
    );
    let report = ArxivProvider::new(cfg, fetcher())
        .collect(&request(10))
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.raw_hits, 1);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.title, "Genome & nanopore");
    assert_eq!(
        candidate.abstract_text,
        "A sufficiently long abstract with variant calling \"quoted\" & results."
    );
    assert_eq!(
        candidate.authors,
        vec!["Ada \"Lovelace\"".to_owned(), "Grace Hopper".to_owned()]
    );
    assert_eq!(candidate.extra["comment"], json!("12 pages draft"));
    assert_eq!(candidate.extra["journalRef"], json!("Journal & Tests"));
}

#[tokio::test]
async fn normalizes_ids_versions_and_deduplicates_base_ids() {
    let xml = feed(
        5,
        &[
            entry(
                "https://arxiv.org/abs/2401.00001v3",
                "First genomic paper",
                ABSTRACT,
                "2026-12-18T00:00:00Z",
            ),
            entry(
                "arXiv:2402.00002v1",
                "Second genomic paper",
                ABSTRACT,
                "2026-12-19T00:00:00Z",
            ),
            entry(
                "https://arxiv.org/pdf/2403.00003v2.pdf",
                "Third genomic paper",
                ABSTRACT,
                "2026-12-20T00:00:00Z",
            ),
            entry(
                "2401.00001v1",
                "Duplicate genomic version",
                ABSTRACT,
                "2026-12-17T00:00:00Z",
            ),
            entry(
                "ABS/2404.00004V1",
                "Fourth genomic paper",
                ABSTRACT,
                "2026-12-16T00:00:00Z",
            ),
        ],
    );
    let server = MockServer::start(vec![MockResponse::xml(200, xml)]).await;
    let cfg = config(&server.base_url, &["cs.LG"], &["genome"]);
    let report = ArxivProvider::new(cfg, fetcher())
        .collect(&request(10))
        .await;

    assert!(report.ok(), "{:?}", report.error);
    let ids = report
        .candidates
        .iter()
        .map(|paper| paper.source_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        vec!["2403.00003", "2402.00002", "2401.00001", "2404.00004"]
    );
    assert_eq!(report.candidates[0].extra["version"], json!("v2"));
    assert_eq!(report.candidates[1].extra["version"], json!("v1"));
    assert_eq!(report.candidates[2].extra["version"], json!("v3"));
    assert_eq!(report.candidates[3].extra["version"], json!("V1"));
    assert_eq!(report.raw_hits, 5);
}

#[tokio::test]
async fn filters_keywords_skips_known_papers_and_applies_limit_after_sorting() {
    let xml = feed(
        4,
        &[
            entry(
                "https://arxiv.org/abs/2412.00001v1",
                "Unrelated chemistry paper",
                "This sufficiently long abstract discusses laboratory synthesis without matching the configured term.",
                "2026-12-20T00:00:00Z",
            ),
            entry(
                "https://arxiv.org/abs/2412.00002v1",
                "Known genome paper",
                ABSTRACT,
                "2026-12-19T00:00:00Z",
            ),
            entry(
                "https://arxiv.org/abs/2412.00003v1",
                "Older genome paper",
                ABSTRACT,
                "2026-12-18T00:00:00Z",
            ),
            entry(
                "https://arxiv.org/abs/2412.00004v1",
                "Newer genome paper",
                ABSTRACT,
                "2026-12-20T00:00:00Z",
            ),
        ],
    );
    let server = MockServer::start(vec![MockResponse::xml(200, xml)]).await;
    let cfg = config(&server.base_url, &["q-bio.GN"], &["genome"]);
    let known = Arc::new(BTreeSet::from(["doi:10.48550/arxiv.2412.00002".to_owned()]));
    let report = ArxivProvider::new(cfg, fetcher())
        .with_known_keys(known)
        .collect(&request(2))
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.raw_hits, 3);
    assert_eq!(report.skipped_known, 1);
    assert_eq!(report.candidates.len(), 2);
    assert_eq!(report.candidates[0].title, "Newer genome paper");
    assert_eq!(report.candidates[1].title, "Older genome paper");
}

#[tokio::test]
async fn follows_total_results_and_requests_sequential_pages() {
    let first_page = feed(
        3,
        &[
            entry(
                "https://arxiv.org/abs/2412.10001v1",
                "First genome paper",
                ABSTRACT,
                "2026-12-20T00:00:00Z",
            ),
            entry(
                "https://arxiv.org/abs/2412.10002v1",
                "Unrelated methods paper",
                "This sufficiently long abstract is about unrelated numerical optimization techniques and contains none of the configured terms.",
                "2026-12-19T00:00:00Z",
            ),
        ],
    );
    let second_page = feed(
        3,
        &[entry(
            "https://arxiv.org/abs/2412.10003v1",
            "Second genome paper",
            ABSTRACT,
            "2026-12-18T00:00:00Z",
        )],
    );
    let server = MockServer::start(vec![
        MockResponse::xml(200, first_page),
        MockResponse::xml(200, second_page),
    ])
    .await;
    let cfg = config(&server.base_url, &["q-bio.GN"], &["genome"]);
    let report = ArxivProvider::new(cfg, fetcher())
        .collect(&request(10))
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 2);
    assert_eq!(report.candidates.len(), 2);
    let requests = server.requests();
    assert_eq!(
        query_pairs(&requests[0].target)
            .get("start")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        query_pairs(&requests[1].target)
            .get("start")
            .map(String::as_str),
        Some("2")
    );
}

#[tokio::test]
async fn reports_clear_errors_for_invalid_configuration_and_responses() {
    let server = MockServer::start(Vec::new()).await;
    let no_categories = config(&server.base_url, &[], &["genome"]);
    let report = ArxivProvider::new(no_categories, fetcher())
        .collect(&request(10))
        .await;
    assert_eq!(report.error.as_deref(), Some("未选择 arXiv 分区"));
    assert_eq!(report.requests, 0);

    let invalid_base = config("not a url", &["cs.LG"], &["genome"]);
    let report = ArxivProvider::new(invalid_base, fetcher())
        .collect(&request(10))
        .await;
    assert_eq!(report.error.as_deref(), Some("arXiv Base URL 无效"));

    let invalid_date_server = MockServer::start(Vec::new()).await;
    let valid_config = config(&invalid_date_server.base_url, &["cs.LG"], &["genome"]);
    let mut bad_request = request(10);
    bad_request.since = "bad-date".to_owned();
    let report = ArxivProvider::new(valid_config, fetcher())
        .collect(&bad_request)
        .await;
    assert_eq!(report.error.as_deref(), Some("arXiv 检索日期无效"));
    assert!(invalid_date_server.requests().is_empty());

    let invalid_xml_server = MockServer::start(vec![MockResponse::xml(200, "<broken")]).await;
    let report = ArxivProvider::new(
        config(&invalid_xml_server.base_url, &["cs.LG"], &["genome"]),
        fetcher(),
    )
    .collect(&request(10))
    .await;
    assert_eq!(report.error.as_deref(), Some("arXiv 返回无效 Atom XML"));

    let non_feed_server = MockServer::start(vec![MockResponse::xml(
        200,
        "<response><entry /></response>",
    )])
    .await;
    let report = ArxivProvider::new(
        config(&non_feed_server.base_url, &["cs.LG"], &["genome"]),
        fetcher(),
    )
    .collect(&request(10))
    .await;
    assert_eq!(report.error.as_deref(), Some("arXiv 返回非 Atom feed"));
}
