mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use dailypaper_api::{
    LibraryPdfImportDecision, LibraryPdfImportResponse, create_annotation_with_service,
    import_library_pdf_with_service, import_library_pdf_with_service_and_lookup,
    library_add_by_doi_with_service_and_lookup,
    library_download_pdf_source_with_service_and_lookup,
    library_download_pdf_with_service_and_lookup, library_pdf_sources_with_service_and_lookup,
    library_send_paper_with_service_and_lookup, list_annotations_with_service,
    purge_library_paper_with_service, refresh_library_paper_metadata_with_lookup,
    resolve_pdf_metadata_with_lookup,
};
use dailypaper_pdf::{
    MetadataLookup, OpenAccessLookup, PdfFileMetadata, PdfService, PdfSourceCandidate,
};
use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus,
    LibraryAttachmentInput, LibraryAuthorLink, LibraryPaperInput, LibraryPaperMetadata,
    LibraryReference, Storage,
};
use serde_json::json;
use tempfile::tempdir;
use tokio::fs;

const PDF_BODY: &[u8] = b"%PDF-1.4\nsynthetic library import fixture\n%%EOF\n";
const OLD_PDF_FILE: &str = "aaaaaaaaaaaaaaaaaaaaaaaa.pdf";
const ANNOTATION_PDF_FILE: &str = "bbbbbbbbbbbbbbbbbbbbbbbb.pdf";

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
        ..Default::default()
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

fn crossref_metadata(doi: &str, title: &str, journal: &str) -> LibraryPaperMetadata {
    LibraryPaperMetadata {
        doi: doi.to_owned(),
        title: title.to_owned(),
        authors: vec!["Jiakun Tian".to_owned(), "Jianting Guo".to_owned()],
        journal: journal.to_owned(),
        published: "2026-12-15".to_owned(),
        abstract_text: Some("Updated abstract from CrossRef.".to_owned()),
        url: Some(format!("https://doi.org/{doi}")),
        keywords: vec![
            "spatial transcriptome".to_owned(),
            "brain ageing".to_owned(),
        ],
        volume: "640".to_owned(),
        issue: "2".to_owned(),
        pages: "101-112".to_owned(),
        issn: "0028-0836, 1476-4687".to_owned(),
        publisher: "Springer Science and Business Media LLC".to_owned(),
        article_type: "journal-article".to_owned(),
        language: "en".to_owned(),
        published_online: "2026-12-16".to_owned(),
        published_print: String::new(),
        author_links: vec![LibraryAuthorLink {
            name: "Jiakun Tian".to_owned(),
            url: "https://orcid.org/0000-0002-1238-780X".to_owned(),
        }],
        references: vec![LibraryReference {
            key: "CR1".to_owned(),
            doi: "10.1126/science.aaf2403".to_owned(),
            title: "Visualization and analysis of gene expression in tissue sections by spatial transcriptomics".to_owned(),
            unstructured: "Ståhl et al. Science (2016)".to_owned(),
            year: "2016".to_owned(),
            url: "https://doi.org/10.1126/science.aaf2403".to_owned(),
            ..Default::default()
        }],
    }
}

async fn create_collected_paper(storage: &Storage, doi: &str, title: &str) -> String {
    let key: String = doi
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    let candidate = CollectionCandidate {
        id: format!("collected-{key}"),
        title: title.to_owned(),
        short_title: None,
        doi: doi.to_owned(),
        journal: "Preprint Journal".to_owned(),
        journal_group: "core".to_owned(),
        published: "2026-01-01".to_owned(),
        abstract_text: "Old collected abstract.".to_owned(),
        tags: vec!["old-tag".to_owned()],
        links: Vec::new(),
        source: "europepmc".to_owned(),
        source_id: format!("PPR-{key}"),
        source_url: "https://example.org/collected".to_owned(),
        authors: vec!["Old Collected Author".to_owned()],
        issn: "0028-0836".to_owned(),
        extra: json!({}),
    };
    storage
        .apply_collection_batch(&CollectionBatch {
            collected_date: "2026-01-02".to_owned(),
            window_start: "2025-12-26".to_owned(),
            window_end: "2026-01-02".to_owned(),
            raw_hits: 1,
            sources: vec![CollectionSourceStatus {
                source: "europepmc".to_owned(),
                raw_hits: 1,
                error: None,
            }],
            checked_journals: vec![CheckedJournalRecord {
                name: "Preprint Journal".to_owned(),
                group: "core".to_owned(),
                records: 1,
                new: 1,
            }],
            candidates: vec![candidate],
            fetched_at: "2026-01-02T06:00:00Z".to_owned(),
        })
        .await
        .unwrap();
    storage
        .list_papers()
        .await
        .unwrap()
        .into_iter()
        .find(|paper| paper.doi.eq_ignore_ascii_case(doi))
        .map(|paper| paper.id)
        .expect("collected paper")
}

