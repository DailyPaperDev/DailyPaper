mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dailypaper_collector::{CollectorConfig, CollectorManager, CollectorStatus};
use dailypaper_storage::Storage;
use serde_json::json;
use support::{MockResponse, MockServer};
use tempfile::tempdir;

const NOON_SHANGHAI_2026_12_22: i64 = 1_797_912_000;
const ABSTRACT: &str = "A sufficiently long abstract describing genome sequencing methods and results for manager tests.";

fn epmc_config(base_url: &str, times: &[&str]) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "journals": {"core": ["Nature"], "extended": []},
            "journalIssns": {"Nature": ["0028-0836"]},
            "sources": {
                "europepmc": {"enabled": true, "baseUrl": format!("{base_url}/search")},
                "pubmed": {"enabled": false}
            },
            "schedule": {"enabled": true, "times": times}
        })
        .to_string(),
    )
    .unwrap()
}

fn epmc_response() -> MockResponse {
    MockResponse::json(
        200,
        json!({"resultList": {"result": [{
            "id": "PPR-MGR",
            "source": "PPR",
            "title": "Managed collection paper",
            "doi": "10.1000/manager",
            "journalTitle": "Nature",
            "firstPublicationDate": "2026-12-19",
            "abstractText": ABSTRACT
        }]}})
        .to_string(),
    )
}

fn arxiv_config(base_url: &str) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {
                "arxiv": {
                    "enabled": true,
                    "baseUrl": base_url,
                    "categories": ["q-bio.GN"]
                }
            },
            "schedule": {"enabled": true, "times": ["06:00"]}
        })
        .to_string(),
    )
    .unwrap()
}

fn arxiv_response() -> MockResponse {
    MockResponse::xml(
        200,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
  <opensearch:totalResults>1</opensearch:totalResults>
  <entry>
    <id>https://arxiv.org/abs/2412.54321v1</id>
    <published>2026-12-19T00:00:00Z</published>
    <title>Managed arXiv paper</title>
    <summary>{ABSTRACT}</summary>
    <arxiv:primary_category term="cs.LG"/>
    <category term="cs.LG"/>
  </entry>
</feed>"#
        ),
    )
}

fn biorxiv_config(base_url: &str) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {
                "biorxiv": {
                    "enabled": true,
                    "baseUrl": base_url,
                    "categories": ["Genomics"]
                }
            },
            "schedule": {"enabled": true, "times": ["06:00"]}
        })
        .to_string(),
    )
    .unwrap()
}

