mod support;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use dailypaper_pdf::{
    FavoritePdfAutoOutcome, OpenAccessEndpoints, PdfErrorCategory, PdfService, PdfServiceError,
    safe_file_name,
};
use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus, Storage,
};
use serde_json::json;
use support::{MockResponse, MockServer};
use tempfile::tempdir;

const PDF_BODY: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

async fn setup() -> (tempfile::TempDir, Arc<Storage>, PathBuf) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Arc::new(Storage::open(&database).await.unwrap());
    let candidates = ["paper-1", "paper-2"]
        .into_iter()
        .map(|id| CollectionCandidate {
            id: id.to_owned(),
            title: format!("Paper {id}"),
            short_title: None,
            doi: format!("10.1000/{id}"),
            journal: "Nature".to_owned(),
            journal_group: "core".to_owned(),
            published: "2026-12-19".to_owned(),
            abstract_text: "Abstract".to_owned(),
            tags: Vec::new(),
            links: Vec::new(),
            source: "europepmc".to_owned(),
            source_id: format!("PPR-{id}"),
            source_url: format!("https://example.org/{id}"),
            authors: Vec::new(),
            issn: "0028-0836".to_owned(),
            extra: json!({}),
        })
        .collect::<Vec<_>>();
    storage
        .apply_collection_batch(&CollectionBatch {
            collected_date: "2026-12-20".to_owned(),
            window_start: "2026-12-13".to_owned(),
            window_end: "2026-12-20".to_owned(),
            raw_hits: 2,
            sources: vec![CollectionSourceStatus {
                source: "europepmc".to_owned(),
                raw_hits: 2,
                error: None,
            }],
            checked_journals: vec![CheckedJournalRecord {
                name: "Nature".to_owned(),
                group: "core".to_owned(),
                records: 2,
                new: 2,
            }],
            candidates,
            fetched_at: "2026-12-20T06:00:00Z".to_owned(),
        })
        .await
        .unwrap();
    let pdf_dir = temp.path().join("pdfs");
    (temp, storage, pdf_dir)
}

#[tokio::test]
async fn downloads_once_keeps_existing_files_on_failure_and_records_status() {
    let (_temp, storage, pdf_dir) = setup().await;
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    let url = format!("{}/paper.pdf", server.base_url);

    let first = service
        .ensure_download("paper-1", &url, false)
        .await
        .unwrap();
    assert!(first.ok);
    assert!(!first.cached);
    assert_eq!(first.local_pdf.status, "ready");
    assert_eq!(first.local_pdf.size_bytes, PDF_BODY.len() as i64);
    assert_eq!(first.local_pdf.source_url, url);
    assert_eq!(first.local_pdf.file_name, safe_file_name("paper-1"));
    let path = pdf_dir.join(safe_file_name("paper-1"));
    assert_eq!(std::fs::read(&path).unwrap(), PDF_BODY);
    let local = service.local_pdf_for("paper-1").await.unwrap().unwrap();
    assert_eq!(local.paper_id, "paper-1");
    let state = service.local_pdfs_state().await.unwrap();
    assert_eq!(state.len(), 1);
    assert!(state.contains_key("paper-1"));

    let second = service
        .ensure_download("paper-1", "https://example.org/other.pdf", false)
        .await
        .unwrap();
    assert!(second.cached);
    assert_eq!(second.local_pdf, local);

    let failing =
        MockServer::start(vec![MockResponse::text(500, "application/pdf", b"error")]).await;
    let failure = service
        .ensure_download("paper-1", &format!("{}/fail.pdf", failing.base_url), true)
        .await
        .unwrap_err();
    assert!(matches!(
        failure,
        PdfServiceError::Download(error) if error.category == PdfErrorCategory::Unknown
    ));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        PDF_BODY,
        "existing PDF is preserved"
    );
    let local = service.local_pdf_for("paper-1").await.unwrap().unwrap();
    assert_eq!(local.status, "ready");

    let failure = service
        .ensure_download("paper-2", &format!("{}/fail.pdf", failing.base_url), false)
        .await
        .unwrap_err();
    assert!(matches!(failure, PdfServiceError::Download(_)));
    assert!(service.local_pdf_for("paper-2").await.unwrap().is_none());
    let failed_record = storage.local_pdf_record("paper-2").await.unwrap().unwrap();
    assert_eq!(failed_record.status, "failed");
    assert_eq!(failed_record.size_bytes, 0);
    assert_eq!(failed_record.error.as_deref(), Some("下载失败，请稍后重试"));

    let good = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let retried = service
        .ensure_download("paper-2", &format!("{}/retry.pdf", good.base_url), false)
        .await
        .unwrap();
    assert!(!retried.cached);
    assert_eq!(retried.local_pdf.status, "ready");
    assert_eq!(retried.local_pdf.error, None);
    assert!(service.local_pdf_for("paper-2").await.unwrap().is_some());
}

