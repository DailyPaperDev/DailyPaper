use std::collections::BTreeMap;

use dailypaper_storage::{LibraryPaperInput, LibraryPaperMetadata, Storage};
use serde_json::json;
use tempfile::tempdir;

mod support;

use dailypaper_collector::{
    CollectError, CollectOptions, CollectorConfig, JournalGroups, SourceConfig, TagRule, collect,
    dedup_keys, resolve_window_at,
};
use support::{MockResponse, MockServer};

const ABSTRACT: &str = "A sufficiently long abstract describing genome sequencing methods and results for collector service tests.";

fn config(epmc_url: &str, pubmed_url: &str) -> CollectorConfig {
    let mut sources = BTreeMap::new();
    if !epmc_url.is_empty() {
        sources.insert(
            "europepmc".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: epmc_url.to_owned(),
                categories: Vec::new(),
                ..Default::default()
            },
        );
    }
    if !pubmed_url.is_empty() {
        sources.insert(
            "pubmed".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: pubmed_url.to_owned(),
                categories: Vec::new(),
                ..Default::default()
            },
        );
    }
    CollectorConfig {
        keywords: vec!["genome".to_owned()],
        journals: JournalGroups {
            core: vec!["Nature".to_owned()],
            extended: vec!["Cell".to_owned()],
        },
        journal_issns: BTreeMap::from([
            ("Nature".to_owned(), vec!["0028-0836".to_owned()]),
            ("Cell".to_owned(), vec!["0092-8674".to_owned()]),
        ]),
        tag_rules: vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }],
        sources,
        schedule: Default::default(),
        timeout_seconds: 5,
        retries: 0,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        max_per_source: 10,
        concurrency: 16,
        window_days: 7,
        min_abstract_chars: 40,
        contact_email: String::new(),
        user_agent: "DailyPaper-test".to_owned(),
    }
}

fn epmc_result(id: &str, doi: &str, title: &str, journal: &str) -> serde_json::Value {
    json!({
        "id": id,
        "source": "PPR",
        "title": title,
        "doi": doi,
        "journalTitle": journal,
        "firstPublicationDate": "2026-12-19",
        "abstractText": ABSTRACT,
        "keywordList": {"keyword": ["nanopore", "genome"]},
    })
}

fn epmc_payload(items: Vec<serde_json::Value>) -> String {
    json!({"resultList": {"result": items}}).to_string()
}

fn pubmed_xml(articles: &[(&str, &str, &str, &str)]) -> String {
    let mut body = String::from("<?xml version=\"1.0\"?><PubmedArticleSet>");
    for (pmid, doi, title, journal) in articles {
        body.push_str(&format!(
            r#"<PubmedArticle>
  <MedlineCitation>
    <PMID>{pmid}</PMID>
    <Article>
      <Journal><Title>{journal}</Title><JournalIssue><PubDate><Year>2026</Year><Month>12</Month><Day>19</Day></PubDate></JournalIssue></Journal>
      <ArticleTitle>{title}</ArticleTitle>
      <Abstract><AbstractText>{ABSTRACT}</AbstractText></Abstract>
    </Article>
    <KeywordList><Keyword>long-read</Keyword></KeywordList>
  </MedlineCitation>
  <PubmedData>
    <ArticleIdList>
      <ArticleId IdType="pubmed">{pmid}</ArticleId>
      <ArticleId IdType="doi">{doi}</ArticleId>
    </ArticleIdList>
  </PubmedData>
</PubmedArticle>"#
        ));
    }
    body.push_str("</PubmedArticleSet>");
    body
}

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

fn options_for(date: &str) -> CollectOptions {
    CollectOptions {
        since: Some("2026-12-13".to_owned()),
        until: Some(date.to_owned()),
        collected_date: Some(date.to_owned()),
        ..Default::default()
    }
}

