use std::path::Path;

use pdf_oxide::{PdfDocument, extractors::XmpExtractor};
use serde::{Deserialize, Serialize};

use crate::{PdfError, PdfErrorCategory};

const MAX_METADATA_VALUE_CHARS: usize = 4000;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfFileMetadata {
    pub page_count: usize,
    pub file_size: u64,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub modification_date: Option<String>,
    /// DOI resolved from Info custom entries or XMP (for example Springer
    /// `prism:doi` / Info `/doi`), so metadata lookup can prefer it.
    pub doi: Option<String>,
}

fn clean_metadata_value(value: Option<String>) -> Option<String> {
    let value = value?;
    let trimmed = value.trim_matches(|ch: char| ch.is_control() || ch.is_whitespace());
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() <= MAX_METADATA_VALUE_CHARS {
        return Some(trimmed.to_owned());
    }
    Some(trimmed.chars().take(MAX_METADATA_VALUE_CHARS).collect())
}

fn extract_document_doi(document: &PdfDocument, custom_info: &[String]) -> Option<String> {
    for value in custom_info {
        if let Some(doi) = crate::extract_doi(value) {
            return Some(doi);
        }
    }
    let xmp = XmpExtractor::extract(document).ok().flatten()?;
    for key in ["prism:doi", "pdfx:doi", "crossmark:DOI", "dc:identifier"] {
        if let Some(value) = xmp.custom.get(key)
            && let Some(doi) = crate::extract_doi(value)
        {
            return Some(doi);
        }
    }
    xmp.custom
        .values()
        .find_map(|value| crate::extract_doi(value))
}

/// Extract standard document metadata and file facts from a local PDF using
/// the pure-Rust `pdf_oxide` backend (Info dictionary merged with XMP).
/// Runs on a blocking worker in the API layer.
pub fn extract_pdf_metadata(pdf_path: &Path) -> Result<PdfFileMetadata, PdfError> {
    if !pdf_path.is_file() {
        return Err(PdfError::new("本地 PDF 不存在", PdfErrorCategory::NotFound));
    }
    let file_size = std::fs::metadata(pdf_path)
        .map_err(|_| PdfError::new("本地 PDF 无法读取", PdfErrorCategory::Io))?
        .len();
    let mut header = [0u8; 5];
    {
        use std::io::Read;
        let mut file = std::fs::File::open(pdf_path)
            .map_err(|_| PdfError::new("本地 PDF 无法读取", PdfErrorCategory::Io))?;
        file.read_exact(&mut header)
            .map_err(|_| PdfError::new("本地文件不是有效 PDF", PdfErrorCategory::Content))?;
    }
    if !crate::validate_pdf_header(&header) {
        return Err(PdfError::new(
            "本地文件不是有效 PDF",
            PdfErrorCategory::Content,
        ));
    }

    let document = PdfDocument::open(pdf_path)
        .map_err(|_| PdfError::new("PDF 元信息解析失败", PdfErrorCategory::Parse))?;
    let page_count = document
        .page_count()
        .map_err(|_| PdfError::new("PDF 元信息解析失败", PdfErrorCategory::Parse))?;
    let info = document
        .effective_metadata()
        .map_err(|_| PdfError::new("PDF 元信息解析失败", PdfErrorCategory::Parse))?;
    let custom_info: Vec<String> = info.custom.values().cloned().collect();
    let doi = extract_document_doi(&document, &custom_info);
    Ok(PdfFileMetadata {
        page_count,
        file_size,
        title: clean_metadata_value(info.title),
        author: clean_metadata_value(info.author),
        subject: clean_metadata_value(info.subject),
        keywords: clean_metadata_value(info.keywords),
        creator: clean_metadata_value(info.creator),
        producer: clean_metadata_value(info.producer),
        creation_date: clean_metadata_value(info.creation_date),
        modification_date: clean_metadata_value(info.mod_date),
        doi,
    })
}