#[tokio::test]
async fn enforces_url_policy_records_failures_and_rejects_unknown_papers() {
    let (_temp, storage, pdf_dir) = setup().await;
    let service = PdfService::new(storage.clone(), &pdf_dir);
    assert!(matches!(
        service.ensure_download("missing", "https://example.org/x.pdf", false).await,
        Err(PdfServiceError::NotFound(message)) if message == "论文不存在"
    ));
    let error = service
        .ensure_download("paper-1", "http://127.0.0.1/paper.pdf", false)
        .await
        .unwrap_err();
    assert!(matches!(
        &error,
        PdfServiceError::Download(pdf_error) if pdf_error.category == PdfErrorCategory::Url
    ));
    assert_eq!(error.to_string(), "仅支持 http/https 的开放获取链接");
    assert!(service.local_pdf_for("paper-1").await.unwrap().is_none());
    let failed = storage.local_pdf_record("paper-1").await.unwrap().unwrap();
    assert_eq!(failed.status, "failed");
    assert_eq!(
        failed.error.as_deref(),
        Some("仅支持 http/https 的开放获取链接")
    );
}

#[tokio::test]
async fn favorite_pdf_looks_up_caches_and_auto_downloads_once() {
    let (_temp, storage, pdf_dir) = setup().await;
    let pdf_server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let pdf_url = format!("{}/paper.pdf", pdf_server.base_url);
    let openalex = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "open_access": {"is_oa": true},
            "best_oa_location": {
                "pdf_url": pdf_url,
                "landing_page_url": "https://example.org/landing"
            }
        })
        .to_string(),
    )])
    .await;
    let unpaywall = MockServer::start(Vec::new()).await;
    let endpoints = OpenAccessEndpoints {
        openalex: format!("{}/works/https://doi.org/", openalex.base_url),
        unpaywall: format!("{}/v2/", unpaywall.base_url),
        mailto: "research@example.org".to_owned(),
    };
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);

    let first = service
        .favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(first.ok);
    assert!(first.found);
    assert!(!first.cached);
    assert_eq!(first.message, "已找到 PDF");
    assert_eq!(first.pdf_url.as_deref(), Some(pdf_url.as_str()));
    assert_eq!(first.oa_url.as_deref(), Some("https://example.org/landing"));
    assert_eq!(first.download_error, None);
    assert!(first.pdf_checked_at.is_some());
    let local = first.local_pdf.expect("auto download should store the PDF");
    assert_eq!(local.paper_id, "paper-1");
    assert_eq!(local.status, "ready");

    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(info.pdf_url.as_deref(), Some(pdf_url.as_str()));
    assert_eq!(info.oa_url.as_deref(), Some("https://example.org/landing"));
    assert!(info.pdf_checked_at.is_some());

    let second = service
        .favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(second.cached);
    assert!(second.found);
    assert_eq!(second.message, "已找到 PDF");
    assert_eq!(second.download_error, None);
    assert_eq!(second.local_pdf.unwrap().status, "ready");

    assert!(matches!(
        service.favorite_pdf_with_endpoints("missing", &endpoints).await,
        Err(PdfServiceError::Validation(message)) if message == "未知的论文 id：'missing'"
    ));
}