#[test]
fn resolves_window_from_arguments_latest_run_and_today() {
    let base = config("https://epmc.example", "https://pubmed.example");
    let resolved = resolve_window_at(&base, None, Some("2026-01-03"), None, None, "2026-12-21");
    assert_eq!(resolved.since, "2025-12-27");
    assert_eq!(resolved.until, "2026-01-03");
    assert_eq!(resolved.collected_date, "2026-12-21");

    let resolved = resolve_window_at(
        &base,
        None,
        None,
        Some("2026-12-19"),
        Some("2026-12-20"),
        "2026-12-21",
    );
    assert_eq!(resolved.since, "2026-12-13");
    assert_eq!(resolved.until, "2026-12-20");
    assert_eq!(resolved.collected_date, "2026-12-19");

    let resolved = resolve_window_at(&base, None, None, None, None, "2026-12-21");
    assert_eq!(resolved.since, "2026-12-14");
    assert_eq!(resolved.until, "2026-12-21");
    assert_eq!(resolved.collected_date, "2026-12-21");

    let resolved = resolve_window_at(
        &base,
        Some("2026-12-01"),
        Some("bad-date"),
        None,
        None,
        "2026-12-21",
    );
    assert_eq!(resolved.since, "2026-12-01");
    assert_eq!(resolved.until, "bad-date");

    let resolved = resolve_window_at(&base, None, Some("bad-date"), None, None, "2026-12-21");
    assert_eq!(resolved.since, "bad-date");
    assert_eq!(resolved.until, "bad-date");
}

#[tokio::test]
async fn collects_from_both_providers_deduplicates_and_persists_sources() {
    let epmc_server = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![
            epmc_result("PPR1", "10.1000/shared", "Shared paper", "Nature"),
            epmc_result("PPR2", "10.1000/epmc", "EPMC paper", "Nature"),
        ]),
    )])
    .await;
    let pubmed_server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["111", "222"]}}).to_string(),
        ),
        MockResponse::xml(
            200,
            pubmed_xml(&[
                ("111", "10.1000/SHARED", "Shared paper", "Nature"),
                ("222", "10.1000/pubmed-cell", "Cell paper", "Cell"),
            ]),
        ),
    ])
    .await;
    let (_temp, storage) = new_storage().await;
    let cfg = config(&epmc_server.base_url, &pubmed_server.base_url);
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.limit = Some(5);

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert!(!report.dry_run);
    assert_eq!(report.since, "2026-12-13");
    assert_eq!(report.until, "2026-12-21");
    assert_eq!(report.collected_date, "2026-12-21");
    assert_eq!(
        report.journals,
        vec!["Nature".to_owned(), "Cell".to_owned()]
    );
    assert_eq!(report.sources.len(), 2);
    assert_eq!(report.sources[0].source, "europepmc");
    assert!(report.sources[0].ok());
    assert_eq!(report.sources[1].source, "pubmed");
    assert!(report.sources[1].ok());
    assert_eq!(report.raw_hits, 4);
    assert_eq!(report.deduplicated, 1);
    assert_eq!(report.skipped_late, 0);
    assert_eq!(report.new_candidates.len(), 3);
    assert_eq!(report.applied, 3);
    assert!(report.staging_path.ends_with("collector/latest.json"));
    assert!(!report.started_at.is_empty());

    let dict = report.as_dict();
    assert_eq!(dict["dryRun"], json!(false));
    assert_eq!(dict["newCount"], json!(3));
    assert_eq!(dict["applied"], json!(3));
    assert_eq!(dict["sources"][0]["newCandidates"], json!(2));
    assert_eq!(dict["sources"][1]["newCandidates"], json!(2));

    let keys = storage.existing_paper_keys().await.unwrap();
    assert_eq!(keys.len(), 3);
    assert_eq!(
        storage.meta_value("latestRun").await.unwrap().as_deref(),
        Some("2026-12-21")
    );
    assert!(
        storage
            .meta_value("lastSyncAt")
            .await
            .unwrap()
            .is_some_and(|value| value.ends_with('Z'))
    );
    for candidate in &report.new_candidates {
        let sources = storage.paper_sources(&candidate.id).await.unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].source, candidate.source);
        assert_eq!(sources[0].source_id, candidate.source_id);
        assert_eq!(sources[0].authors, candidate.authors);
        assert_eq!(sources[0].extra, candidate.extra);
    }
}

