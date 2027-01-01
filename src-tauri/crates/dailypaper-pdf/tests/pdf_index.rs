use std::{fs, path::PathBuf, sync::Arc};

use dailypaper_pdf::{
    PDF_INDEX_DIRNAME, PdfErrorCategory, PdfIndexStore, PdfService, PdfServiceError, page_v1_quad,
    pdf_rect_to_page_v1, safe_file_name,
};
use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus,
    LibraryAttachmentInput, LocalPdfUpdate, Storage,
};
use serde_json::{Value, json};
use tempfile::tempdir;

fn build_pdf(objects: Vec<Vec<u8>>) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_offset = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

fn stream_object(content: &[u8]) -> Vec<u8> {
    let mut object = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    object.extend_from_slice(content);
    object.extend_from_slice(b"endstream");
    object
}

fn image_object(pixels: &[u8]) -> Vec<u8> {
    let mut object = format!(
        "<< /Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\nstream\n",
        pixels.len()
    )
    .into_bytes();
    object.extend_from_slice(pixels);
    object.extend_from_slice(b"endstream");
    object
}

fn text_stream(text: &str, x: f64, y: f64) -> Vec<u8> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.len() + word.len() + 1 > 60 && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    let mut content = format!("BT /F1 12 Tf {x} {y} Td\n");
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            content.push_str("0 -18 Td\n");
        }
        content.push_str(&format!("({line}) Tj\n"));
    }
    content.push_str("ET\n");
    content.into_bytes()
}

fn minimal_text_pdf(text: &str) -> Vec<u8> {
    build_pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream_object(&text_stream(text, 72.0, 720.0)),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ])
}

fn multiline_text_pdf() -> Vec<u8> {
    let content =
        b"BT /F1 12 Tf 72 720 Td (First line stays on top.) Tj 0 -40 Td (Second line continues below.) Tj ET\n";
    build_pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream_object(content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ])
}

fn cropped_text_pdf(text: &str) -> Vec<u8> {
    build_pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [50 60 550 700] /CropBox [60 80 520 660] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream_object(&text_stream(text, 72.0, 600.0)),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ])
}

fn image_pdf() -> Vec<u8> {
    let pixels = (0..64)
        .map(|value| (value * 3 + 17) as u8)
        .collect::<Vec<_>>();
    let content = b"BT /F1 12 Tf 72 700 Td (Opening paragraph) Tj ET\nBT /F1 12 Tf 72 300 Td (Figure 1. Synthetic chart) Tj ET\nBT /F1 12 Tf 72 150 Td (Closing paragraph) Tj ET\nq 100 0 0 100 72 500 cm /Im1 Do Q\nq 100 0 0 100 72 360 cm /Im2 Do Q\n";
    build_pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im1 6 0 R /Im2 7 0 R >> >> >>".to_vec(),
        stream_object(content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        image_object(&pixels),
        image_object(&pixels),
    ])
}

