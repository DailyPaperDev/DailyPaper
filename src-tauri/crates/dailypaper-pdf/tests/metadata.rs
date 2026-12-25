use std::fs;

use tempfile::tempdir;

use dailypaper_pdf::{PdfErrorCategory, extract_pdf_metadata};

fn metadata_pdf(title: &str, author: &str, pages_count: usize) -> Vec<u8> {
    let content = "BT /F1 24 Tf 72 720 Td (Metadata sample) Tj ET\n";
    let kids = (0..pages_count)
        .map(|index| format!("{} 0 R", 5 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages_count} >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ),
    ];
    for _ in 0..pages_count {
        objects.push(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 3 0 R >> >> >>"
                .to_owned(),
        );
    }
    let info_object = objects.len() + 1;
    objects.push(format!(
        "<< /Title ({title}) /Author ({author}) /Subject (DailyPaper metadata) /Keywords (paper, local) /Creator (DailyPaper Test) /Producer (Test Producer) /CreationDate (D:20261223120000Z) /ModDate (D:20261223123000Z) /doi (10.1038/s41586-026-11434-2) >>"
    ));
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
            "trailer\n<< /Size {} /Root 1 0 R /Info {info_object} 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[test]
fn extracts_document_metadata_and_file_facts() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("sample.pdf");
    let bytes = metadata_pdf("DailyPaper Title", "Ada Lovelace", 2);
    fs::write(&path, &bytes).unwrap();
    let metadata = extract_pdf_metadata(&path).unwrap();
    assert_eq!(metadata.title.as_deref(), Some("DailyPaper Title"));
    assert_eq!(metadata.author.as_deref(), Some("Ada Lovelace"));
    assert_eq!(metadata.subject.as_deref(), Some("DailyPaper metadata"));
    assert_eq!(metadata.keywords.as_deref(), Some("paper, local"));
    assert_eq!(metadata.creator.as_deref(), Some("DailyPaper Test"));
    assert_eq!(metadata.producer.as_deref(), Some("Test Producer"));
    assert_eq!(metadata.creation_date.as_deref(), Some("D:20261223120000Z"));
    assert_eq!(
        metadata.modification_date.as_deref(),
        Some("D:20261223123000Z")
    );
    assert_eq!(metadata.doi.as_deref(), Some("10.1038/s41586-026-11434-2"));
    assert_eq!(metadata.page_count, 2);
    assert_eq!(metadata.file_size, bytes.len() as u64);
}

#[test]
fn rejects_missing_and_invalid_pdfs() {
    let temp = tempdir().unwrap();
    let missing = extract_pdf_metadata(&temp.path().join("missing.pdf")).unwrap_err();
    assert_eq!(missing.category, PdfErrorCategory::NotFound);
    let invalid = temp.path().join("invalid.pdf");
    fs::write(&invalid, b"not a pdf").unwrap();
    let error = extract_pdf_metadata(&invalid).unwrap_err();
    assert_eq!(error.category, PdfErrorCategory::Content);
}

fn xmp_metadata_pdf(xmp: &str) -> Vec<u8> {
    let content = "BT /F1 12 Tf 72 720 Td (XMP sample) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Metadata 6 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [5 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 3 0 R >> >> >>".to_owned(),
        format!(
            "<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{}endstream",
            xmp.len(),
            xmp
        ),
        "<< /Title (Info fallback title) /Author (Info fallback author) >>".to_owned(),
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
            "trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[test]
fn extracts_xmp_title_authors_subject_and_prism_doi() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("s41586-026-11434-2.pdf");
    let xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:prism="http://prismstandard.org/namespaces/basic/2.0/">
      <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Spatial single-cell transcriptome–translatome co-profiling in the ageing brain</rdf:li></rdf:Alt></dc:title>
      <dc:creator><rdf:Seq><rdf:li>Jiakun Tian</rdf:li><rdf:li>Jianting Guo</rdf:li></rdf:Seq></dc:creator>
      <dc:description><rdf:Alt><rdf:li xml:lang="x-default">Nature, doi:10.1038/s41586-026-11434-2</rdf:li></rdf:Alt></dc:description>
      <prism:doi>10.1038/s41586-026-11434-2</prism:doi>
      <prism:publicationName>Nature</prism:publicationName>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;
    fs::write(&path, xmp_metadata_pdf(xmp)).unwrap();
    let metadata = extract_pdf_metadata(&path).unwrap();
    assert_eq!(
        metadata.title.as_deref(),
        Some("Spatial single-cell transcriptome–translatome co-profiling in the ageing brain")
    );
    assert_eq!(
        metadata.author.as_deref(),
        Some("Jiakun Tian; Jianting Guo")
    );
    assert_eq!(
        metadata.subject.as_deref(),
        Some("Nature, doi:10.1038/s41586-026-11434-2")
    );
    assert_eq!(metadata.doi.as_deref(), Some("10.1038/s41586-026-11434-2"));
    assert_eq!(metadata.page_count, 1);
}