#[tokio::test]
async fn skips_papers_already_persisted_in_storage() {
    let first_epmc = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![epmc_result(
            "PPR1",
            "10.1000/repeat",
            "Repeat paper",
            "Nature",
        )]),
    )])
    .await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config(&first_epmc.base_url, "");
    let mut options = options_for("2026-12-21");
    options.apply = true;

    let first = collect(&cfg, &storage, &options).await.unwrap();
    assert_eq!(first.applied, 1);
    assert_eq!(first.new_candidates.len(), 1);

    let second_epmc = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![epmc_result(
            "PPR2",
            "10.1000/REPEAT",
            "Repeat paper duplicate",
            "Nature",
        )]),
    )])
    .await;
    cfg.sources.insert(
        "europepmc".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: second_epmc.base_url.clone(),
            categories: Vec::new(),
            ..Default::default()
        },
    );
    let mut second_options = options_for("2026-12-22");
    second_options.apply = true;
    let second = collect(&cfg, &storage, &second_options).await.unwrap();
    assert_eq!(second.deduplicated, 1);
    assert!(second.new_candidates.is_empty());
    assert_eq!(second.applied, 0);
    assert_eq!(storage.existing_paper_keys().await.unwrap().len(), 1);
    assert_eq!(
        storage.meta_value("latestRun").await.unwrap().as_deref(),
        Some("2026-12-22")
    );
}

#[tokio::test]
async fn dry_run_reports_without_writing_and_honors_seen_keys() {
    let epmc_server = MockServer::start(vec![
        MockResponse::json(
            200,
            epmc_payload(vec![epmc_result(
                "PPR1",
                "10.1000/dry",
                "Dry paper",
                "Nature",
            )]),
        ),
        MockResponse::json(
            200,
            epmc_payload(vec![epmc_result(
                "PPR1",
                "10.1000/dry",
                "Dry paper",
                "Nature",
            )]),
        ),
    ])
    .await;
    let (_temp, storage) = new_storage().await;
    let cfg = config(&epmc_server.base_url, "");

    let mut seen_options = options_for("2026-12-21");
    seen_options.seen_keys = dedup_keys("10.1000/dry", "ignored");
    let seen = collect(&cfg, &storage, &seen_options).await.unwrap();
    assert!(seen.dry_run);
    assert_eq!(seen.deduplicated, 1);
    assert!(seen.new_candidates.is_empty());
    assert_eq!(seen.applied, 0);

    let fresh_options = options_for("2026-12-21");
    let fresh = collect(&cfg, &storage, &fresh_options).await.unwrap();
    assert!(fresh.dry_run);
    assert_eq!(fresh.deduplicated, 0);
    assert_eq!(fresh.new_candidates.len(), 1);
    assert_eq!(fresh.applied, 0);
    assert!(storage.existing_paper_keys().await.unwrap().is_empty());
    assert_eq!(storage.meta_value("latestRun").await.unwrap(), None);
}

#[tokio::test]
async fn validates_source_selection_window_and_empty_sources() {
    let (_temp, storage) = new_storage().await;
    let base = config("https://epmc.example", "https://pubmed.example");

    let mut options = options_for("2026-12-21");
    options.source = Some("crossref".to_owned());
    assert!(matches!(
        collect(&base, &storage, &options).await,
        Err(CollectError::UnknownSource(source)) if source == "crossref"
    ));

    let mut only_epmc = config("https://epmc.example", "");
    only_epmc.sources.get_mut("europepmc").unwrap().enabled = true;
    let mut pubmed_options = options_for("2026-12-21");
    pubmed_options.source = Some("pubmed".to_owned());
    assert!(matches!(
        collect(&only_epmc, &storage, &pubmed_options).await,
        Err(CollectError::SourceNotEnabled(source)) if source == "pubmed"
    ));

    let mut no_sources = base.clone();
    for source in no_sources.sources.values_mut() {
        source.enabled = false;
    }
    assert!(matches!(
        collect(&no_sources, &storage, &options_for("2026-12-21")).await,
        Err(CollectError::NoEnabledSources)
    ));

    let mut invalid_window = options_for("2026-12-21");
    invalid_window.since = Some("2026-12-22".to_owned());
    invalid_window.until = Some("2026-12-21".to_owned());
    assert!(matches!(
        collect(&base, &storage, &invalid_window).await,
        Err(CollectError::InvalidWindow)
    ));
}