fn biorxiv_response() -> MockResponse {
    MockResponse::json(
        200,
        json!({
            "messages": [{"status": "ok", "total": "1", "cursor": 0, "count": 1}],
            "collection": [{
                "doi": "10.1101/2026.12.19.777777",
                "title": "Managed bioRxiv paper",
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
        .to_string(),
    )
}

async fn wait_until_idle(manager: &Arc<CollectorManager>) -> CollectorStatus {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let status = manager.status().await.unwrap();
        if !status.running {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "collection did not finish in time"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn manual_trigger_applies_collection_and_exposes_report_and_progress() {
    let server = MockServer::start(vec![epmc_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage.clone(),
        epmc_config(&server.base_url, &["06:00"]),
    ));

    let started = manager
        .trigger(
            true,
            Some("europepmc".to_owned()),
            Some(vec!["Nature".to_owned()]),
        )
        .await;
    assert!(started.ok);
    assert!(started.running);
    assert!(started.error.is_none());
    assert_eq!(started.message.as_deref(), Some("采集任务已启动"));

    let status = wait_until_idle(&manager).await;
    assert_eq!(status.paper_count, 1);
    assert!(status.has_papers);
    let report = status.last_report.expect("report should be recorded");
    assert_eq!(report["dryRun"], json!(false));
    assert_eq!(report["newCount"], json!(1));
    assert_eq!(report["applied"], json!(1));
    let progress = status.progress.expect("progress should be recorded");
    assert!(!progress.active);
    assert_eq!(progress.stage, "done");
    assert_eq!(progress.percent, 100);
    assert_eq!(progress.sources.len(), 1);
    assert_eq!(progress.sources[0].source, "europepmc");
    assert_eq!(progress.sources[0].status, "done");
    assert_eq!(progress.message, "采集完成：新增 1 篇候选，已入池");
    assert!(status.last_run_at.is_some());
    assert!(status.last_error.is_none());
    assert_eq!(storage.existing_paper_keys().await.unwrap().len(), 1);
}

#[tokio::test]
async fn manual_trigger_uses_saved_arxiv_categories() {
    let server = MockServer::start(vec![arxiv_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage,
        arxiv_config(&server.base_url),
    ));
    let saved = manager
        .save_arxiv_categories(&["cs.LG".to_owned(), "stat.ML".to_owned()])
        .await
        .unwrap();
    assert_eq!(saved.selected, vec!["cs.LG", "stat.ML"]);

    let started = manager.trigger(false, Some("arxiv".to_owned()), None).await;
    assert!(started.ok, "{:?}", started.error);
    let status = wait_until_idle(&manager).await;
    assert!(status.last_error.is_none());
    let report = status.last_report.expect("report should be recorded");
    assert_eq!(report["sources"][0]["source"], json!("arxiv"));
    assert_eq!(report["sources"][0]["newCandidates"], json!(1));

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].target.contains("cs.LG"));
    assert!(requests[0].target.contains("stat.ML"));
    assert!(!requests[0].target.contains("q-bio.GN"));
}

#[tokio::test]
async fn manual_trigger_uses_saved_biorxiv_categories() {
    let server = MockServer::start(vec![biorxiv_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage,
        biorxiv_config(&server.base_url),
    ));
    let saved = manager
        .save_biorxiv_categories(&["Cell Biology".to_owned()])
        .await
        .unwrap();
    assert_eq!(saved.selected, vec!["Cell Biology"]);

    let started = manager
        .trigger(false, Some("biorxiv".to_owned()), None)
        .await;
    assert!(started.ok, "{:?}", started.error);
    let status = wait_until_idle(&manager).await;
    assert!(status.last_error.is_none());
    let report = status.last_report.expect("report should be recorded");
    assert_eq!(report["sources"][0]["source"], json!("biorxiv"));
    assert_eq!(report["sources"][0]["newCandidates"], json!(1));

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].target.contains("category=cell_biology"));
    assert!(!requests[0].target.contains("category=genomics"));
}

#[tokio::test]
async fn scheduled_tick_triggers_once_per_slot_and_reports_errors() {
    let server = MockServer::start(vec![epmc_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage.clone(),
        epmc_config(&server.base_url, &["00:00"]),
    ));

    let tick = manager
        .tick(NOON_SHANGHAI_2026_12_22)
        .await
        .expect("scheduled slot should be due");
    assert!(tick.ok);
    let status = wait_until_idle(&manager).await;
    assert_eq!(
        status
            .last_report
            .as_ref()
            .and_then(|report| report["applied"].as_u64()),
        Some(1)
    );
    assert!(manager.tick(NOON_SHANGHAI_2026_12_22).await.is_none());

    let bad_server = MockServer::start(Vec::new()).await;
    let bad_temp = tempdir().unwrap();
    let bad_storage = Arc::new(
        Storage::open(bad_temp.path().join("radar.db"))
            .await
            .unwrap(),
    );
    let bad_manager = Arc::new(CollectorManager::new(
        bad_storage.clone(),
        epmc_config(&bad_server.base_url, &["06:00"]),
    ));
    let failed = bad_manager
        .trigger(false, Some("pubmed".to_owned()), None)
        .await;
    assert!(failed.ok);
    let status = wait_until_idle(&bad_manager).await;
    assert_eq!(
        status.last_error.as_deref(),
        Some("来源未在配置中启用：pubmed")
    );
    let progress = status.progress.expect("progress should record failure");
    assert!(!progress.active);
    assert_eq!(progress.stage, "failed");
    assert_eq!(progress.message, "来源未在配置中启用：pubmed");
    let saved = dailypaper_collector::load_state(&bad_storage).await;
    assert_eq!(
        saved.last_error.as_deref(),
        Some("来源未在配置中启用：pubmed")
    );
}

#[tokio::test]
async fn forwards_realtime_progress_to_registered_listener() {
    let server = MockServer::start(vec![epmc_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage,
        epmc_config(&server.base_url, &["06:00"]),
    ));
    let events = Arc::new(Mutex::new(Vec::new()));
    let weak = Arc::downgrade(&manager);
    let captured = Arc::clone(&events);
    manager.set_progress_listener(Arc::new(move |snapshot| {
        let running = weak.upgrade().map(|manager| manager.is_running());
        captured.lock().unwrap().push((snapshot, running));
    }));

    let started = manager
        .trigger(
            false,
            Some("europepmc".to_owned()),
            Some(vec!["Nature".to_owned()]),
        )
        .await;
    assert!(started.ok);
    let _status = wait_until_idle(&manager).await;

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let finished = {
            let recorded = events.lock().unwrap();
            recorded
                .iter()
                .any(|(snapshot, running)| !snapshot.active && *running == Some(false))
        };
        if finished {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "final inactive progress event was not delivered"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let recorded = events.lock().unwrap();
    assert!(
        recorded
            .iter()
            .any(|(snapshot, running)| snapshot.active && *running == Some(true))
    );
    assert!(recorded.iter().any(|(snapshot, _)| {
        snapshot
            .sources
            .first()
            .is_some_and(|source| source.message == "Europe PMC 第 1 页：命中 1 条，候选 1 篇")
    }));
    let (last_snapshot, last_running) = recorded.last().unwrap();
    assert!(!last_snapshot.active);
    assert_eq!(last_snapshot.stage, "done");
    assert_eq!(last_snapshot.percent, 100);
    assert_eq!(*last_running, Some(false));
}

#[tokio::test]
async fn manual_trigger_with_explicit_range_forwards_resolved_window() {
    use dailypaper_collector::CollectRange;
    use dailypaper_collector::time::{shanghai_today, shift_date};

    let server = MockServer::start(vec![epmc_response()]).await;
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let manager = Arc::new(CollectorManager::new(
        storage,
        epmc_config(&server.base_url, &["06:00"]),
    ));
    let today = shanghai_today();
    let expected_since = shift_date(&today, -29).unwrap();
    let started = manager
        .trigger_with_range(
            true,
            Some("europepmc".to_owned()),
            Some(vec!["Nature".to_owned()]),
            Some(CollectRange {
                days: Some(30),
                ..Default::default()
            }),
        )
        .await;
    assert!(started.ok, "{:?}", started.error);
    let status = wait_until_idle(&manager).await;
    let report = status.last_report.expect("report should be recorded");
    assert_eq!(report["since"], json!(expected_since));
    assert_eq!(report["until"], json!(today));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].target.contains(&expected_since));
    assert!(requests[0].target.contains(&today));

    let invalid = manager
        .trigger_with_range(
            true,
            Some("europepmc".to_owned()),
            None,
            Some(CollectRange {
                days: Some(0),
                ..Default::default()
            }),
        )
        .await;
    assert!(!invalid.ok);
    assert!(!invalid.running);
    assert!(
        invalid
            .error
            .as_deref()
            .is_some_and(|error| error.contains("采集天数"))
    );
}