#[test]
fn builds_cache_with_page_v1_layout_and_reuses_manifest() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("paper.pdf");
    fs::write(&pdf_path, minimal_text_pdf("Hello DailyPaper PDF Index")).unwrap();
    let index_dir = temp.path().join(PDF_INDEX_DIRNAME);
    let store = PdfIndexStore::new(index_dir.clone());

    let manifest = store.ensure_index("paper-1", &pdf_path).unwrap();
    assert_eq!(manifest.schema_version, 1);
    assert_eq!(manifest.parser, "pdf_oxide");
    assert_eq!(manifest.parser_version, "0.3.82");
    assert_eq!(manifest.config_hash.len(), 40);
    assert_eq!(manifest.source_id, "paper-1");
    assert_eq!(manifest.pdf_sha1.len(), 40);
    assert_eq!(manifest.page_count, 1);
    assert_eq!(manifest.width, 612.0);
    assert_eq!(manifest.height, 792.0);
    assert!(manifest.created_at.ends_with('Z'));

    let cache_dir = index_dir.join("paper-1").join(&manifest.pdf_sha1);
    assert!(cache_dir.join("manifest.json").is_file());
    assert!(cache_dir.join("pages/page-0001.json").is_file());
    assert!(cache_dir.join("markdown/page-0001.md").is_file());
    assert!(cache_dir.join("images").is_dir());

    let document = store.load_page("paper-1", &manifest.pdf_sha1, 0).unwrap();
    assert_eq!(document.page.page_index, 0);
    assert_eq!(document.page.width, 612.0);
    assert_eq!(document.page.height, 792.0);
    assert_eq!(document.page.rotation, 0);
    assert_eq!(document.page.visible_box, [0.0, 0.0, 612.0, 792.0]);
    assert_eq!(document.page.media_box, [0.0, 0.0, 612.0, 792.0]);
    assert!(document.markdown.contains("Hello"));
    assert!(document.markdown.contains("DailyPaper"));
    let span = document
        .page
        .spans
        .iter()
        .find(|span| span.text.contains("DailyPaper"))
        .expect("text span should be indexed");
    assert_eq!(span.id, "p0-t0");
    assert_eq!(span.reading_order, 0);
    assert!(span.bbox[0] >= 70.0 && span.bbox[0] <= 74.0);
    assert!(span.bbox[1] >= 50.0 && span.bbox[1] <= 100.0);
    assert!(span.bbox[2] > span.bbox[0]);
    assert!(span.bbox[3] > span.bbox[1]);
    assert_eq!(document.page.reading_order.first(), Some(&span.id));

    let second = store.ensure_index("paper-1", &pdf_path).unwrap();
    assert_eq!(second, manifest);

    let hits = store
        .search_pages("paper-1", &manifest.pdf_sha1, "dailypaper", 10)
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].page_index, 0);
    assert_eq!(hits[0].element_id, span.id);
    assert!(hits[0].quote.to_lowercase().contains("dailypaper"));
    assert_eq!(hits[0].bbox, span.bbox);

    let by_id = store
        .find_passage(
            "paper-1",
            &manifest.pdf_sha1,
            Some(0),
            "ignored",
            Some(&span.id),
        )
        .unwrap()
        .expect("element id should resolve");
    assert_eq!(by_id.bbox, span.bbox);
    assert_eq!(by_id.quads, vec![page_v1_quad(span.bbox)]);
    let by_quote = store
        .find_passage(
            "paper-1",
            &manifest.pdf_sha1,
            Some(0),
            "  HELLO   dailypaper?! ",
            None,
        )
        .unwrap()
        .expect("normalized quote should resolve");
    assert_eq!(by_quote.page_index, 0);
    assert_eq!(by_quote.quads.len(), 1);
    assert_eq!(by_quote.quads[0].len(), 8);
    assert_eq!(by_quote.bbox, span.bbox);

    let region = store
        .locate_region(
            "paper-1",
            &manifest.pdf_sha1,
            0,
            [60.0, 40.0, 400.0, 120.0],
            10,
        )
        .unwrap();
    assert_eq!(region.page_index, 0);
    assert!(region.spans.iter().any(|item| item.id == span.id));
}

#[test]
fn matches_multiline_quotes_across_spans_before_using_element_id() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("multiline.pdf");
    fs::write(&pdf_path, multiline_text_pdf()).unwrap();
    let store = PdfIndexStore::new(temp.path().join(PDF_INDEX_DIRNAME));
    let manifest = store.ensure_index("paper-multiline", &pdf_path).unwrap();
    let document = store
        .load_page("paper-multiline", &manifest.pdf_sha1, 0)
        .unwrap();
    assert!(
        document.page.spans.len() >= 2,
        "multiline PDF should produce separate spans"
    );
    let first_span = document.page.spans.first().unwrap();
    let quote = "First line stays on top.\nSecond line continues below.";

    let by_quote = store
        .find_passage("paper-multiline", &manifest.pdf_sha1, Some(0), quote, None)
        .unwrap()
        .expect("multiline quote should match");
    assert_eq!(by_quote.quote, quote);
    assert!(by_quote.quads.len() >= 2);
    assert!(by_quote.bbox[3] - by_quote.bbox[1] > 20.0);

    let with_element_id = store
        .find_passage(
            "paper-multiline",
            &manifest.pdf_sha1,
            Some(0),
            quote,
            Some(&first_span.id),
        )
        .unwrap()
        .expect("complete quote should take priority over elementId");
    assert_eq!(with_element_id.quads.len(), by_quote.quads.len());
    assert!(with_element_id.quads.len() >= 2);
}

