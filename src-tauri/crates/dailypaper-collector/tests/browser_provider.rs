use std::{
    collections::{BTreeSet, VecDeque},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use dailypaper_browser::{ArticleMetadata, JournalMetadata, PageExtraction, PageMode, PublisherId};
use dailypaper_collector::{
    BrowserPageFetcher, BrowserPageRequest, BrowserPageResult, BrowserProvider, CollectOptions,
    CollectorConfig, CollectorManager, collect_with_progress, collect_with_progress_and_browser,
    dedup_keys,
};
use dailypaper_storage::Storage;
use tempfile::tempdir;

const ABSTRACT: &str = "A sufficiently long abstract describing genome assembly and comparative genomics methods in plants.";

struct FakeBrowserFetcher {
    replies: Mutex<VecDeque<Result<BrowserPageResult, String>>>,
    requests: Mutex<Vec<BrowserPageRequest>>,
}

impl FakeBrowserFetcher {
    fn new(replies: Vec<Result<BrowserPageResult, String>>) -> Arc<Self> {
        Arc::new(Self {
            replies: Mutex::new(VecDeque::from(replies)),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn requests(&self) -> Vec<BrowserPageRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl BrowserPageFetcher for FakeBrowserFetcher {
    fn fetch_page<'a>(
        &'a self,
        request: BrowserPageRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrowserPageResult, String>> + Send + 'a>> {
        Box::pin(async move {
            self.requests.lock().unwrap().push(request.clone());
            self.replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("no fake reply configured".to_owned()))
        })
    }
}

fn page_result(
    publisher: PublisherId,
    url: &str,
    journal: &str,
    articles: Vec<ArticleMetadata>,
) -> BrowserPageResult {
    BrowserPageResult {
        publisher,
        mode: PageMode::List,
        url: url.to_owned(),
        final_url: url.to_owned(),
        extraction: PageExtraction {
            journal: Some(JournalMetadata {
                name: Some(journal.to_owned()),
                ..JournalMetadata::default()
            }),
            articles,
            ..PageExtraction::default()
        },
    }
}

fn article(
    doi: &str,
    title: &str,
    journal: Option<&str>,
    issn: Option<&str>,
    published: &str,
    abstract_text: &str,
) -> ArticleMetadata {
    ArticleMetadata {
        source_id: None,
        title: Some(title.to_owned()),
        authors: vec!["Ada Lovelace".to_owned()],
        abstract_text: Some(abstract_text.to_owned()),
        doi: Some(doi.to_owned()),
        journal: journal.map(str::to_owned),
        issn: issn.map(str::to_owned),
        publisher: Some("Publisher".to_owned()),
        published_at: Some(published.to_owned()),
        volume: Some("17".to_owned()),
        issue: Some("1".to_owned()),
        pages: Some("101".to_owned()),
        language: Some("en".to_owned()),
        article_type: Some("Original Research".to_owned()),
        keywords: vec!["long-read".to_owned()],
        url: Some(format!("https://example.test/{doi}")),
        pdf_url: Some(format!("https://example.test/{doi}.pdf")),
    }
}

fn frontiers_config() -> CollectorConfig {
    CollectorConfig::from_json_str(
        r#"{
            "keywords": ["genome"],
            "journals": {"core": [], "extended": ["Frontiers in Plant Science"]},
            "journalIssns": {"Frontiers in Plant Science": ["1664-462X"]},
            "minAbstractChars": 40,
            "sources": {
                "frontiers": {
                    "enabled": true,
                    "maxPages": 2,
                    "journalUrls": {
                        "Frontiers in Plant Science": "https://www.frontiersin.org/journals/plant-science/articles"
                    }
                }
            }
        }"#,
    )
    .unwrap()
}

fn request() -> dailypaper_collector::CollectRequest {
    dailypaper_collector::CollectRequest {
        since: "2026-12-20".to_owned(),
        until: "2026-12-28".to_owned(),
        limit: 10,
        collected_date: "2026-12-28".to_owned(),
    }
}

#[tokio::test]
async fn frontiers_provider_maps_fields_filters_and_skips_known_papers() {
    let mut kept = article(
        "10.3389/fpls.2026.1",
        "Genome assembly in crops",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-28",
        ABSTRACT,
    );
    kept.source_id = Some("101".to_owned());

    let fallback_journal = article(
        "10.3389/fpls.2026.2",
        "Comparative genome study",
        None,
        None,
        "2026-12-27",
        ABSTRACT,
    );
    let too_old = article(
        "10.3389/fpls.2026.3",
        "Genome paper outside window",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-01",
        ABSTRACT,
    );
    let no_keyword = article(
        "10.3389/fpls.2026.4",
        "Plant photosynthesis study",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-26",
        "A sufficiently long abstract about photosynthesis and chloroplast biology in plants.",
    );
    let known = article(
        "10.3389/fpls.2026.99",
        "Known genome paper",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-25",
        ABSTRACT,
    );
    let duplicate = article(
        "10.3389/fpls.2026.1",
        "Duplicate genome paper",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-24",
        ABSTRACT,
    );
    let url = "https://www.frontiersin.org/journals/plant-science/articles";
    let fetcher = FakeBrowserFetcher::new(vec![Ok(page_result(
        PublisherId::Frontiers,
        url,
        "Frontiers in Plant Science",
        vec![
            kept,
            fallback_journal,
            too_old,
            no_keyword,
            known,
            duplicate,
        ],
    ))]);
    let known_keys = Arc::new(
        dedup_keys("10.3389/fpls.2026.99", "Known genome paper")
            .into_iter()
            .collect::<BTreeSet<_>>(),
    );

    let provider =
        BrowserProvider::frontiers(frontiers_config(), fetcher.clone()).with_known_keys(known_keys);
    let report = provider.collect(&request()).await;

    let requests = fetcher.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].publisher, PublisherId::Frontiers);
    assert_eq!(requests[0].mode, PageMode::List);
    assert_eq!(requests[0].url, url);
    assert_eq!(requests[0].max_pages, 2);
    assert!(!requests[0].force_refresh);

    assert_eq!(report.error, None);
    assert_eq!(report.requests, 1);
    assert_eq!(report.raw_hits, 5);
    assert_eq!(report.skipped_known, 1);
    assert_eq!(report.candidates.len(), 2);

    let first = &report.candidates[0];
    assert_eq!(first.source, "frontiers");
    assert_eq!(first.source_id, "101");
    assert_eq!(first.doi, "10.3389/fpls.2026.1");
    assert_eq!(first.journal, "Frontiers in Plant Science");
    assert_eq!(first.journal_group, "extended");
    assert_eq!(first.issn, "1664-462X");
    assert_eq!(first.published, "2026-12-28");
    assert_eq!(first.authors, vec!["Ada Lovelace"]);
    assert!(first.tags.contains(&"long-read".to_owned()));
    assert_eq!(first.extra["volume"], "17");
    assert_eq!(first.extra["issue"], "1");
    assert_eq!(first.extra["pages"], "101");
    assert_eq!(first.extra["articleType"], "Original Research");
    assert_eq!(first.extra["language"], "en");
    assert_eq!(
        first.extra["pdfUrl"],
        "https://example.test/10.3389/fpls.2026.1.pdf"
    );
    assert_eq!(first.extra["publisher"], "Publisher");

    let second = &report.candidates[1];
    assert_eq!(second.doi, "10.3389/fpls.2026.2");
    assert_eq!(second.journal, "Frontiers in Plant Science");
    assert_eq!(second.issn, "1664-462X");
    assert_eq!(second.source_id, "10.3389/fpls.2026.2");
}

