use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::json;

mod support;

use dailypaper_collector::{
    CollectRequest, CollectionProgress, CollectorConfig, HttpFetcher, HttpOptions, JournalGroups,
    PubMedProvider, SourceConfig, TagRule, parse_pubmed_date_parts,
};
use support::{MockResponse, MockServer};

fn config(base_url: &str) -> CollectorConfig {
    CollectorConfig {
        keywords: vec!["genome".to_owned()],
        journals: JournalGroups {
            core: vec!["Nature".to_owned()],
            extended: Vec::new(),
        },
        journal_issns: std::collections::BTreeMap::from([(
            "Nature".to_owned(),
            vec!["0028-0836".to_owned()],
        )]),
        tag_rules: vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }],
        sources: std::collections::BTreeMap::from([(
            "pubmed".to_owned(),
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

fn request() -> CollectRequest {
    CollectRequest {
        since: "2026-12-13".to_owned(),
        until: "2026-12-21".to_owned(),
        limit: 5,
        collected_date: "2026-12-21".to_owned(),
    }
}

fn efetch_xml() -> String {
    r#"<?xml version="1.0" ?>
<!DOCTYPE PubmedArticleSet PUBLIC "-//NLM//DTD PubMedArticle, 1st January 2025//EN" "https://dtd.nlm.nih.gov/ncbi/pubmed/out/pubmed_250101.dtd">
<PubmedArticleSet>
  <PubmedArticle>
    <MedlineCitation>
      <PMID>12345678</PMID>
      <Article>
        <Journal>
          <ISSN>0028-0836</ISSN>
          <JournalIssue>
            <PubDate><MedlineDate>2026 Dec 18</MedlineDate></PubDate>
          </JournalIssue>
          <Title>Nature</Title>
        </Journal>
        <ArticleTitle>Genome <i>sequencing</i> study</ArticleTitle>
        <Abstract>
          <AbstractText>Nanopore genome sequencing yields usable variant calling results across synthetic samples for collector tests.</AbstractText>
        </Abstract>
        <AuthorList>
          <Author><ForeName>Ada</ForeName><LastName>Lovelace</LastName></Author>
          <Author><CollectiveName>Genome Consortium</CollectiveName></Author>
        </AuthorList>
        <ArticleDate><Year>2026</Year><Month>12</Month><Day>19</Day></ArticleDate>
        <ELocationID EIdType="doi">10.1000/pubmed-ignored</ELocationID>
      </Article>
      <KeywordList>
        <Keyword>long-read</Keyword>
        <Keyword>variant calling</Keyword>
      </KeywordList>
    </MedlineCitation>
    <PubmedData>
      <ArticleIdList>
        <ArticleId IdType="pubmed">12345678</ArticleId>
        <ArticleId IdType="doi">10.1000/PUBMED.1</ArticleId>
        <ArticleId IdType="pmc">PMC555</ArticleId>
      </ArticleIdList>
    </PubmedData>
  </PubmedArticle>
  <PubmedArticle>
    <MedlineCitation>
      <PMID>99999999</PMID>
      <Article>
        <Journal><Title>Unknown Journal</Title></Journal>
        <ArticleTitle>Untracked</ArticleTitle>
        <Abstract><AbstractText>Long enough abstract but the journal is not tracked by the default journal filter list.</AbstractText></Abstract>
      </Article>
    </MedlineCitation>
  </PubmedArticle>
</PubmedArticleSet>"#
        .to_owned()
}

#[tokio::test]
async fn searches_efetches_and_preserves_per_paper_metadata() {
    let xml = efetch_xml();
    let server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["12345678", "99999999"]}}).to_string(),
        ),
        MockResponse::xml(200, xml),
    ])
    .await;
    let provider = PubMedProvider::new(config(&server.base_url), fetcher());
    let report = provider.collect(&request()).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 2);
    assert_eq!(report.raw_hits, 2);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.source, "pubmed");
    assert_eq!(candidate.source_id, "12345678");
    assert_eq!(
        candidate.source_url,
        "https://pubmed.ncbi.nlm.nih.gov/12345678/"
    );
    assert_eq!(candidate.title, "Genome sequencing study");
    assert_eq!(candidate.doi, "10.1000/pubmed.1");
    assert_eq!(candidate.journal, "Nature");
    assert_eq!(candidate.issn, "0028-0836");
    assert_eq!(candidate.published, "2026-12-19");
    assert_eq!(candidate.authors, vec!["Ada Lovelace", "Genome Consortium"]);
    assert_eq!(candidate.extra["pmid"], "12345678");
    assert_eq!(candidate.extra["pmcid"], "PMC555");
    assert!(candidate.tags.contains(&"长读长".to_owned()));
    assert!(candidate.tags.contains(&"long-read".to_owned()));

    let requests = server.requests();
    assert_eq!(requests[0].method, "POST");
    assert!(requests[0].target.starts_with("/esearch.fcgi"));
    assert!(requests[0].body.contains("retmax=5"));
    assert!(requests[0].body.contains("tool=DailyPaper"));
    assert!(requests[0].body.contains("email=collector%40example.org"));
    assert!(requests[0].body.contains("0028-0836"));
    assert_eq!(requests[1].method, "POST");
    assert!(requests[1].target.starts_with("/efetch.fcgi"));
    assert!(requests[1].body.contains("12345678"));
}

