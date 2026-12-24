use std::sync::Arc;

use dailypaper_api::{
    LibraryPdfImportDecision, LibraryPdfImportResponse, import_library_pdf_with_service,
};
use dailypaper_pdf::PdfService;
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