#[tokio::test]
async fn filters_selected_source_and_journals() {
    let unused_epmc = MockServer::start(Vec::new()).await;
    let pubmed_server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"esearchresult": {"idlist": ["111"]}}).to_string(),
        ),
        MockResponse::xml(
            200,
            pubmed_xml(&[("111", "10.1000/pubmed", "PubMed paper", "Nature")]),
        ),
    ])
    .await;
    let (_temp, storage) = new_storage().await;
    let cfg = config(&unused_epmc.base_url, &pubmed_server.base_url);
    let mut options = options_for("2026-12-21");
    options.source = Some("pubmed".to_owned());
    options.journals = Some(vec!["Nature".to_owned()]);

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].source, "pubmed");
    assert_eq!(report.journals, vec!["Nature".to_owned()]);
    assert_eq!(report.new_candidates.len(), 1);
    assert!(unused_epmc.requests().is_empty());
}

#[tokio::test]
async fn isolates_provider_failure_and_keeps_other_source_results() {
    let epmc_server = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![epmc_result(
            "PPR1",
            "10.1000/epmc-only",
            "EPMC paper",
            "Nature",
        )]),
    )])
    .await;
    let failing_pubmed = MockServer::start(vec![MockResponse::text(500, "upstream error")]).await;
    let (_temp, storage) = new_storage().await;
    let cfg = config(&epmc_server.base_url, &failing_pubmed.base_url);
    let mut options = options_for("2026-12-21");
    options.apply = true;

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert_eq!(report.sources.len(), 2);
    assert!(report.sources[0].ok());
    assert!(!report.sources[1].ok());
    assert!(report.sources[1].error.is_some());
    assert_eq!(report.raw_hits, 1);
    assert_eq!(report.new_candidates.len(), 1);
    assert_eq!(report.applied, 1);
    assert_eq!(storage.existing_paper_keys().await.unwrap().len(), 1);
}

#[tokio::test]
async fn collects_biorxiv_preprints_and_persists_extended_group() {
    let payload = json!({
        "messages": [{"status": "ok", "total": "1", "cursor": 0, "count": 1}],
        "collection": [{
            "doi": "10.1101/2026.12.19.123456",
            "title": "Genome preprint from bioRxiv",
            "authors": "Ada Lovelace; Grace Hopper",
            "date": "2026-12-19",
            "version": "1",
            "type": "new results",
            "category": "genomics",
            "license": "cc_by",
            "abstract": ABSTRACT,
            "published": "NA",
            "server": "bioRxiv"
        }]
    })
    .to_string();
    let server = MockServer::start(vec![MockResponse::json(200, payload)]).await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config("", "");
    cfg.sources.insert(
        "biorxiv".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: server.base_url.clone(),
            categories: vec!["Genomics".to_owned()],
            ..Default::default()
        },
    );
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.source = Some("biorxiv".to_owned());

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert!(report.sources[0].ok(), "{:?}", report.sources[0].error);
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].source, "biorxiv");
    assert_eq!(report.raw_hits, 1);
    assert_eq!(report.new_candidates.len(), 1);
    let candidate = &report.new_candidates[0];
    assert_eq!(candidate.journal, "bioRxiv");
    assert_eq!(candidate.journal_group, "extended");
    assert_eq!(report.applied, 1);
    let requests = server.requests();
    let request = &requests[0];
    assert!(request.target.contains("category=genomics"));

    let papers = storage.list_papers().await.unwrap();
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].journal, "bioRxiv");
    assert_eq!(papers[0].doi, "10.1101/2026.12.19.123456");
    let sources = storage.paper_sources(&candidate.id).await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].source, "biorxiv");
    assert_eq!(sources[0].source_id, "10.1101/2026.12.19.123456");
    let journals = storage.journal_groups().await.unwrap();
    assert!(journals.extended.contains(&"bioRxiv".to_owned()));
}

