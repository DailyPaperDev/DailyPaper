#![allow(dead_code)]

use std::{fs, path::PathBuf, sync::Arc};

use dailypaper_pdf::PdfService;
use dailypaper_storage::{
    LibraryAttachmentInput, LibraryPaperInput, LibraryPaperMetadata, Storage,
};
use tempfile::TempDir;

pub fn build_pdf(objects: Vec<Vec<u8>>) -> Vec<u8> {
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

fn text_stream(text: &str, x: f64, y: f64) -> Vec<u8> {
    let mut content = format!("BT /F1 12 Tf {x} {y} Td\n");
    content.push_str(&format!("({text}) Tj\n"));
    content.push_str("ET\n");
    content.into_bytes()
}

pub fn minimal_text_pdf(text: &str) -> Vec<u8> {
    build_pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream_object(&text_stream(text, 72.0, 720.0)),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ])
}

pub struct TestContext {
    pub temp: TempDir,
    pub storage: Arc<Storage>,
    pub pdf: Arc<PdfService>,
    pub pdf_dir: PathBuf,
    pub agent_root: PathBuf,
}

pub async fn test_context() -> TestContext {
    let temp = tempfile::tempdir().expect("tempdir");
    let storage = Arc::new(
        Storage::open(temp.path().join("radar.db"))
            .await
            .expect("storage"),
    );
    let pdf_dir = temp.path().join("pdfs");
    let pdf = Arc::new(PdfService::new(Arc::clone(&storage), &pdf_dir));
    let agent_root = temp.path().join("agent");
    TestContext {
        temp,
        storage,
        pdf,
        pdf_dir,
        agent_root,
    }
}

pub async fn create_paper(storage: &Storage, doi: &str, title: &str) -> String {
    storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: LibraryPaperMetadata {
                doi: doi.to_owned(),
                title: title.to_owned(),
                ..Default::default()
            },
            source: "crossref".to_owned(),
            source_id: doi.to_owned(),
            source_url: "https://example.org/paper".to_owned(),
        })
        .await
        .expect("upsert paper")
        .paper
        .id
}

pub async fn add_attachment(
    storage: &Storage,
    pdf_dir: &std::path::Path,
    paper_id: &str,
    attachment_id: &str,
    file_name: &str,
    bytes: &[u8],
) {
    let library_dir = pdf_dir.join("library");
    fs::create_dir_all(&library_dir).expect("library dir");
    fs::write(library_dir.join(file_name), bytes).expect("write attachment");
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: attachment_id.to_owned(),
            paper_id: paper_id.to_owned(),
            file_name: file_name.to_owned(),
            display_name: format!("{attachment_id}.pdf"),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: bytes.len() as i64,
            page_count: Some(1),
        })
        .await
        .expect("add attachment");
}

pub async fn seeded_paper_with_attachment() -> (TestContext, String) {
    let context = test_context().await;
    let paper_id = create_paper(&context.storage, "10.1000/agent-test", "Agent Test Paper").await;
    let bytes = minimal_text_pdf("Agent attachment text");
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-1",
        "aaaaaaaaaaaaaaaaaaaaaaaa.pdf",
        &bytes,
    )
    .await;
    (context, paper_id)
}