#[tokio::test]
async fn mdpi_provider_preserves_partial_results_when_one_target_fails() {
    let config = CollectorConfig::from_json_str(
        r#"{
            "keywords": ["genome"],
            "journals": {"core": [], "extended": ["Remote Sensing", "Sensors"]},
            "journalIssns": {
                "Remote Sensing": ["2072-4292"],
                "Sensors": ["1424-8220"]
            },
            "minAbstractChars": 40,
            "sources": {
                "mdpi": {
                    "enabled": true,
                    "maxPages": 3,
                    "journalUrls": {
                        "Remote Sensing": "https://www.mdpi.com/journal/remotesensing/most-recent",
                        "Sensors": "https://www.mdpi.com/journal/sensors/most-recent"
                    }
                }
            }
        }"#,
    )
    .unwrap();
    let sensors_article = article(
        "10.3390/s26123456",
        "Genome sensing with wearables",
        Some("Sensors"),
        Some("1424-8220"),
        "2026-12-27",
        ABSTRACT,
    );
    let fetcher = FakeBrowserFetcher::new(vec![
        Err("策略冷却中".to_owned()),
        Ok(page_result(
            PublisherId::Mdpi,
            "https://www.mdpi.com/journal/sensors/most-recent",
            "Sensors",
            vec![sensors_article],
        )),
    ]);
    let provider = BrowserProvider::mdpi(config, fetcher.clone());
    let report = provider.collect(&request()).await;

    let requests = fetcher.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].publisher, PublisherId::Mdpi);
    assert!(requests[0].url.contains("remotesensing"));
    assert_eq!(requests[0].max_pages, 3);
    assert!(requests[1].url.contains("sensors"));

    assert_eq!(report.requests, 1);
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].source, "mdpi");
    assert_eq!(report.candidates[0].doi, "10.3390/s26123456");
    assert_eq!(report.candidates[0].journal, "Sensors");
    let error = report.error.expect("partial error is reported");
    assert!(error.contains("Remote Sensing"));
    assert!(error.contains("策略冷却中"));
}