#[test]
fn converts_visible_box_coordinates_to_page_v1() {
    assert_eq!(
        pdf_rect_to_page_v1([60.0, 600.0, 160.0, 620.0], [50.0, 60.0, 550.0, 700.0]),
        [10.0, 80.0, 110.0, 100.0]
    );
    assert_eq!(
        pdf_rect_to_page_v1([600.0, 800.0, 700.0, 900.0], [50.0, 60.0, 550.0, 700.0]),
        [500.0, 0.0, 500.0, 0.0]
    );
    assert_eq!(
        page_v1_quad([10.0, 20.0, 30.0, 40.0]),
        vec![10.0, 20.0, 30.0, 20.0, 30.0, 40.0, 10.0, 40.0]
    );

    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("cropped.pdf");
    fs::write(&pdf_path, cropped_text_pdf("Cropped page text")).unwrap();
    let store = PdfIndexStore::new(temp.path().join("index"));
    let manifest = store.ensure_index("cropped", &pdf_path).unwrap();
    assert_eq!(manifest.width, 460.0);
    assert_eq!(manifest.height, 580.0);
    let document = store.load_page("cropped", &manifest.pdf_sha1, 0).unwrap();
    assert_eq!(document.page.visible_box, [60.0, 80.0, 520.0, 660.0]);
    assert_eq!(document.page.media_box, [50.0, 60.0, 550.0, 700.0]);
    let span = document
        .page
        .spans
        .iter()
        .find(|span| span.text.contains("Cropped"))
        .expect("cropped text span should exist");
    assert!(span.bbox[0] >= 10.0 && span.bbox[0] <= 14.0);
    assert!(span.bbox[1] >= 40.0 && span.bbox[1] <= 65.0);
    assert!(span.bbox[3] >= 50.0 && span.bbox[3] <= 75.0);
}

#[test]
fn deduplicates_images_and_locates_caption_context() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("figure.pdf");
    fs::write(&pdf_path, image_pdf()).unwrap();
    let index_dir = temp.path().join("index");
    let store = PdfIndexStore::new(index_dir.clone());
    let manifest = store.ensure_index("figure-paper", &pdf_path).unwrap();
    let document = store
        .load_page("figure-paper", &manifest.pdf_sha1, 0)
        .unwrap();
    assert_eq!(document.page.images.len(), 2);
    assert_eq!(
        document.page.images[0].image_id,
        document.page.images[1].image_id
    );
    assert_eq!(document.page.images[0].path, document.page.images[1].path);
    assert!(document.page.images[0].bbox.is_some());
    assert!(document.page.images[1].bbox.is_some());
    assert!(document.page.images[0].bbox.unwrap()[1] < document.page.images[1].bbox.unwrap()[1]);
    let image_dir = index_dir
        .join("figure-paper")
        .join(&manifest.pdf_sha1)
        .join("images");
    assert_eq!(fs::read_dir(image_dir).unwrap().count(), 1);
    let ordered_ids = document
        .page
        .reading_order
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let opening = document
        .page
        .spans
        .iter()
        .find(|span| span.text.contains("Opening"))
        .expect("opening span");
    let caption = document
        .page
        .spans
        .iter()
        .find(|span| span.text.contains("Figure 1"))
        .expect("caption span");
    let closing = document
        .page
        .spans
        .iter()
        .find(|span| span.text.contains("Closing"))
        .expect("closing span");
    assert_eq!(
        ordered_ids,
        vec![
            opening.id.as_str(),
            document.page.images[0].id.as_str(),
            document.page.images[1].id.as_str(),
            caption.id.as_str(),
            closing.id.as_str(),
        ]
    );
    assert_eq!(document.page.images[0].reading_order, 1);
    assert_eq!(document.page.images[1].reading_order, 2);
    assert_eq!(caption.reading_order, 3);
    assert!(
        document
            .page
            .reading_order
            .contains(&document.page.images[0].id)
    );
    assert!(
        document
            .page
            .reading_order
            .contains(&document.page.images[1].id)
    );

    let image_bbox = document.page.images[1].bbox.unwrap();
    let region = store
        .locate_region(
            "figure-paper",
            &manifest.pdf_sha1,
            0,
            [
                image_bbox[0] - 2.0,
                image_bbox[1] - 2.0,
                image_bbox[2] + 2.0,
                image_bbox[3] + 2.0,
            ],
            10,
        )
        .unwrap();
    assert!(
        region
            .images
            .iter()
            .any(|image| image.id == document.page.images[1].id)
    );
    assert!(
        region
            .captions
            .iter()
            .any(|span| span.text.contains("Figure 1"))
    );
}