#[tokio::test]
async fn cleans_escaped_text_in_candidates() {
    let xml = r#"<?xml version="1.0" ?>
<PubmedArticleSet>
  <PubmedArticle>
    <MedlineCitation>
      <PMID>42424242</PMID>
      <Article>
        <Journal>
          <ISSN>0028-0836</ISSN>
          <JournalIssue><PubDate><MedlineDate>2026 Dec 18</MedlineDate></PubDate></JournalIssue>
          <Title>Nature</Title>
        </Journal>
        <ArticleTitle>&amp;lt;i&amp;gt;Genome&amp;lt;/i&amp;gt; \n &amp;amp; nanopore</ArticleTitle>
        <Abstract>
          <AbstractText>&amp;lt;p&amp;gt;A sufficiently long abstract\nwith variant\ncalling &amp;quot;quoted&amp;quot; \u0026 results.&amp;lt;/p&amp;gt;</AbstractText>
        </Abstract>
        <AuthorList>
          <Author><ForeName>Ada</ForeName><LastName>&amp;quot;Lovelace&amp;quot;</LastName></Author>
          <Author><CollectiveName>Genome \u0026amp; Consortium</CollectiveName></Author>
        </AuthorList>
        <ArticleDate><Year>2026</Year><Month>12</Month><Day>19</Day></ArticleDate>
      </Article>
      <KeywordList>
        <Keyword>&amp;lt;i&amp;gt;long&amp;lt;/i&amp;gt; \n read</Keyword>
        <Keyword>&amp;amp;nbsp;</Keyword>
      </KeywordList>
    </MedlineCitation>
    <PubmedData>
      <ArticleIdList>
        <ArticleId IdType="pubmed">42424242</ArticleId>
        <ArticleId IdType="doi">10.1000/PUBMED.2</ArticleId>
        <ArticleId IdType="pmc">PMC777</ArticleId>
      </ArticleIdList>
    </PubmedData>
  </PubmedArticle>
</PubmedArticleSet>"#
        .to_owned();
    let server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["42424242"]}}).to_string(),
        ),
        MockResponse::xml(200, xml),
    ])
    .await;
    let provider = PubMedProvider::new(config(&server.base_url), fetcher());
    let report = provider.collect(&request()).await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.candidates.len(), 1);
    let candidate = &report.candidates[0];
    assert_eq!(candidate.title, "Genome & nanopore");
    assert_eq!(
        candidate.abstract_text,
        "A sufficiently long abstract with variant calling \"quoted\" & results."
    );
    assert_eq!(
        candidate.authors,
        vec![
            "Ada \"Lovelace\"".to_owned(),
            "Genome & Consortium".to_owned()
        ]
    );
    assert!(candidate.tags.contains(&"long read".to_owned()));
    assert!(candidate.tags.iter().all(|tag| !tag.is_empty()));
}

#[tokio::test]
async fn falls_back_to_get_for_http_status_errors_and_reports_xml_errors() {
    let xml = efetch_xml();
    let server = MockServer::start(vec![
        MockResponse::text(405, "post not allowed"),
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["12345678"]}}).to_string(),
        ),
        MockResponse::xml(200, xml),
    ])
    .await;
    let provider = PubMedProvider::new(config(&server.base_url), fetcher());
    let report = provider.collect(&request()).await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.candidates.len(), 1);
    let requests = server.requests();
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[1].method, "GET");
    assert!(requests[1].target.contains("term="));
    assert_eq!(requests[2].method, "POST");

    let bad_server = MockServer::start(vec![
        MockResponse::json(200, json!({"esearchresult": {"idlist": ["1"]}}).to_string()),
        MockResponse::xml(200, "<broken"),
    ])
    .await;
    let provider = PubMedProvider::new(config(&bad_server.base_url), fetcher());
    let report = provider.collect(&request()).await;
    assert_eq!(report.error.as_deref(), Some("PubMed EFetch XML 解析失败"));
}