#[tokio::test]
async fn favorite_pdf_honors_auto_download_off_and_lookup_failures() {
    let (_temp, storage, pdf_dir) = setup().await;
    storage.set_pdf_auto_download(false).await.unwrap();
    let openalex = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": "https://example.org/not-downloaded.pdf"}
            })
            .to_string(),
        ),
        MockResponse::text(500, "text/plain", "error"),
    ])
    .await;
    let unpaywall = MockServer::start(vec![MockResponse::text(500, "text/plain", "error")]).await;
    let endpoints = OpenAccessEndpoints {
        openalex: format!("{}/works/https://doi.org/", openalex.base_url),
        unpaywall: format!("{}/v2/", unpaywall.base_url),
        mailto: "research@example.org".to_owned(),
    };
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);

    let result = service
        .favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(result.found);
    assert_eq!(result.message, "已找到 PDF");
    assert!(result.local_pdf.is_none());
    assert_eq!(result.download_error, None);

    let error = service
        .favorite_pdf_with_endpoints("paper-2", &endpoints)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        PdfServiceError::Unavailable(message) if message == "开放获取服务暂时不可用，请稍后重试"
    ));
    let info = storage.paper_pdf_info("paper-2").await.unwrap();
    assert!(info.pdf_checked_at.is_none());
}

#[tokio::test]
async fn download_paper_pdf_uses_stored_url_and_validates_inputs() {
    let (_temp, storage, pdf_dir) = setup().await;
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let url = format!("{}/paper.pdf", server.base_url);
    storage
        .set_paper_pdf_cache("paper-1", Some(&url), None)
        .await
        .unwrap();
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    let downloaded = service.download_paper_pdf("paper-1", None).await.unwrap();
    assert!(downloaded.ok);
    assert!(!downloaded.cached);
    assert_eq!(downloaded.paper_id, "paper-1");
    assert_eq!(downloaded.local_pdf.unwrap().status, "ready");
    let cached = service.download_paper_pdf("paper-1", None).await.unwrap();
    assert!(cached.cached);
    assert_eq!(cached.local_pdf.unwrap().source_url, url);

    assert!(matches!(
        service.download_paper_pdf("paper-2", None).await,
        Err(PdfServiceError::Validation(message)) if message == "尚未找到开放获取 PDF，请先在收藏夹查找"
    ));
    assert!(matches!(
        service.download_paper_pdf("paper-2", Some("file:///tmp/x.pdf")).await,
        Err(PdfServiceError::Validation(message)) if message == "仅支持 http/https 的开放获取链接"
    ));
    assert!(matches!(
        service.download_paper_pdf("missing", None).await,
        Err(PdfServiceError::NotFound(message)) if message == "论文不存在"
    ));
}

#[tokio::test]
async fn reads_only_valid_existing_local_pdf_bytes() {
    let (_temp, storage, pdf_dir) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    assert!(matches!(
        service.read_local_pdf("paper-1").await,
        Err(PdfServiceError::NotFound(message)) if message == "本地还没有这篇论文的 PDF"
    ));
    assert!(matches!(
        service.verified_local_pdf_path("missing").await,
        Err(PdfServiceError::NotFound(message)) if message == "本地还没有这篇论文的 PDF"
    ));
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    service
        .ensure_download("paper-1", &format!("{}/paper.pdf", server.base_url), false)
        .await
        .unwrap();
    let path = service.verified_local_pdf_path("paper-1").await.unwrap();
    assert_eq!(path, pdf_dir.join(safe_file_name("paper-1")));
    assert_eq!(service.read_local_pdf("paper-1").await.unwrap(), PDF_BODY);

    std::fs::write(&path, b"not a pdf").unwrap();
    assert!(matches!(
        service.read_local_pdf("paper-1").await,
        Err(PdfServiceError::Validation(message)) if message == "本地文件不是有效 PDF"
    ));
    std::fs::write(&path, b"").unwrap();
    assert!(matches!(
        service.read_local_pdf("paper-1").await,
        Err(PdfServiceError::NotFound(message)) if message == "本地还没有这篇论文的 PDF"
    ));
}

