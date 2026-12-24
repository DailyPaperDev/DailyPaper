use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use dailypaper_api::{
    LibraryPdfImportDecision, LibraryPdfImportResponse, import_library_pdf_with_service,
    purge_library_paper_with_service, refresh_library_paper_metadata_with_lookup,
};
use dailypaper_pdf::{MetadataLookup, PdfService};
use dailypaper_storage::{
    LibraryAttachmentInput, LibraryPaperInput, LibraryPaperMetadata, Storage,
};
use tempfile::tempdir;
use tokio::fs;

const PDF_BODY: &[u8] = b"%PDF-1.4\nsynthetic library import fixture\n%%EOF\n";
const OLD_PDF_FILE: &str = "aaaaaaaaaaaaaaaaaaaaaaaa.pdf";

fn metadata(doi: &str, title: &str, journal: &str) -> LibraryPaperMetadata {
    LibraryPaperMetadata {
        doi: doi.to_owned(),
        title: title.to_owned(),
        authors: vec!["Ada Lovelace".to_owned()],
        journal: journal.to_owned(),
        published: "2026-09-09".to_owned(),
        abstract_text: Some("Updated abstract from PDF metadata.".to_owned()),
        url: Some("https://example.org/paper".to_owned()),
        keywords: vec!["genome".to_owned()],
        volume: "99".to_owned(),
        issue: "4".to_owned(),
        pages: "1-9".to_owned(),
    }
}

fn decision(
    action: &str,
    paper_id: Option<&str>,
    attachment_id: Option<&str>,
) -> LibraryPdfImportDecision {
    LibraryPdfImportDecision {
        action: action.to_owned(),
        paper_id: paper_id.map(ToOwned::to_owned),
        attachment_id: attachment_id.map(ToOwned::to_owned),
    }
}

async fn setup() -> (
    tempfile::TempDir,
    Arc<Storage>,
    PdfService,
    std::path::PathBuf,
) {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let pdf_dir = temp.path().join("pdfs");
    fs::create_dir_all(pdf_dir.join("library")).await.unwrap();
    let service = PdfService::new(storage.clone(), &pdf_dir);
    let source_pdf = temp.path().join("upload.pdf");
    fs::write(&source_pdf, PDF_BODY).await.unwrap();
    (temp, storage, service, source_pdf)
}

async fn create_preprint(
    storage: &Storage,
    attachment_id: Option<&str>,
    file_name: Option<&str>,
) -> String {
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata("10.1101/2026.01.01.123", "Duplicate test paper", "bioRxiv"),
            source: "biorxiv".to_owned(),
            source_id: "10.1101/2026.01.01.123".to_owned(),
            source_url: "https://www.biorxiv.org/content/10.1101/2026.01.01.123".to_owned(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    if let Some(attachment_id) = attachment_id {
        storage
            .add_library_attachment(&LibraryAttachmentInput {
                id: attachment_id.to_owned(),
                paper_id: paper_id.clone(),
                file_name: file_name.unwrap().to_owned(),
                display_name: "Old preprint.pdf".to_owned(),
                source_url: String::new(),
                kind: "uploaded".to_owned(),
                size_bytes: 1024,
                page_count: Some(10),
            })
            .await
            .unwrap();
    }
    paper_id
}

#[tokio::test]
async fn detects_library_duplicates_and_replaces_attachment_with_metadata_update() {
    let (temp, storage, service, source_pdf) = setup().await;
    let paper_id = create_preprint(&storage, Some("att-old"), Some(OLD_PDF_FILE)).await;
    fs::write(
        temp.path().join("pdfs/library").join(OLD_PDF_FILE),
        b"%PDF-1.4\nold attachment\n%%EOF\n",
    )
    .await
    .unwrap();
    let existing_collection = storage.create_library_collection("Existing").await.unwrap();
    storage
        .add_library_paper_to_collection(&paper_id, &existing_collection.id)
        .await
        .unwrap();
    let target_collection = storage.create_library_collection("New").await.unwrap();

    let incoming = metadata(
        "10.1038/s41586-026-0001-1",
        "Duplicate test paper.",
        "Nature",
    );
    let inspection = import_library_pdf_with_service(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        None,
        None,
        Some(incoming.clone()),
        Some(true),
    )
    .await
    .unwrap();
    assert!(inspection.needs_confirmation);
    assert!(inspection.attachment.is_none());
    assert_eq!(inspection.duplicate_candidates.len(), 1);
    let candidate = &inspection.duplicate_candidates[0];
    assert_eq!(candidate.paper.paper.id, paper_id);
    assert!(candidate.match_reasons.contains(&"title".to_owned()));
    assert_eq!(candidate.paper.attachments.len(), 1);
    assert_eq!(candidate.paper.attachments[0].id, "att-old");

    let replaced = import_library_pdf_with_service(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        Some(target_collection.id.clone()),
        Some(decision(
            "replaceAttachment",
            Some(&paper_id),
            Some("att-old"),
        )),
        Some(incoming),
        Some(true),
    )
    .await
    .unwrap();
    assert!(!replaced.needs_confirmation);
    assert_eq!(replaced.paper_id, paper_id);
    assert!(!replaced.created);
    assert!(replaced.metadata_matched);
    assert_eq!(replaced.replaced_attachment_id.as_deref(), Some("att-old"));
    let new_attachment = replaced.attachment.as_ref().unwrap();
    assert_ne!(new_attachment.id, "att-old");

    let attachments = storage
        .library_attachments_for_paper(&paper_id)
        .await
        .unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].id, new_attachment.id);
    assert!(!temp.path().join("pdfs/library").join(OLD_PDF_FILE).exists());

    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.all_count, 1);
    let item = &page.items[0];
    assert_eq!(item.paper.title, "Duplicate test paper.");
    assert_eq!(item.paper.journal, "Nature");
    assert_eq!(item.paper.doi, "10.1038/s41586-026-0001-1");
    assert_eq!(item.volume, "99");
    assert_eq!(item.issue, "4");
    assert_eq!(item.pages, "1-9");
    assert!(item.collection_ids.contains(&existing_collection.id));
    assert!(item.collection_ids.contains(&target_collection.id));

    // Old DOI remains an alias for later duplicate detection.
    let old_lookup = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            doi: "10.1101/2026.01.01.123".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(old_lookup.len(), 1);
    assert_eq!(old_lookup[0].paper.paper.id, paper_id);
}