#[tokio::test]
async fn collects_biorxiv_with_overridden_categories() {
    let payload = json!({
        "messages": [{"status": "ok", "total": "1", "cursor": 0, "count": 1}],
        "collection": [{
            "doi": "10.1101/2026.12.19.654321",
            "title": "Genome preprint in cell biology",
            "authors": "Ada Lovelace; Grace Hopper",
            "date": "2026-12-19",
            "version": "1",
            "type": "new results",
            "category": "cell biology",
            "license": "cc_by",
            "abstract": ABSTRACT,
            "published": "NA",
            "server": "bioRxiv"
        }]
    })
    .to_string();
    let server = MockServer::start(vec![MockResponse::json(200, payload)]).await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config("", "");
    cfg.sources.insert(
        "biorxiv".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: server.base_url.clone(),
            categories: vec!["Genomics".to_owned()],
            ..Default::default()
        },
    );
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.source = Some("biorxiv".to_owned());
    options.biorxiv_categories = Some(vec!["Cell Biology".to_owned()]);

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert!(report.sources[0].ok(), "{:?}", report.sources[0].error);
    assert_eq!(report.new_candidates.len(), 1);
    assert_eq!(report.new_candidates[0].doi, "10.1101/2026.12.19.654321");
    let requests = server.requests();
    let request = &requests[0];
    assert!(request.target.contains("category=cell_biology"));
    assert!(!request.target.contains("category=genomics"));
}

#[tokio::test]
async fn collects_arxiv_with_selected_categories_and_persists_source() {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
  <opensearch:totalResults>1</opensearch:totalResults>
  <entry>
    <id>https://arxiv.org/abs/2412.12345v2</id>
    <published>2026-12-19T12:00:00Z</published>
    <title>Genome foundation model from arXiv</title>
    <summary>{ABSTRACT}</summary>
    <author><name>Ada Lovelace</name></author>
    <arxiv:primary_category term="cs.LG"/>
    <category term="cs.LG"/>
    <link title="pdf" href="https://arxiv.org/pdf/2412.12345v2" type="application/pdf"/>
  </entry>
</feed>"#
    );
    let server = MockServer::start(vec![MockResponse::xml(200, xml)]).await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config("", "");
    cfg.sources.insert(
        "arxiv".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: server.base_url.clone(),
            categories: vec!["q-bio.GN".to_owned()],
            ..Default::default()
        },
    );
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.source = Some("arxiv".to_owned());
    options.arxiv_categories = Some(vec!["cs.LG".to_owned()]);

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert!(report.sources[0].ok(), "{:?}", report.sources[0].error);
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].source, "arxiv");
    assert_eq!(report.new_candidates.len(), 1);
    assert_eq!(report.applied, 1);

    let candidate = &report.new_candidates[0];
    assert_eq!(candidate.source, "arxiv");
    assert_eq!(candidate.journal, "arXiv");
    assert_eq!(candidate.journal_group, "extended");
    assert_eq!(candidate.doi, "10.48550/arxiv.2412.12345");
    let request = server.requests().remove(0);
    assert!(request.target.contains("cs.LG"));
    assert!(request.target.contains("submittedDate"));
    assert!(!request.target.contains("q-bio.GN"));

    let papers = storage.list_papers().await.unwrap();
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].journal, "arXiv");
    assert_eq!(papers[0].doi, "10.48550/arxiv.2412.12345");
    let sources = storage.paper_sources(&candidate.id).await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].source, "arxiv");
    assert_eq!(sources[0].source_id, "2412.12345");
    let journals = storage.journal_groups().await.unwrap();
    assert!(journals.extended.contains(&"arXiv".to_owned()));
}

