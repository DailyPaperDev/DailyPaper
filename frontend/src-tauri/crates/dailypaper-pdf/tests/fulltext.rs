use std::fs;

use tempfile::tempdir;

use dailypaper_pdf::PdfErrorCategory;
use dailypaper_pdf::{PdfParseOptions, parse_pdf_to_markdown};

fn minimal_pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 24 Tf 72 720 Td ({text}) Tj ET\n");
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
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

#[test]
fn validates_input_before_parsing() {
    let temp = tempdir().unwrap();
    let missing = parse_pdf_to_markdown(
        &temp.path().join("missing.pdf"),
        temp.path(),
        &PdfParseOptions::default(),
    )
    .unwrap_err();
    assert_eq!(missing.category, PdfErrorCategory::NotFound);
    let invalid = temp.path().join("invalid.pdf");
    fs::write(&invalid, b"not a pdf").unwrap();
    let error =
        parse_pdf_to_markdown(&invalid, temp.path(), &PdfParseOptions::default()).unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Content);
}

#[test]
fn parses_real_pdf_to_markdown_with_pdf4rag() {
    let temp = tempdir().unwrap();
    let pdf_path = temp.path().join("sample.pdf");
    fs::write(&pdf_path, minimal_pdf("Hello DailyPaper PDF")).unwrap();
    let output_dir = temp.path().join("parsed");
    let parsed = parse_pdf_to_markdown(
        &pdf_path,
        &output_dir,
        &PdfParseOptions {
            plain: true,
            include_blocks: false,
        },
    )
    .unwrap();
    assert_eq!(parsed.page_count, 1);
    assert!(parsed.markdown.contains("Hello"));
    assert!(parsed.markdown.contains("DailyPaper"));
    let markdown_path = std::path::PathBuf::from(&parsed.markdown_path);
    assert!(markdown_path.is_file());
    assert_eq!(
        fs::read_to_string(&markdown_path).unwrap().trim(),
        parsed.markdown.trim()
    );
}