#[tokio::test]
async fn adds_pdf_to_existing_paper_or_creates_new_paper_when_confirmed() {
    let (_temp, storage, service, source_pdf) = setup().await;
    let paper_id = create_preprint(&storage, None, None).await;

    let add_metadata = metadata("10.1000/ignored", "Should not overwrite", "Ignored Journal");
    let added = import_library_pdf_with_service(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        None,
        Some(decision("addToPaper", Some(&paper_id), None)),
        Some(add_metadata),
        Some(true),
    )
    .await
    .unwrap();
    assert!(!added.needs_confirmation);
    assert_eq!(added.paper_id, paper_id);
    assert!(added.attachment.is_some());
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].paper.title, "Duplicate test paper");
    assert_eq!(page.items[0].paper.journal, "bioRxiv");
    assert_eq!(page.items[0].attachments.len(), 1);

    let new_metadata = metadata(
        "10.1039/another-paper",
        "Duplicate test paper",
        "Chemical Science",
    );
    let created: LibraryPdfImportResponse = import_library_pdf_with_service(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        None,
        Some(decision("new", None, None)),
        Some(new_metadata),
        Some(true),
    )
    .await
    .unwrap();
    assert!(created.created);
    assert_ne!(created.paper_id, paper_id);
    assert!(created.attachment.is_some());
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.all_count, 2);

    // The same DOI cannot be force-created as a second paper.
    let duplicate_doi_metadata =
        metadata("10.1101/2026.01.01.123", "Duplicate DOI title", "Nature");
    let error = import_library_pdf_with_service(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        None,
        Some(decision("new", None, None)),
        Some(duplicate_doi_metadata),
        Some(true),
    )
    .await
    .unwrap_err();
    assert!(error.contains("DOI"));
    assert_eq!(
        storage
            .library_page("", None, None, "added", 1, 20)
            .await
            .unwrap()
            .all_count,
        2
    );
}

fn lookup_found(metadata: LibraryPaperMetadata) -> MetadataLookup {
    MetadataLookup {
        ok: true,
        found: true,
        metadata: Some(metadata),
        source: Some("Crossref".to_owned()),
        error: None,
    }
}

fn lookup_not_found() -> MetadataLookup {
    MetadataLookup {
        ok: true,
        found: false,
        metadata: None,
        source: Some("Crossref".to_owned()),
        error: None,
    }
}

fn lookup_failed(message: &str) -> MetadataLookup {
    MetadataLookup {
        ok: false,
        found: false,
        metadata: None,
        source: Some("Crossref".to_owned()),
        error: Some(message.to_owned()),
    }
}