#[tokio::test]
async fn ready_local_pdf_state_persists_in_database_across_reopen() {
    let (temp, storage, pdf_dir) = setup().await;
    let server = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let url = format!("{}/paper.pdf", server.base_url);
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    service
        .ensure_download("paper-1", &url, false)
        .await
        .unwrap();
    drop(service);
    drop(storage);

    let reopened = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let service = PdfService::new_with_policy(reopened.clone(), &pdf_dir, false);
    let state = service.local_pdfs_state().await.unwrap();
    let ready = state
        .get("paper-1")
        .expect("ready PDF should survive reopen");
    assert_eq!(ready.status, "ready");
    assert_eq!(ready.file_name, safe_file_name("paper-1"));
    assert_eq!(ready.size_bytes, PDF_BODY.len() as i64);
    assert_eq!(
        reopened
            .local_pdf_record("paper-1")
            .await
            .unwrap()
            .unwrap()
            .status,
        "ready"
    );

    std::fs::remove_file(pdf_dir.join(safe_file_name("paper-1"))).unwrap();
    assert!(
        service.local_pdfs_state().await.unwrap().is_empty(),
        "missing PDF files must not be exposed as downloadable local PDFs"
    );
}

#[tokio::test]
async fn auto_fetch_retries_three_times_then_manual_retry_recovers() {
    let (_temp, storage, pdf_dir) = setup().await;
    storage.set_favorite("paper-1", true).await.unwrap();
    let failing_pdf = MockServer::start(vec![
        MockResponse::text(500, "text/plain", "error"),
        MockResponse::text(500, "text/plain", "error"),
        MockResponse::text(500, "text/plain", "error"),
    ])
    .await;
    let good_pdf = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let failing_url = format!("{}/paper.pdf", failing_pdf.base_url);
    let good_url = format!("{}/paper.pdf", good_pdf.base_url);
    let openalex = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": failing_url}
            })
            .to_string(),
        ),
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": failing_url}
            })
            .to_string(),
        ),
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": failing_url}
            })
            .to_string(),
        ),
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": good_url}
            })
            .to_string(),
        ),
    ])
    .await;
    let unpaywall = MockServer::start(Vec::new()).await;
    let endpoints = OpenAccessEndpoints {
        openalex: format!("{}/works/https://doi.org/", openalex.base_url),
        unpaywall: format!("{}/v2/", unpaywall.base_url),
        mailto: "research@example.org".to_owned(),
    };
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    let phases = Arc::new(Mutex::new(Vec::<String>::new()));
    let recorded = Arc::clone(&phases);
    let outcome = service
        .auto_fetch_favorite_pdf_with_endpoints(
            "paper-1",
            &endpoints,
            Duration::ZERO,
            || false,
            move |progress| {
                recorded
                    .lock()
                    .unwrap()
                    .push(format!("{}:{}", progress.phase, progress.attempt));
            },
        )
        .await
        .unwrap();
    let FavoritePdfAutoOutcome::Exhausted(response) = outcome else {
        panic!("expected exhausted outcome");
    };
    assert!(response.download_error.is_some());
    assert_eq!(response.attempts, 3);
    assert_eq!(response.max_attempts, 3);
    assert!(response.auto_exhausted);
    assert_eq!(response.local_pdf, None);
    let state = storage.favorite_pdf_attempt_state("paper-1").await.unwrap();
    assert_eq!(state.attempts, 3);
    assert!(state.auto_exhausted);
    assert!(state.last_error.is_some());
    let progress = phases.lock().unwrap().clone();
    assert!(progress.contains(&"started:0".to_owned()));
    assert!(progress.contains(&"attempting:1".to_owned()));
    assert!(progress.contains(&"retrying:1".to_owned()));
    assert!(progress.contains(&"attempting:2".to_owned()));
    assert!(progress.contains(&"retrying:2".to_owned()));
    assert!(progress.contains(&"attempting:3".to_owned()));
    assert!(progress.contains(&"failed:3".to_owned()));

    let retried = service
        .retry_favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(retried.local_pdf.is_some());
    assert_eq!(retried.local_pdf.unwrap().status, "ready");
    assert_eq!(retried.pdf_url.as_deref(), Some(good_url.as_str()));
    assert_eq!(retried.attempts, 0);
    assert!(!retried.auto_exhausted);
    assert_eq!(retried.last_error, None);
    let state = storage.favorite_pdf_attempt_state("paper-1").await.unwrap();
    assert_eq!(state.attempts, 0);
    assert!(!state.auto_exhausted);
    assert!(service.local_pdf_for("paper-1").await.unwrap().is_some());
}