#[test]
fn rebuilds_invalid_or_stale_cache_and_rejects_bad_inputs() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("paper.pdf");
    fs::write(&pdf_path, minimal_text_pdf("First index revision")).unwrap();
    let index_dir = temp.path().join("index");
    let store = PdfIndexStore::new(index_dir.clone());
    let first = store.ensure_index("paper-1", &pdf_path).unwrap();
    let cache_dir = index_dir.join("paper-1").join(&first.pdf_sha1);
    let manifest_path = cache_dir.join("manifest.json");

    let mut manifest_json: Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest_json["parserVersion"] = json!("0.0.0");
    fs::write(
        &manifest_path,
        serde_json::to_string(&manifest_json).unwrap(),
    )
    .unwrap();
    assert!(store.load_manifest("paper-1", &first.pdf_sha1).is_err());
    let rebuilt = store.ensure_index("paper-1", &pdf_path).unwrap();
    assert_eq!(rebuilt.parser_version, "0.3.82");
    assert_eq!(rebuilt.pdf_sha1, first.pdf_sha1);

    fs::remove_file(cache_dir.join("pages/page-0001.json")).unwrap();
    store.ensure_index("paper-1", &pdf_path).unwrap();
    assert!(cache_dir.join("pages/page-0001.json").is_file());

    fs::write(&pdf_path, minimal_text_pdf("Second index revision")).unwrap();
    let second = store.ensure_index("paper-1", &pdf_path).unwrap();
    assert_ne!(second.pdf_sha1, first.pdf_sha1);
    let second_page = store.load_page("paper-1", &second.pdf_sha1, 0).unwrap();
    assert!(second_page.markdown.contains("Second"));

    assert!(matches!(
        store.load_manifest("paper-1", "../not-a-hash"),
        Err(error) if error.category == PdfErrorCategory::Path
    ));
    assert!(matches!(
        store.load_page("paper-1", &second.pdf_sha1, 10),
        Err(error) if error.category == PdfErrorCategory::NotFound
    ));
    assert!(matches!(
        store.ensure_index("", &pdf_path),
        Err(error) if error.category == PdfErrorCategory::Path
    ));
    let invalid = temp.path().join("invalid.pdf");
    fs::write(&invalid, b"not a pdf").unwrap();
    assert!(matches!(
        store.ensure_index("paper-1", &invalid),
        Err(error) if error.category == PdfErrorCategory::Content
    ));
    assert!(matches!(
        store.ensure_index("paper-1", &temp.path().join("missing.pdf")),
        Err(error) if error.category == PdfErrorCategory::NotFound
    ));
}

#[test]
fn sanitizes_source_ids_without_escaping_index_dir() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("paper.pdf");
    fs::write(&pdf_path, minimal_text_pdf("Source id safety")).unwrap();
    let index_dir = temp.path().join("index");
    let store = PdfIndexStore::new(index_dir.clone());
    let manifest = store
        .ensure_index("../../outside:attachment:att-1", &pdf_path)
        .unwrap();
    assert_eq!(manifest.source_id, "../../outside:attachment:att-1");
    assert!(!temp.path().join("outside").exists());
    let entries = fs::read_dir(&index_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].contains('/'));
    assert!(!entries[0].contains('\\'));
    assert!(!entries[0].contains(".."));
    assert!(
        index_dir
            .join(&entries[0])
            .join(&manifest.pdf_sha1)
            .join("manifest.json")
            .is_file()
    );
}

async fn service_fixture() -> (tempfile::TempDir, Arc<Storage>, PathBuf) {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(&temp.path().join("radar.db")).await.unwrap());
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
    let data_dir = temp.path().join("data");
    let pdf_dir = data_dir.join("pdfs");
    (temp, storage, pdf_dir)
}