#[tokio::test]
async fn collects_openalex_supplemental_papers_and_keeps_them_in_pool() {
    let payload = json!({
        "results": [{
            "id": "https://openalex.org/W123",
            "doi": "https://doi.org/10.1000/openalex",
            "title": "Genome paper from OpenAlex",
            "publication_date": "2026-12-19",
            "authorships": [{"author": {"display_name": "Ada Lovelace"}}],
            "primary_location": {
                "landing_page_url": "https://example.org/openalex",
                "source": {"display_name": "Nature", "issn": ["0028-0836"]}
            },
            "type": "article",
            "abstract_inverted_index": {
                "Genome": [0],
                "paper": [1],
                "without": [2],
                "abstract": [3]
            }
        }]
    })
    .to_string();
    let server = MockServer::start(vec![MockResponse::json(200, payload)]).await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config("", "");
    cfg.sources.insert(
        "openalex".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: format!("{}/works", server.base_url),
            categories: Vec::new(),
            journals: vec!["Nature".to_owned()],
            ..Default::default()
        },
    );
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.source = Some("openalex".to_owned());

    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert!(report.sources[0].ok(), "{:?}", report.sources[0].error);
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].source, "openalex");
    assert_eq!(report.new_candidates.len(), 1);
    assert_eq!(report.applied, 1);
    let candidate = &report.new_candidates[0];
    assert_eq!(candidate.source, "openalex");
    assert_eq!(candidate.source_id, "W123");
    assert_eq!(candidate.abstract_text, "Genome paper without abstract");

    let papers = storage.list_pool_papers().await.unwrap();
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].doi, "10.1000/openalex");
    let sources = storage.paper_sources(&candidate.id).await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].source, "openalex");
    assert_eq!(sources[0].source_id, "W123");
    let request = server.requests().remove(0);
    assert!(request.target.contains("primary_location.source.issn"));
    assert!(request.target.contains("0028-0836"));
}

#[test]
fn resolves_and_validates_explicit_collect_ranges() {
    use dailypaper_collector::{CollectRange, MAX_COLLECT_RANGE_DAYS, ResolvedCollectRange};

    let today = "2026-12-23";
    let recent = CollectRange {
        days: Some(30),
        ..Default::default()
    }
    .resolve(today)
    .unwrap()
    .unwrap();
    assert_eq!(
        recent,
        ResolvedCollectRange {
            since: "2026-11-24".to_owned(),
            until: "2026-12-23".to_owned(),
        }
    );
    let one_day = CollectRange {
        days: Some(1),
        ..Default::default()
    }
    .resolve(today)
    .unwrap()
    .unwrap();
    assert_eq!(one_day.since, "2026-12-23");
    assert_eq!(one_day.until, "2026-12-23");

    let custom = CollectRange {
        since: Some(" 2026-12-01 ".to_owned()),
        until: Some("2026-12-23".to_owned()),
        days: None,
    }
    .resolve(today)
    .unwrap()
    .unwrap();
    assert_eq!(custom.since, "2026-12-01");
    assert_eq!(custom.until, "2026-12-23");

    assert!(CollectRange::default().resolve(today).unwrap().is_none());
    for invalid in [
        CollectRange {
            days: Some(0),
            ..Default::default()
        },
        CollectRange {
            days: Some(MAX_COLLECT_RANGE_DAYS + 1),
            ..Default::default()
        },
        CollectRange {
            since: Some("2026-12-23".to_owned()),
            until: Some("2026-12-01".to_owned()),
            days: None,
        },
        CollectRange {
            since: Some("2026-02-30".to_owned()),
            until: Some("2026-03-01".to_owned()),
            days: None,
        },
        CollectRange {
            since: Some("2026-12-01".to_owned()),
            until: None,
            days: None,
        },
        CollectRange {
            since: Some("2026-12-01".to_owned()),
            until: Some("2026-12-23".to_owned()),
            days: Some(30),
        },
        CollectRange {
            since: Some("2010-01-01".to_owned()),
            until: Some("2026-12-23".to_owned()),
            days: None,
        },
    ] {
        assert!(matches!(
            invalid.resolve(today),
            Err(CollectError::InvalidRange(_))
        ));
    }
}