#[tokio::test]
async fn retry_refreshes_stale_cache_and_manual_failures_stay_retryable() {
    let (_temp, storage, pdf_dir) = setup().await;
    storage
        .set_paper_pdf_cache("paper-1", None, None)
        .await
        .unwrap();
    let good_pdf = MockServer::start(vec![MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let good_url = format!("{}/paper.pdf", good_pdf.base_url);
    let openalex = MockServer::start(vec![
        MockResponse::text(500, "text/plain", "down"),
        MockResponse::json(
            200,
            json!({
                "open_access": {"is_oa": true},
                "best_oa_location": {"pdf_url": good_url}
            })
            .to_string(),
        ),
    ])
    .await;
    let unpaywall = MockServer::start(vec![MockResponse::text(500, "text/plain", "down")]).await;
    let endpoints = OpenAccessEndpoints {
        openalex: format!("{}/works/https://doi.org/", openalex.base_url),
        unpaywall: format!("{}/v2/", unpaywall.base_url),
        mailto: "research@example.org".to_owned(),
    };
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    let failed = service
        .retry_favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(failed.local_pdf.is_none());
    assert!(failed.download_error.is_some());
    assert_eq!(failed.attempts, 0);
    assert!(!failed.auto_exhausted);
    assert!(failed.last_error.is_some());

    let recovered = service
        .retry_favorite_pdf_with_endpoints("paper-1", &endpoints)
        .await
        .unwrap();
    assert!(recovered.local_pdf.is_some());
    assert_eq!(recovered.pdf_url.as_deref(), Some(good_url.as_str()));
    assert_eq!(recovered.last_error, None);
}

#[tokio::test]
async fn auto_fetch_respects_auto_download_setting_and_favorite_cancellation() {
    let (_temp, storage, pdf_dir) = setup().await;
    storage.set_pdf_auto_download(false).await.unwrap();
    storage.set_favorite("paper-1", true).await.unwrap();
    let endpoints = OpenAccessEndpoints {
        openalex: "http://127.0.0.1:1/works/".to_owned(),
        unpaywall: "http://127.0.0.1:1/v2/".to_owned(),
        mailto: "research@example.org".to_owned(),
    };
    let service = PdfService::new_with_policy(storage.clone(), &pdf_dir, false);
    let outcome = service
        .auto_fetch_favorite_pdf_with_endpoints(
            "paper-1",
            &endpoints,
            Duration::ZERO,
            || false,
            |_| panic!("disabled auto download should not emit progress"),
        )
        .await
        .unwrap();
    assert_eq!(outcome, FavoritePdfAutoOutcome::AutoDisabled);

    storage.set_pdf_auto_download(true).await.unwrap();
    storage.set_favorite("paper-1", false).await.unwrap();
    let outcome = service
        .auto_fetch_favorite_pdf_with_endpoints(
            "paper-1",
            &endpoints,
            Duration::ZERO,
            || false,
            |_| {},
        )
        .await
        .unwrap();
    assert_eq!(outcome, FavoritePdfAutoOutcome::Cancelled);
}