async fn storage_with_biorxiv_paper(
    doi: &str,
    title: &str,
) -> (tempfile::TempDir, Arc<Storage>, String) {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: LibraryPaperMetadata {
                doi: doi.to_owned(),
                title: title.to_owned(),
                authors: vec!["Old Author".to_owned()],
                journal: "bioRxiv".to_owned(),
                published: "2026-01-01".to_owned(),
                abstract_text: Some("Old abstract.".to_owned()),
                url: None,
                keywords: vec!["old".to_owned()],
                volume: "1".to_owned(),
                issue: "1".to_owned(),
                pages: "1".to_owned(),
            },
            source: "biorxiv".to_owned(),
            source_id: if doi.is_empty() {
                "biorxiv".to_owned()
            } else {
                doi.to_owned()
            },
            source_url: "https://example.org/preprint".to_owned(),
        })
        .await
        .unwrap();
    (temp, storage, created.paper.id)
}

#[tokio::test]
async fn refresh_metadata_helper_looks_up_by_doi_and_updates_authors() {
    let (_temp, storage, paper_id) =
        storage_with_biorxiv_paper("https://doi.org/10.1101/2026.01.01.123", "Preprint title")
            .await;
    let doi_calls = Arc::new(AtomicUsize::new(0));
    let query_calls = Arc::new(AtomicUsize::new(0));
    let d = doi_calls.clone();
    let q = query_calls.clone();
    let response = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        move |doi| {
            let d = d.clone();
            async move {
                d.fetch_add(1, Ordering::SeqCst);
                assert_eq!(doi, "10.1101/2026.01.01.123");
                lookup_found(LibraryPaperMetadata {
                    doi: "10.1038/s41586-026-0001-1".to_owned(),
                    title: "Published title".to_owned(),
                    authors: vec!["Ada Lovelace".to_owned(), "Grace Hopper".to_owned()],
                    journal: "Nature".to_owned(),
                    published: "2026-06-01".to_owned(),
                    abstract_text: Some("Refreshed abstract.".to_owned()),
                    url: Some("https://example.org/published".to_owned()),
                    keywords: vec!["genome".to_owned()],
                    volume: "640".to_owned(),
                    issue: "2".to_owned(),
                    pages: "100-110".to_owned(),
                })
            }
        },
        move |_query| {
            let q = q.clone();
            async move {
                q.fetch_add(1, Ordering::SeqCst);
                lookup_not_found()
            }
        },
    )
    .await
    .unwrap();
    assert!(response.ok);
    assert_eq!(response.paper_id, paper_id);
    assert!(response.updated);
    assert_eq!(doi_calls.load(Ordering::SeqCst), 1);
    assert_eq!(query_calls.load(Ordering::SeqCst), 0);

    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    let item = &page.items[0];
    assert_eq!(item.paper.doi, "10.1038/s41586-026-0001-1");
    assert_eq!(item.paper.title, "Published title");
    assert_eq!(item.paper.journal, "Nature");
    assert_eq!(item.paper.published, "2026-06-01");
    assert_eq!(
        item.paper.abstract_text.as_deref(),
        Some("Refreshed abstract.")
    );
    assert_eq!(item.paper.tags, vec!["genome"]);
    assert_eq!(item.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(item.volume, "640");
    assert_eq!(item.issue, "2");
    assert_eq!(item.pages, "100-110");
}

#[tokio::test]
async fn refresh_metadata_helper_falls_back_to_title_query() {
    let (_temp, storage, paper_id) =
        storage_with_biorxiv_paper("10.1101/2026.02.02.456", "Fallback query title").await;
    let doi_calls = Arc::new(AtomicUsize::new(0));
    let query_calls = Arc::new(AtomicUsize::new(0));
    let d = doi_calls.clone();
    let q = query_calls.clone();
    let response = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        move |_doi| {
            let d = d.clone();
            async move {
                d.fetch_add(1, Ordering::SeqCst);
                lookup_not_found()
            }
        },
        move |query| {
            let q = q.clone();
            async move {
                q.fetch_add(1, Ordering::SeqCst);
                assert_eq!(query, "Fallback query title");
                lookup_found(LibraryPaperMetadata {
                    doi: "10.1000/fallback".to_owned(),
                    title: "Fallback query title".to_owned(),
                    authors: vec!["Query Author".to_owned()],
                    journal: "Journal of Fallbacks".to_owned(),
                    published: "2026-08-08".to_owned(),
                    volume: "7".to_owned(),
                    ..Default::default()
                })
            }
        },
    )
    .await
    .unwrap();
    assert!(response.updated);
    assert_eq!(doi_calls.load(Ordering::SeqCst), 1);
    assert_eq!(query_calls.load(Ordering::SeqCst), 1);
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].authors, vec!["Query Author"]);
    assert_eq!(page.items[0].paper.journal, "Journal of Fallbacks");
    assert_eq!(page.items[0].volume, "7");
}

