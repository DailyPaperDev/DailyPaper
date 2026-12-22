mod support;

use tempfile::tempdir;

use dailypaper_storage::{LocalPdfUpdate, Storage, StorageError};

async fn seeded_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         VALUES ('paper-1', '2026-12-20', 1, '2026-12-19', 'Nature', 'core', 'Paper title', '10.1000/paper', '', '', '', 'verified', '[]', '[]', 'English abstract', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    (temp, storage, pool)
}

fn ready_update() -> LocalPdfUpdate {
    LocalPdfUpdate {
        paper_id: "paper-1".to_owned(),
        file_name: "abcdef0123456789abcdef01.pdf".to_owned(),
        source_url: "https://example.org/paper.pdf".to_owned(),
        size_bytes: 128,
        status: "ready".to_owned(),
        error: None,
    }
}

#[tokio::test]
async fn toggles_auto_download_and_stores_local_pdf_records() {
    let (_temp, storage, pool) = seeded_storage().await;
    assert!(storage.pdf_auto_download_enabled().await.unwrap());
    assert!(!storage.set_pdf_auto_download(false).await.unwrap());
    assert!(!storage.pdf_auto_download_enabled().await.unwrap());
    assert!(storage.set_pdf_auto_download(true).await.unwrap());
    assert!(storage.pdf_auto_download_enabled().await.unwrap());
    let raw: String =
        sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'pdf_auto_download'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(raw, "true");

    assert_eq!(storage.local_pdf_record("paper-1").await.unwrap(), None);
    assert!(storage.local_pdf_records().await.unwrap().is_empty());

    let saved = storage.upsert_local_pdf(ready_update()).await.unwrap();
    assert_eq!(saved.paper_id, "paper-1");
    assert_eq!(saved.file_name, "abcdef0123456789abcdef01.pdf");
    assert_eq!(saved.source_url, "https://example.org/paper.pdf");
    assert_eq!(saved.size_bytes, 128);
    assert_eq!(saved.status, "ready");
    assert_eq!(saved.error, None);
    assert!(!saved.downloaded_at.is_empty());
    assert_eq!(
        storage.local_pdf_record("paper-1").await.unwrap(),
        Some(saved.clone())
    );
    assert_eq!(storage.local_pdf_records().await.unwrap(), vec![saved]);

    let failed = storage
        .upsert_local_pdf(LocalPdfUpdate {
            status: "failed".to_owned(),
            size_bytes: 0,
            error: Some("下载超时".to_owned()),
            ..ready_update()
        })
        .await
        .unwrap();
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.error.as_deref(), Some("下载超时"));
    let stored = storage.local_pdf_record("paper-1").await.unwrap().unwrap();
    assert_eq!(stored.status, "failed");
    assert_eq!(stored.error.as_deref(), Some("下载超时"));

    let restored = storage.upsert_local_pdf(ready_update()).await.unwrap();
    assert_eq!(restored.status, "ready");
    assert_eq!(restored.error, None);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM local_pdfs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);

    assert!(matches!(
        storage
            .upsert_local_pdf(LocalPdfUpdate {
                paper_id: "missing".to_owned(),
                ..ready_update()
            })
            .await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：'missing'"
    ));
    assert!(matches!(
        storage
            .upsert_local_pdf(LocalPdfUpdate {
                status: "unknown".to_owned(),
                ..ready_update()
            })
            .await,
        Err(StorageError::InvalidValue(message)) if message == "本地 PDF 状态无效"
    ));
    assert!(matches!(
        storage
            .upsert_local_pdf(LocalPdfUpdate {
                file_name: " ".to_owned(),
                ..ready_update()
            })
            .await,
        Err(StorageError::InvalidValue(message)) if message == "PDF 文件名不能为空"
    ));
    assert!(matches!(
        storage
            .upsert_local_pdf(LocalPdfUpdate {
                size_bytes: -1,
                ..ready_update()
            })
            .await,
        Err(StorageError::InvalidValue(message)) if message == "PDF 大小不能为负数"
    ));
}

#[tokio::test]
async fn reads_papers_and_caches_open_access_pdf_links() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(info.id, "paper-1");
    assert_eq!(info.title, "Paper title");
    assert_eq!(info.doi, "10.1000/paper");
    assert_eq!(info.pdf_url, None);
    assert_eq!(info.oa_url, None);
    assert_eq!(info.pdf_checked_at, None);
    assert!(matches!(
        storage.paper_pdf_info("missing").await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：'missing'"
    ));

    let cached = storage
        .set_paper_pdf_cache(
            "paper-1",
            Some("https://example.org/paper.pdf"),
            Some("https://example.org/landing"),
        )
        .await
        .unwrap();
    assert_eq!(cached.paper_id, "paper-1");
    assert_eq!(
        cached.pdf_url.as_deref(),
        Some("https://example.org/paper.pdf")
    );
    assert_eq!(
        cached.oa_url.as_deref(),
        Some("https://example.org/landing")
    );
    assert!(!cached.pdf_checked_at.is_empty());
    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(info.pdf_url, cached.pdf_url);
    assert_eq!(info.oa_url, cached.oa_url);
    assert_eq!(info.pdf_checked_at, Some(cached.pdf_checked_at.clone()));

    let cleared = storage
        .set_paper_pdf_cache("paper-1", None, None)
        .await
        .unwrap();
    assert_eq!(cleared.pdf_url, None);
    assert_eq!(cleared.oa_url, None);
    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(info.pdf_url, None);
    assert_eq!(info.oa_url, None);

    assert!(matches!(
        storage.set_paper_pdf_cache("missing", None, None).await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：'missing'"
    ));
}