#[tokio::test]
async fn provider_only_fetches_selected_tracked_journals() {
    let config = CollectorConfig::from_json_str(
        r#"{
            "keywords": ["genome"],
            "journals": {"core": [], "extended": ["Robotics"]},
            "journalIssns": {"Robotics": ["2218-6581"]},
            "minAbstractChars": 40,
            "sources": {
                "mdpi": {
                    "enabled": true,
                    "maxPages": 2,
                    "journalUrls": {
                        "Remote Sensing": "/journal/remotesensing/most-recent",
                        "Robotics": "/journal/robotics/most-recent"
                    }
                }
            }
        }"#,
    )
    .unwrap();
    let article = article(
        "10.3390/robotics12001234",
        "Genome robotics",
        Some("Robotics"),
        Some("2218-6581"),
        "2026-12-27",
        ABSTRACT,
    );
    let fetcher = FakeBrowserFetcher::new(vec![Ok(page_result(
        PublisherId::Mdpi,
        "https://www.mdpi.com/journal/robotics/most-recent",
        "Robotics",
        vec![article],
    ))]);
    let provider = BrowserProvider::mdpi(config, fetcher.clone());
    let report = provider.collect(&request()).await;

    let requests = fetcher.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://www.mdpi.com/journal/robotics/most-recent"
    );
    assert_eq!(report.error, None);
    assert_eq!(report.candidates.len(), 1);
}

#[tokio::test]
async fn provider_rejects_missing_or_disallowed_target_urls_before_fetch() {
    let missing = CollectorConfig::from_json_str(
        r#"{
            "keywords": ["genome"],
            "journals": {"core": [], "extended": ["Sensors"]},
            "sources": {"mdpi": {"enabled": true}}
        }"#,
    )
    .unwrap();
    let fetcher = FakeBrowserFetcher::new(Vec::new());
    let report = BrowserProvider::mdpi(missing, fetcher.clone())
        .collect(&request())
        .await;
    assert!(report.error.unwrap().contains("未配置 MDPI 期刊列表 URL"));
    assert!(fetcher.requests().is_empty());

    let disallowed = CollectorConfig::from_json_str(
        r#"{
            "keywords": ["genome"],
            "journals": {"core": [], "extended": ["Sensors"]},
            "sources": {
                "mdpi": {
                    "enabled": true,
                    "journalUrls": {"Sensors": "https://evil.example/sensors"}
                }
            }
        }"#,
    )
    .unwrap();
    let fetcher = FakeBrowserFetcher::new(Vec::new());
    let report = BrowserProvider::mdpi(disallowed, fetcher.clone())
        .collect(&request())
        .await;
    assert!(report.error.unwrap().contains("不可用"));
    assert!(fetcher.requests().is_empty());
}