#[test]
fn parses_pubmed_dates_from_parts_and_medline_fallback() {
    assert_eq!(
        parse_pubmed_date_parts("2026", "Dec", "19", ""),
        "2026-12-19"
    );
    assert_eq!(parse_pubmed_date_parts("2026", "5", "", ""), "2026-05-01");
    assert_eq!(
        parse_pubmed_date_parts("2026", "", "", "2026 Dec 18"),
        "2026-01-01"
    );
    assert_eq!(parse_pubmed_date_parts("2026", "bad", "", ""), "2026");
    assert_eq!(parse_pubmed_date_parts("2026", "五月", "", ""), "2026");
    assert_eq!(parse_pubmed_date_parts("2026", "02", "30", ""), "2026");
    assert_eq!(parse_pubmed_date_parts("", "", "", ""), "");
}

#[tokio::test]
async fn reports_progress_through_search_and_fetch_stages() {
    let xml = efetch_xml();
    let server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["12345678", "99999999"]}}).to_string(),
        ),
        MockResponse::xml(200, xml),
    ])
    .await;
    let progress = Arc::new(CollectionProgress::with_sources(["pubmed".to_owned()]));
    progress.begin_source("pubmed");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider = PubMedProvider::new(config(&server.base_url), fetcher()).with_progress(progress);
    let report = provider.collect(&request()).await;

    assert!(report.ok(), "{:?}", report.error);
    let snapshots = seen.lock().unwrap();
    let messages = snapshots
        .iter()
        .filter_map(|snapshot| snapshot.sources.first())
        .map(|source| source.message.clone())
        .collect::<Vec<_>>();
    for expected in [
        "PubMed 正在检索文献…",
        "PubMed 命中 2 条，准备获取摘要…",
        "PubMed 获取摘要：0/1 批完成",
        "PubMed 摘要获取完成：候选 1 篇",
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
    assert_eq!(last_source.raw_hits, 2);
    assert_eq!(last_source.candidates, 1);
}

#[tokio::test]
async fn fetches_large_result_sets_across_concurrent_batches_with_progress() {
    let ids = (0..151)
        .map(|index| format!("{:08}", index + 1))
        .collect::<Vec<_>>();
    let xml = efetch_xml();
    let server = MockServer::start(vec![
        MockResponse::json(200, json!({"esearchresult": {"idlist": ids}}).to_string()),
        MockResponse::xml(200, xml.clone()).with_delay(Duration::from_millis(120)),
        MockResponse::xml(200, xml).with_delay(Duration::from_millis(120)),
    ])
    .await;
    let progress = Arc::new(CollectionProgress::with_sources(["pubmed".to_owned()]));
    progress.begin_source("pubmed");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&seen);
    progress.set_listener(Arc::new(move |snapshot| {
        captured.lock().unwrap().push(snapshot);
    }));
    let provider = PubMedProvider::new(config(&server.base_url), fetcher()).with_progress(progress);
    let report = provider
        .collect(&CollectRequest {
            limit: 151,
            ..request()
        })
        .await;

    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.requests, 3);
    assert_eq!(report.raw_hits, 151);
    assert_eq!(report.candidates.len(), 2);
    assert!(
        server.max_in_flight() >= 2,
        "efetch batches should run concurrently, max in flight: {}",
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
            .any(|message| message == "PubMed 获取摘要：共 2 批…")
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "PubMed 获取摘要：2/2 批完成")
    );
    let last_source = snapshots
        .last()
        .and_then(|snapshot| snapshot.sources.first())
        .unwrap();
    assert_eq!(last_source.percent, 90);
    assert_eq!(last_source.raw_hits, 151);
}

#[tokio::test]
async fn skips_already_known_candidates() {
    use std::collections::BTreeSet;

    use dailypaper_collector::dedup_keys;

    let server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["12345678", "99999999"]}}).to_string(),
        ),
        MockResponse::xml(200, efetch_xml()),
    ])
    .await;
    let mut known = BTreeSet::new();
    known.extend(dedup_keys("10.1000/pubmed.1", "Genome sequencing study"));
    let provider =
        PubMedProvider::new(config(&server.base_url), fetcher()).with_known_keys(Arc::new(known));
    let report = provider.collect(&request()).await;
    assert!(report.ok(), "{:?}", report.error);
    assert_eq!(report.skipped_known, 1);
    assert!(report.candidates.is_empty());
    assert_eq!(report.requests, 2);
}