#[tokio::test]
async fn pdf_service_derives_index_dir_and_isolates_attachment_indexes() {
    let (temp, storage, pdf_dir) = service_fixture().await;
    let service = PdfService::new(storage.clone(), &pdf_dir);
    assert_eq!(
        service.index_dir(),
        pdf_dir.parent().unwrap().join(PDF_INDEX_DIRNAME)
    );

    fs::create_dir_all(&pdf_dir).unwrap();
    let paper_pdf = minimal_text_pdf("Paper local PDF");
    let paper_file_name = safe_file_name("paper-1");
    fs::write(pdf_dir.join(&paper_file_name), &paper_pdf).unwrap();
    storage
        .upsert_local_pdf(LocalPdfUpdate {
            paper_id: "paper-1".to_owned(),
            file_name: paper_file_name,
            source_url: "https://example.org/paper-1.pdf".to_owned(),
            size_bytes: paper_pdf.len() as i64,
            status: "ready".to_owned(),
            error: None,
        })
        .await
        .unwrap();
    let paper_manifest = service.ensure_index_for_paper("paper-1").await.unwrap();
    assert_eq!(paper_manifest.source_id, "paper-1");
    let paper_page = service
        .index_store()
        .load_page("paper-1", &paper_manifest.pdf_sha1, 0)
        .unwrap();
    assert!(paper_page.markdown.contains("Paper local PDF"));

    let library_dir = pdf_dir.join("library");
    fs::create_dir_all(&library_dir).unwrap();
    for (id, text) in [("att-1", "Attachment One"), ("att-2", "Attachment Two")] {
        let file_name = safe_file_name(id);
        let bytes = minimal_text_pdf(text);
        fs::write(library_dir.join(&file_name), &bytes).unwrap();
        storage
            .add_library_attachment(&LibraryAttachmentInput {
                id: id.to_owned(),
                paper_id: "paper-1".to_owned(),
                file_name,
                display_name: format!("{id}.pdf"),
                source_url: String::new(),
                kind: "uploaded".to_owned(),
                size_bytes: bytes.len() as i64,
                page_count: Some(1),
            })
            .await
            .unwrap();
    }

    let first = service.ensure_index_for_attachment("att-1").await.unwrap();
    let second = service.ensure_index_for_attachment("att-2").await.unwrap();
    assert_eq!(
        service
            .verified_library_attachment_path("att-1")
            .await
            .unwrap(),
        library_dir.join(safe_file_name("att-1"))
    );
    assert_eq!(first.source_id, "attachment:att-1");
    assert_eq!(second.source_id, "attachment:att-2");
    assert_ne!(first.pdf_sha1, second.pdf_sha1);
    let first_page = service
        .index_store()
        .load_page("attachment:att-1", &first.pdf_sha1, 0)
        .unwrap();
    let second_page = service
        .index_store()
        .load_page("attachment:att-2", &second.pdf_sha1, 0)
        .unwrap();
    assert!(first_page.markdown.contains("Attachment One"));
    assert!(!first_page.markdown.contains("Attachment Two"));
    assert!(second_page.markdown.contains("Attachment Two"));
    assert!(!second_page.markdown.contains("Attachment One"));
    assert_eq!(fs::read_dir(service.index_dir()).unwrap().count(), 3);

    let custom_index = pdf_dir.parent().unwrap().join("custom-index");
    let custom_service =
        PdfService::new(storage.clone(), &pdf_dir).with_index_dir(custom_index.clone());
    assert_eq!(custom_service.index_dir(), custom_index);
    let custom_manifest = custom_service
        .ensure_index_for_attachment("att-1")
        .await
        .unwrap();
    assert_eq!(custom_manifest.source_id, "attachment:att-1");
    assert_eq!(fs::read_dir(&custom_index).unwrap().count(), 1);

    assert!(matches!(
        service.ensure_index_for_attachment("missing").await,
        Err(PdfServiceError::NotFound(_))
    ));
    assert!(matches!(
        service.ensure_index_for_paper("paper-2").await,
        Err(PdfServiceError::NotFound(_))
    ));

    let migrated_pdf_dir = temp.path().join("moved").join("pdfs");
    service.set_pdf_dir(migrated_pdf_dir.clone());
    assert_eq!(service.pdf_dir(), migrated_pdf_dir);
    assert_eq!(
        service.index_dir(),
        migrated_pdf_dir.parent().unwrap().join(PDF_INDEX_DIRNAME)
    );
}