#[tokio::test]
async fn service_wires_browser_provider_and_reports_missing_runtime() {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    let config = frontiers_config();
    let url = "https://www.frontiersin.org/journals/plant-science/articles";
    let article = article(
        "10.3389/fpls.2026.7",
        "Genome sequencing pipeline",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        "2026-12-27",
        ABSTRACT,
    );
    let fetcher = FakeBrowserFetcher::new(vec![Ok(page_result(
        PublisherId::Frontiers,
        url,
        "Frontiers in Plant Science",
        vec![article],
    ))]);
    let options = CollectOptions {
        source: Some("frontiers".to_owned()),
        journals: Some(vec!["Frontiers in Plant Science".to_owned()]),
        since: Some("2026-12-22".to_owned()),
        until: Some("2026-12-28".to_owned()),
        collected_date: Some("2026-12-28".to_owned()),
        limit: Some(10),
        apply: true,
        ..Default::default()
    };
    let report =
        collect_with_progress_and_browser(&config, &storage, &options, None, Some(fetcher))
            .await
            .unwrap();
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].source, "frontiers");
    assert_eq!(report.sources[0].error, None);
    assert_eq!(report.sources[0].candidates.len(), 1);
    assert_eq!(report.applied, 1);
    assert_eq!(storage.health().await.unwrap().paper_count, 1);

    let without_runtime = collect_with_progress(
        &config,
        &storage,
        &CollectOptions {
            source: Some("frontiers".to_owned()),
            journals: Some(vec!["Frontiers in Plant Science".to_owned()]),
            since: Some("2026-12-22".to_owned()),
            until: Some("2026-12-29".to_owned()),
            collected_date: Some("2026-12-29".to_owned()),
            apply: false,
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(without_runtime.sources.len(), 1);
    assert!(
        without_runtime.sources[0]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("浏览器采集运行时未初始化"))
    );
}

#[tokio::test]
async fn manager_scheduled_run_uses_registered_browser_fetcher() {
    const NOON_SHANGHAI_2026_12_22: i64 = 1_797_912_000;

    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let url = "https://www.frontiersin.org/journals/plant-science/articles";
    let today = dailypaper_collector::time::shanghai_today();
    let article = article(
        "10.3389/fpls.2026.8",
        "Scheduled genome sequencing paper",
        Some("Frontiers in Plant Science"),
        Some("1664-462X"),
        &today,
        ABSTRACT,
    );
    let fetcher = FakeBrowserFetcher::new(vec![Ok(page_result(
        PublisherId::Frontiers,
        url,
        "Frontiers in Plant Science",
        vec![article],
    ))]);
    let manager = Arc::new(CollectorManager::new(storage, frontiers_config()));
    manager.set_browser_fetcher(fetcher.clone());

    let started = manager
        .tick(NOON_SHANGHAI_2026_12_22)
        .await
        .expect("scheduled browser collection should be due");
    assert!(started.ok, "{:?}", started.error);

    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        let status = manager.status().await.unwrap();
        if !status.running {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "scheduled browser collection did not finish in time"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };

    assert!(status.last_error.is_none(), "{:?}", status.last_error);
    assert!(status.has_papers);
    assert_eq!(status.paper_count, 1);
    let report = status.last_report.expect("report should be recorded");
    assert_eq!(report["sources"][0]["source"].as_str(), Some("frontiers"));
    assert_eq!(report["applied"].as_u64(), Some(1));
    assert_eq!(fetcher.requests().len(), 1);
    assert_eq!(fetcher.requests()[0].publisher, PublisherId::Frontiers);
    assert_eq!(fetcher.requests()[0].max_pages, 2);
}