#[tokio::test]
async fn overlapping_range_collection_skips_known_and_does_not_duplicate() {
    let first_server = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![epmc_result(
            "PPR1",
            "10.1000/overlap",
            "Overlap paper",
            "Nature",
        )]),
    )])
    .await;
    let second_server = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![
            epmc_result(
                "PPR1",
                "https://doi.org/10.1000/OVERLAP",
                "Overlap paper.",
                "Nature",
            ),
            epmc_result("PPR2", "10.1000/new", "New paper", "Nature"),
        ]),
    )])
    .await;
    let (_temp, storage) = new_storage().await;
    let mut cfg = config(&first_server.base_url, "");
    let mut first = options_for("2026-12-21");
    first.apply = true;
    first.limit = Some(5);
    let first_report = collect(&cfg, &storage, &first).await.unwrap();
    assert_eq!(first_report.applied, 1);
    assert_eq!(first_report.new_candidates.len(), 1);

    cfg.sources.insert(
        "europepmc".to_owned(),
        SourceConfig {
            enabled: true,
            base_url: second_server.base_url.clone(),
            categories: Vec::new(),
            ..Default::default()
        },
    );
    let mut second = options_for("2026-12-21");
    second.since = Some("2026-12-01".to_owned());
    second.until = Some("2026-12-25".to_owned());
    second.apply = true;
    second.limit = Some(5);
    let second_report = collect(&cfg, &storage, &second).await.unwrap();
    assert_eq!(second_report.since, "2026-12-01");
    assert_eq!(second_report.until, "2026-12-25");
    assert_eq!(second_report.deduplicated, 1);
    assert_eq!(second_report.new_candidates.len(), 1);
    assert_eq!(second_report.new_candidates[0].doi, "10.1000/new");
    assert_eq!(second_report.applied, 1);
    assert_eq!(storage.existing_paper_keys().await.unwrap().len(), 2);
    let requests = second_server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].target.contains("2026-12-01"));
    assert!(requests[0].target.contains("2026-12-25"));
}

#[tokio::test]
async fn upgrades_existing_preprint_when_journal_version_is_collected() {
    let (_temp, storage) = new_storage().await;
    let preprint = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: LibraryPaperMetadata {
                doi: "10.1101/2026.12.01.111".to_owned(),
                title: "Preprint upgraded during collection".to_owned(),
                authors: vec!["Ada Lovelace".to_owned()],
                journal: "bioRxiv".to_owned(),
                published: "2026-12-01".to_owned(),
                abstract_text: Some(ABSTRACT.to_owned()),
                url: None,
                keywords: vec!["genome".to_owned()],
                volume: String::new(),
                issue: String::new(),
                pages: String::new(),
                ..Default::default()
            },
            source: "biorxiv".to_owned(),
            source_id: "10.1101/2026.12.01.111".to_owned(),
            source_url: "https://www.biorxiv.org/content/10.1101/2026.12.01.111".to_owned(),
        })
        .await
        .unwrap();
    let paper_id = preprint.paper.id.clone();

    let server = MockServer::start(vec![MockResponse::json(
        200,
        epmc_payload(vec![epmc_result(
            "PPR-JOURNAL",
            "10.1038/journal-upgrade",
            "Preprint upgraded during collection",
            "Nature",
        )]),
    )])
    .await;
    let cfg = config(&server.base_url, "");
    let mut options = options_for("2026-12-21");
    options.apply = true;
    options.limit = Some(5);
    let report = collect(&cfg, &storage, &options).await.unwrap();
    assert_eq!(report.new_candidates.len(), 1);
    assert_eq!(report.new_candidates[0].doi, "10.1038/journal-upgrade");
    assert_eq!(report.applied, 1);

    let keys = storage.existing_paper_keys().await.unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].doi, "10.1038/journal-upgrade");
    assert_eq!(keys[0].title, "Preprint upgraded during collection");
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.all_count, 1);
    assert_eq!(page.items[0].paper.id, paper_id);
    assert_eq!(page.items[0].paper.journal, "Nature");
    let aliases = storage.existing_alias_keys().await.unwrap();
    assert!(
        aliases.contains(&"doi:10.1101/2026.12.01.111".to_owned()),
        "{aliases:?}"
    );
}