async fn assert_refreshed_crossref_fields(storage: &Storage, paper_id: &str, doi: &str) {
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    let item = page
        .items
        .iter()
        .find(|item| item.paper.id == paper_id)
        .expect("paper in library");
    assert_eq!(item.paper.doi, doi);
    assert_eq!(
        item.paper.title,
        "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain"
    );
    assert_eq!(item.paper.journal, "Nature");
    assert_eq!(item.paper.published, "2026-12-15");
    assert_eq!(
        item.paper.abstract_text.as_deref(),
        Some("Updated abstract from CrossRef.")
    );
    assert_eq!(
        item.paper.tags,
        vec!["spatial transcriptome", "brain ageing"]
    );
    assert_eq!(item.authors, vec!["Jiakun Tian", "Jianting Guo"]);
    assert_eq!(item.volume, "640");
    assert_eq!(item.issue, "2");
    assert_eq!(item.pages, "101-112");
    assert_eq!(item.issn, "0028-0836, 1476-4687");
    assert_eq!(item.publisher, "Springer Science and Business Media LLC");
    assert_eq!(item.article_type, "journal-article");
    assert_eq!(item.language, "en");
    assert_eq!(item.published_online, "2026-12-16");
    assert_eq!(item.author_links.len(), 1);
    assert_eq!(
        item.author_links[0].url,
        "https://orcid.org/0000-0002-1238-780X"
    );
    assert_eq!(item.references.len(), 1);
    assert_eq!(item.references[0].doi, "10.1126/science.aaf2403");
    assert_eq!(
        item.references[0].title,
        "Visualization and analysis of gene expression in tissue sections by spatial transcriptomics"
    );
    assert!(
        item.paper
            .links
            .iter()
            .any(|link| link.url == format!("https://doi.org/{doi}"))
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

fn open_access_found(pdf_url: &str) -> OpenAccessLookup {
    OpenAccessLookup {
        ok: true,
        is_oa: true,
        pdf_url: Some(pdf_url.to_owned()),
        oa_url: Some(pdf_url.to_owned()),
        source: Some("OpenAlex".to_owned()),
        candidates: Vec::new(),
        error: None,
    }
}

fn open_access_not_found() -> OpenAccessLookup {
    OpenAccessLookup {
        ok: true,
        is_oa: false,
        pdf_url: None,
        oa_url: None,
        source: Some("OpenAlex".to_owned()),
        candidates: Vec::new(),
        error: None,
    }
}

fn pdf_candidate(
    url: &str,
    label: &str,
    kind: &str,
    is_preprint: bool,
    landing_page_url: Option<&str>,
    version: Option<&str>,
) -> PdfSourceCandidate {
    PdfSourceCandidate {
        url: url.to_owned(),
        label: label.to_owned(),
        kind: kind.to_owned(),
        is_preprint,
        landing_page_url: landing_page_url.map(ToOwned::to_owned),
        version: version.map(ToOwned::to_owned),
        host_type: None,
    }
}

fn open_access_with_candidates(
    pdf_url: Option<&str>,
    oa_url: Option<&str>,
    candidates: Vec<PdfSourceCandidate>,
) -> OpenAccessLookup {
    OpenAccessLookup {
        ok: true,
        is_oa: true,
        pdf_url: pdf_url.map(ToOwned::to_owned),
        oa_url: oa_url.map(ToOwned::to_owned),
        source: Some("OpenAlex".to_owned()),
        candidates,
        error: None,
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
                ..Default::default()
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
                    ..Default::default()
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

#[tokio::test]
async fn pdf_import_auto_refreshes_all_library_fields_from_crossref() {
    let (_temp, storage, service, source_pdf) = setup().await;
    let doi = "10.1038/s41586-026-11434-2";
    let raw_metadata = metadata(doi, "Raw PDF title", "Raw Journal");
    let resolved = crossref_metadata(
        doi,
        "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain",
        "Nature",
    );
    let response = import_library_pdf_with_service_and_lookup(
        &service,
        source_pdf.to_string_lossy().into_owned(),
        None,
        None,
        Some(decision("new", None, None)),
        Some(raw_metadata),
        Some(false),
        |requested| {
            assert_eq!(requested, doi);
            async move { lookup_found(resolved) }
        },
        |_query| async { lookup_not_found() },
    )
    .await
    .unwrap();
    assert!(response.created);
    assert_refreshed_crossref_fields(&storage, &response.paper_id, doi).await;
    assert_eq!(
        storage
            .library_attachments_for_paper(&response.paper_id)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn add_by_doi_auto_refreshes_existing_collected_paper_fields() {
    let (_temp, storage, _service, _source_pdf) = setup().await;
    let doi = "10.1038/s41586-026-11434-2";
    let paper_id = create_collected_paper(&storage, doi, "Old collected title").await;
    let pdf_dir = tempdir().unwrap();
    let service = PdfService::new_with_policy(storage.clone(), pdf_dir.path(), false);
    let resolved = crossref_metadata(
        doi,
        "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain",
        "Nature",
    );
    let response = library_add_by_doi_with_service_and_lookup(
        &service,
        doi.to_owned(),
        Some(false),
        |requested| {
            assert_eq!(requested, doi);
            async move { lookup_found(resolved) }
        },
        |_doi| async { open_access_not_found() },
    )
    .await
    .unwrap();
    assert_eq!(response.paper_id, paper_id);
    assert!(!response.created);
    assert!(response.attachment.is_none());
    assert_refreshed_crossref_fields(&storage, &paper_id, doi).await;
}

#[tokio::test]
async fn send_to_library_auto_refreshes_collected_paper_and_ignores_lookup_failure() {
    let (_temp, storage, service, _source_pdf) = setup().await;
    let doi = "10.1000/send-auto-refresh";
    let paper_id = create_collected_paper(&storage, doi, "Old tracked title").await;
    let resolved = crossref_metadata(
        doi,
        "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain",
        "Nature",
    );
    let sent = library_send_paper_with_service_and_lookup(
        &service,
        paper_id.clone(),
        None,
        |requested| {
            assert_eq!(requested, doi);
            async move { lookup_found(resolved) }
        },
        |_query| async { lookup_not_found() },
        |_doi| async { open_access_not_found() },
    )
    .await
    .unwrap();
    assert_eq!(sent.paper_id, paper_id);
    assert_refreshed_crossref_fields(&storage, &paper_id, doi).await;

    let failed_doi = "10.1000/send-lookup-failure";
    let failed_id = create_collected_paper(&storage, failed_doi, "Second tracked title").await;
    let sent_failure = library_send_paper_with_service_and_lookup(
        &service,
        failed_id.clone(),
        None,
        |_doi| async { lookup_failed("元信息查询超时或网络不可用") },
        |_query| async { lookup_not_found() },
        |_doi| async { open_access_not_found() },
    )
    .await
    .unwrap();
    assert_eq!(sent_failure.paper_id, failed_id);
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert!(page.items.iter().any(|item| item.paper.id == failed_id));
}

#[tokio::test]
async fn add_by_doi_retries_pdf_download_and_stores_attachment() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let server = support::MockServer::start(vec![
        support::MockResponse::text(500, "text/plain", b"first failure".to_vec()),
        support::MockResponse::text(500, "text/plain", b"second failure".to_vec()),
        support::MockResponse::pdf(200, PDF_BODY.to_vec()),
    ])
    .await;
    let doi = "10.1000/library-retry-success";
    let resolved = crossref_metadata(doi, "Retried PDF paper", "Nature");
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    let response = library_add_by_doi_with_service_and_lookup(
        &service,
        doi.to_owned(),
        Some(true),
        |_| async move { lookup_found(resolved) },
        move |_| {
            let url = pdf_url.clone();
            async move { open_access_found(&url) }
        },
    )
    .await
    .unwrap();
    let attachment = response.attachment.expect("downloaded library PDF");
    assert!(response.download_error.is_none());
    assert_eq!(server.hits(), 3);
    assert_eq!(attachment.paper_id, response.paper_id);
    assert_eq!(
        storage
            .library_attachments_for_paper(&response.paper_id)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn library_pdf_auto_download_stops_after_three_failed_attempts() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let server = support::MockServer::start(vec![
        support::MockResponse::text(500, "text/plain", b"failure one".to_vec()),
        support::MockResponse::text(500, "text/plain", b"failure two".to_vec()),
        support::MockResponse::text(500, "text/plain", b"failure three".to_vec()),
        support::MockResponse::pdf(200, PDF_BODY.to_vec()),
    ])
    .await;
    let doi = "10.1000/library-retry-failure";
    let resolved = crossref_metadata(doi, "Exhausted PDF paper", "Nature");
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    let response = library_add_by_doi_with_service_and_lookup(
        &service,
        doi.to_owned(),
        Some(true),
        |_| async move { lookup_found(resolved) },
        move |_| {
            let url = pdf_url.clone();
            async move { open_access_found(&url) }
        },
    )
    .await
    .unwrap();
    assert!(response.attachment.is_none());
    assert!(
        response
            .download_error
            .as_deref()
            .is_some_and(|error| error.contains("下载失败"))
    );
    assert_eq!(server.hits(), 3);
    assert!(
        storage
            .library_attachments_for_paper(&response.paper_id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn send_to_library_downloads_pdf_when_no_local_pdf_exists() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let doi = "10.1000/library-send-download";
    let paper_id = create_collected_paper(&storage, doi, "Tracked paper without PDF").await;
    let server =
        support::MockServer::start(vec![support::MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let resolved = crossref_metadata(doi, "Tracked paper with downloaded PDF", "Nature");
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    let sent = library_send_paper_with_service_and_lookup(
        &service,
        paper_id.clone(),
        None,
        |_| async move { lookup_found(resolved) },
        |_| async { lookup_not_found() },
        move |_| {
            let url = pdf_url.clone();
            async move { open_access_found(&url) }
        },
    )
    .await
    .unwrap();
    assert_eq!(sent.paper_id, paper_id);
    assert!(sent.attachment_error.is_none());
    assert!(sent.attachment.is_some());
    assert_eq!(server.hits(), 1);
    assert_eq!(
        storage
            .library_attachments_for_paper(&sent.paper_id)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn manual_library_download_retries_and_rejects_existing_attachment() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let doi = "10.1000/library-manual-download";
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata(doi, "Manual PDF download", "Nature"),
            source: "pdf".to_owned(),
            source_id: doi.to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let server = support::MockServer::start(vec![
        support::MockResponse::text(500, "text/plain", b"first failure".to_vec()),
        support::MockResponse::text(500, "text/plain", b"second failure".to_vec()),
        support::MockResponse::pdf(200, PDF_BODY.to_vec()),
    ])
    .await;
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    let downloaded =
        library_download_pdf_with_service_and_lookup(&service, paper_id.clone(), move |_| {
            let url = pdf_url.clone();
            async move { open_access_found(&url) }
        })
        .await
        .unwrap();
    assert!(downloaded.ok);
    assert_eq!(downloaded.paper_id, paper_id);
    assert_eq!(downloaded.attachment.paper_id, paper_id);
    assert_eq!(server.hits(), 3);
    assert_eq!(
        storage
            .library_attachments_for_paper(&paper_id)
            .await
            .unwrap()
            .len(),
        1
    );

    let error =
        library_download_pdf_with_service_and_lookup(&service, paper_id.clone(), |_| async {
            open_access_not_found()
        })
        .await
        .unwrap_err();
    assert!(error.contains("已有 PDF"));
}

#[tokio::test]
async fn manual_library_download_skips_oa_lookup_for_local_doi_cached_pdf() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata("", "Local cached PDF paper", "Nature"),
            source: "pdf".to_owned(),
            source_id: "local-manual-download".to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let server =
        support::MockServer::start(vec![support::MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let pdf_url = format!("{}/paper.pdf", server.base_url);
    storage
        .set_paper_pdf_cache(&paper_id, Some(&pdf_url), None)
        .await
        .unwrap();

    let downloaded = library_download_pdf_with_service_and_lookup(
        &service,
        paper_id.clone(),
        |doi| async move { panic!("local DOI must not trigger OA lookup: {doi}") },
    )
    .await
    .unwrap();
    assert_eq!(downloaded.attachment.paper_id, paper_id);
    assert_eq!(server.hits(), 1);
}

#[tokio::test]
async fn library_pdf_sources_are_deduplicated_and_rank_journal_before_preprint() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let doi = "10.1000/library-source-list";
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata(doi, "Source list paper", "Nature"),
            source: "crossref".to_owned(),
            source_id: doi.to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let publisher_url = "https://www.nature.com/articles/s41586-026-0001-1.pdf";
    let preprint_url = "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf";
    let lookup = open_access_with_candidates(
        Some(preprint_url),
        Some("https://www.biorxiv.org/content/10.1101/2026.01.01.1"),
        vec![
            pdf_candidate(
                preprint_url,
                "bioRxiv",
                "preprint",
                true,
                Some("https://www.biorxiv.org/content/10.1101/2026.01.01.1"),
                Some("submittedVersion"),
            ),
            pdf_candidate(
                publisher_url,
                "Nature",
                "publisher",
                false,
                Some("https://www.nature.com/articles/s41586-026-0001-1"),
                Some("publishedVersion"),
            ),
            pdf_candidate(
                publisher_url,
                "Nature",
                "publisher",
                false,
                Some("https://www.nature.com/articles/s41586-026-0001-1"),
                Some("publishedVersion"),
            ),
            pdf_candidate(
                "http://biorxiv.org/content/10.1101/2026.01.01.1v2.full.pdf?download=true",
                "bioRxiv",
                "preprint",
                true,
                Some("https://www.biorxiv.org/content/10.1101/2026.01.01.1v2"),
                Some("submittedVersion"),
            ),
            pdf_candidate(
                "https://nature.com/articles/s41586-026-0001-1.pdf?utm_source=openalex",
                "Nature",
                "publisher",
                false,
                Some("https://nature.com/articles/s41586-026-0001-1"),
                Some("publishedVersion"),
            ),
        ],
    );

    let response =
        library_pdf_sources_with_service_and_lookup(&service, paper_id.clone(), |_| async {
            lookup.clone()
        })
        .await
        .unwrap();
    assert!(response.ok);
    assert_eq!(response.paper_id, paper_id);
    assert_eq!(response.error, None);
    assert_eq!(response.sources[0].url, publisher_url);
    assert_eq!(response.sources[0].kind, "publisher");
    assert!(!response.sources[0].is_preprint);
    let preprint_index = response
        .sources
        .iter()
        .position(|source| source.url == preprint_url)
        .expect("preprint source");
    assert!(preprint_index > 0);
    assert_eq!(
        response
            .sources
            .iter()
            .filter(|source| source.url == publisher_url)
            .count(),
        1
    );
    assert_eq!(
        response
            .sources
            .iter()
            .filter(|source| source.url == preprint_url)
            .count(),
        1
    );

    let missing = library_pdf_sources_with_service_and_lookup(
        &service,
        "missing-paper".to_owned(),
        |_| async { open_access_not_found() },
    )
    .await
    .unwrap_err();
    assert!(missing.contains("不在文献库"));
}

#[tokio::test]
async fn manual_library_download_uses_selected_source_and_appends_attachment() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let doi = "10.1000/library-selected-source";
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata(doi, "Selected PDF source paper", "Nature"),
            source: "crossref".to_owned(),
            source_id: doi.to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-existing".to_owned(),
            paper_id: paper_id.clone(),
            file_name: "existing.pdf".to_owned(),
            display_name: "Existing.pdf".to_owned(),
            source_url: "https://example.org/existing.pdf".to_owned(),
            kind: "uploaded".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            page_count: Some(1),
        })
        .await
        .unwrap();
    let journal_server =
        support::MockServer::start(vec![support::MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let preprint_server =
        support::MockServer::start(vec![support::MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let journal_url = format!("{}/journal.pdf", journal_server.base_url);
    let preprint_url = format!("{}/preprint.pdf", preprint_server.base_url);
    let lookup = open_access_with_candidates(
        Some(&journal_url),
        Some(&journal_url),
        vec![
            pdf_candidate(&preprint_url, "bioRxiv", "preprint", true, None, None),
            pdf_candidate(&journal_url, "Nature", "publisher", false, None, None),
        ],
    );

    let unknown = library_download_pdf_source_with_service_and_lookup(
        &service,
        paper_id.clone(),
        Some("https://unknown.example/paper.pdf".to_owned()),
        |_| async { lookup.clone() },
    )
    .await
    .unwrap_err();
    assert!(unknown.contains("未找到指定的 PDF 来源"));
    assert_eq!(journal_server.hits(), 0);
    assert_eq!(preprint_server.hits(), 0);

    let downloaded = library_download_pdf_source_with_service_and_lookup(
        &service,
        paper_id.clone(),
        Some(preprint_url.clone()),
        |_| async { lookup.clone() },
    )
    .await
    .unwrap();
    assert_eq!(downloaded.attachment.source_url, preprint_url);
    assert_eq!(journal_server.hits(), 0);
    assert_eq!(preprint_server.hits(), 1);
    let attachments = storage
        .library_attachments_for_paper(&paper_id)
        .await
        .unwrap();
    assert_eq!(attachments.len(), 2);
    assert!(attachments.iter().any(|item| item.id == "att-existing"));
    assert!(
        attachments
            .iter()
            .any(|item| item.source_url == preprint_url)
    );
}

#[tokio::test]
async fn auto_library_download_prefers_journal_candidate_over_preprint() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false);
    let doi = "10.1000/library-journal-priority";
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata(doi, "Journal priority paper", "Nature"),
            source: "crossref".to_owned(),
            source_id: doi.to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let journal_server =
        support::MockServer::start(vec![support::MockResponse::pdf(200, PDF_BODY.to_vec())]).await;
    let preprint_server = support::MockServer::start(Vec::new()).await;
    let journal_url = format!("{}/journal.pdf", journal_server.base_url);
    let preprint_url = format!("{}/preprint.pdf", preprint_server.base_url);
    let lookup = open_access_with_candidates(
        Some(&preprint_url),
        Some(&journal_url),
        vec![
            pdf_candidate(&preprint_url, "bioRxiv", "preprint", true, None, None),
            pdf_candidate(&journal_url, "Nature", "publisher", false, None, None),
        ],
    );

    let downloaded = library_download_pdf_with_service_and_lookup(&service, paper_id, |_| async {
        lookup.clone()
    })
    .await
    .unwrap();

    assert_eq!(downloaded.attachment.source_url, journal_url);
    assert_eq!(journal_server.hits(), 1);
    assert_eq!(preprint_server.hits(), 0);
}

#[tokio::test]
async fn auto_library_download_resolves_landing_page_with_referrer() {
    let (temp, storage, _default_service, _source_pdf) = setup().await;
    let service = PdfService::new_with_policy(storage.clone(), temp.path().join("pdfs"), false)
        .with_page_discovery(true);
    let doi = "10.1000/library-landing-resolver";
    let mut paper_metadata = metadata(doi, "Landing resolver paper", "Nature");
    paper_metadata.url = None;
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: paper_metadata,
            source: "crossref".to_owned(),
            source_id: doi.to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let server = support::MockServer::start(vec![
        support::MockResponse::html(
            200,
            "<html><head><meta name=\"citation_pdf_url\" content=\"/pdf/paper.pdf\"></head></html>",
        ),
        support::MockResponse::pdf(200, PDF_BODY.to_vec()),
    ])
    .await;
    let landing_url = format!("{}/landing", server.base_url);
    let pdf_url = format!("{}/pdf/paper.pdf", server.base_url);
    let lookup = open_access_with_candidates(
        None,
        Some(&landing_url),
        vec![pdf_candidate(
            &landing_url,
            "Nature",
            "landing",
            false,
            None,
            None,
        )],
    );

    let downloaded = library_download_pdf_with_service_and_lookup(&service, paper_id, |_| async {
        lookup.clone()
    })
    .await
    .unwrap();

    assert_eq!(downloaded.attachment.source_url, pdf_url);
    assert_eq!(server.hits(), 2);
    let requests = server.requests();
    assert_eq!(requests[0].path, "/landing");
    assert_eq!(requests[1].path, "/pdf/paper.pdf");
    assert_eq!(requests[1].header("referer"), Some(landing_url.as_str()));
}

#[tokio::test]
async fn create_annotation_accepts_library_attachment_pdf() {
    let (temp, storage, service, _source_pdf) = setup().await;
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata(
                "10.1000/annotated-library",
                "Annotated library paper",
                "Nature",
            ),
            source: "pdf".to_owned(),
            source_id: "10.1000/annotated-library".to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-annotation".to_owned(),
            paper_id: paper_id.clone(),
            file_name: ANNOTATION_PDF_FILE.to_owned(),
            display_name: "Annotated library paper.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            page_count: Some(1),
        })
        .await
        .unwrap();
    fs::write(
        temp.path().join("pdfs/library").join(ANNOTATION_PDF_FILE),
        PDF_BODY,
    )
    .await
    .unwrap();
    let payload = json!({
        "pages": [{
            "pageIndex": 0,
            "quads": [[0.1, 0.2, 0.4, 0.2, 0.4, 0.3, 0.1, 0.3]],
        }],
        "kind": "highlight",
        "color": "#ffd84d",
        "quote": "selected text",
        "note": "",
        "attachmentId": "att-annotation",
    });
    let response = create_annotation_with_service(&service, paper_id.clone(), payload.clone())
        .await
        .unwrap();
    assert_eq!(response.annotation.paper_id, paper_id);
    assert_eq!(response.annotation.kind, "highlight");
    assert_eq!(
        response.annotation.attachment_id.as_deref(),
        Some("att-annotation")
    );
    assert_eq!(response.annotation.source, "user");
    assert_eq!(response.annotation.status, "confirmed");
    let mut legacy_payload = payload.clone();
    legacy_payload
        .as_object_mut()
        .unwrap()
        .remove("attachmentId");
    let legacy = create_annotation_with_service(&service, paper_id.clone(), legacy_payload)
        .await
        .unwrap();
    assert_eq!(legacy.annotation.attachment_id, None);
    assert_eq!(storage.list_annotations(&paper_id).await.unwrap().len(), 2);
    let filtered = list_annotations_with_service(
        &service,
        paper_id.clone(),
        Some("att-annotation".to_owned()),
    )
    .await
    .unwrap();
    assert_eq!(filtered.annotations.len(), 2);
    assert!(
        filtered
            .annotations
            .iter()
            .any(|item| item.id == response.annotation.id)
    );
    assert!(
        filtered
            .annotations
            .iter()
            .any(|item| item.id == legacy.annotation.id)
    );
    let other_attachment =
        list_annotations_with_service(&service, paper_id.clone(), Some("att-other".to_owned()))
            .await
            .unwrap();
    assert_eq!(other_attachment.annotations.len(), 1);
    assert_eq!(other_attachment.annotations[0].id, legacy.annotation.id);
    let all_annotations = list_annotations_with_service(&service, paper_id.clone(), None)
        .await
        .unwrap();
    assert_eq!(all_annotations.annotations.len(), 2);

    let missing = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: metadata("10.1000/no-pdf", "No PDF paper", "Nature"),
            source: "crossref".to_owned(),
            source_id: "10.1000/no-pdf".to_owned(),
            source_url: "https://example.org/no-pdf".to_owned(),
        })
        .await
        .unwrap();
    let error = create_annotation_with_service(&service, missing.paper.id, payload)
        .await
        .unwrap_err();
    assert!(error.contains("本地还没有这篇论文的 PDF"));
}

#[tokio::test]
async fn pdf_metadata_prefers_extracted_doi_and_resolves_crossref_metadata() {
    let pdf_meta = PdfFileMetadata {
        page_count: 43,
        file_size: 33_766_146,
        title: Some(
            "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain"
                .to_owned(),
        ),
        author: Some("Jiakun Tian; Jianting Guo".to_owned()),
        subject: Some("Nature, doi:10.1038/s41586-026-11434-2".to_owned()),
        keywords: None,
        creator: Some("Springer".to_owned()),
        producer: None,
        creation_date: Some("D:20261215161017+05'30'".to_owned()),
        modification_date: None,
        doi: Some("10.1038/s41586-026-11434-2".to_owned()),
    };
    let doi = "10.1038/s41586-026-11434-2";
    let resolved = crossref_metadata(
        doi,
        "Spatial single-cell transcriptome–translatome co-profiling in the ageing brain",
        "Nature",
    );
    let (metadata, matched) = resolve_pdf_metadata_with_lookup(
        "s41586-026-11434-2.pdf",
        Some(&pdf_meta),
        |requested| {
            assert_eq!(requested, doi);
            async move { lookup_found(resolved) }
        },
        |_query| async { panic!("title query should not be used when extracted DOI exists") },
    )
    .await;
    assert!(matched);
    assert_eq!(metadata.doi, doi);
    assert_eq!(metadata.journal, "Nature");
    assert_eq!(metadata.authors, vec!["Jiakun Tian", "Jianting Guo"]);
    assert_eq!(metadata.volume, "640");
}