#[tokio::test]
async fn refresh_metadata_helper_queries_title_when_paper_has_no_real_doi() {
    let (_temp, storage, paper_id) = storage_with_biorxiv_paper("", "PDF only refresh title").await;
    let doi_calls = Arc::new(AtomicUsize::new(0));
    let query_calls = Arc::new(AtomicUsize::new(0));
    let d = doi_calls.clone();
    let q = query_calls.clone();
    let response = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        move |_doi| {
            let d = d.clone();
            async move {
                d.fetch_add(1, Ordering::SeqCst);
                lookup_not_found()
            }
        },
        move |query| {
            let q = q.clone();
            async move {
                q.fetch_add(1, Ordering::SeqCst);
                assert_eq!(query, "PDF only refresh title");
                lookup_found(LibraryPaperMetadata {
                    doi: "10.1000/from-query".to_owned(),
                    title: "PDF only refresh title".to_owned(),
                    authors: vec!["Found Author".to_owned()],
                    journal: "Found Journal".to_owned(),
                    ..Default::default()
                })
            }
        },
    )
    .await
    .unwrap();
    assert!(response.updated);
    assert_eq!(doi_calls.load(Ordering::SeqCst), 0);
    assert_eq!(query_calls.load(Ordering::SeqCst), 1);
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].paper.doi, "10.1000/from-query");
    assert_eq!(page.items[0].authors, vec!["Found Author"]);
}

#[tokio::test]
async fn refresh_metadata_helper_rejects_inactive_or_missing_papers_and_reports_errors() {
    let (_temp, storage, paper_id) =
        storage_with_biorxiv_paper("10.1101/2026.03.03.789", "Trashed paper").await;
    storage.delete_library_paper(&paper_id).await.unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let error = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        move |_doi| {
            let c = c.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                lookup_not_found()
            }
        },
        |_query| async { lookup_not_found() },
    )
    .await
    .unwrap_err();
    assert!(error.contains("文献库"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let missing = refresh_library_paper_metadata_with_lookup(
        &storage,
        "missing-paper",
        |_doi| async { lookup_not_found() },
        |_query| async { lookup_not_found() },
    )
    .await
    .unwrap_err();
    assert!(missing.contains("文献库"));

    storage.restore_library_paper(&paper_id).await.unwrap();
    let failed = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        |_doi| async { lookup_failed("元信息查询超时或网络不可用") },
        |_query| async { lookup_not_found() },
    )
    .await
    .unwrap_err();
    assert_eq!(failed, "元信息查询超时或网络不可用");

    let not_found = refresh_library_paper_metadata_with_lookup(
        &storage,
        &paper_id,
        |_doi| async { lookup_not_found() },
        |_query| async { lookup_not_found() },
    )
    .await
    .unwrap_err();
    assert!(not_found.contains("未找到"));
}

#[tokio::test]
async fn purge_helper_removes_trashed_paper_records_and_pdf_file() {
    let (temp, storage, service, _source_pdf) = setup().await;
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata("10.1000/purge-helper", "Purge helper paper", "Nature"),
            source: "crossref".to_owned(),
            source_id: "10.1000/purge-helper".to_owned(),
            source_url: "https://example.org/purge".to_owned(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let file_name = OLD_PDF_FILE;
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-purge-helper".to_owned(),
            paper_id: paper_id.clone(),
            file_name: file_name.to_owned(),
            display_name: "Purge helper.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            page_count: Some(1),
        })
        .await
        .unwrap();
    let path = temp.path().join("pdfs/library").join(file_name);
    fs::write(&path, PDF_BODY).await.unwrap();
    storage.delete_library_paper(&paper_id).await.unwrap();

    let active_error = purge_library_paper_with_service(&service, "missing-paper")
        .await
        .unwrap_err();
    assert!(active_error.contains("回收站"));
    purge_library_paper_with_service(&service, &paper_id)
        .await
        .unwrap();
    assert!(!path.exists());
    assert!(storage.library_trash().await.unwrap().is_empty());
    assert!(
        storage
            .library_attachments_for_paper(&paper_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        purge_library_paper_with_service(&service, &paper_id)
            .await
            .is_err()
    );
}
