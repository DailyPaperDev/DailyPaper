use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use pdfium_render::prelude::{PdfDocumentMetadataTagType, Pdfium};
use serde::{Deserialize, Serialize};

use crate::{PdfError, PdfErrorCategory};

/// Process-wide lock for native PDFium access. PDFium is not thread-safe, and
/// both metadata extraction and `pdf4rag` full-text parsing use the same
/// embedded library.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock_pdfium() -> MutexGuard<'static, ()> {
    PDFIUM_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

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

fn metadata_tag(
    metadata: &pdfium_render::prelude::PdfMetadata<'_>,
    tag: PdfDocumentMetadataTagType,
) -> Option<String> {
    clean_metadata_value(metadata.get(tag).map(|item| item.value().to_owned()))
}

/// Extract standard document metadata and file facts from a local PDF using
/// the bundled PDFium library. Runs on a blocking worker in the API layer.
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

    let _guard = lock_pdfium();
    let bindings = Pdfium::bind_to_library(pdf4rag::pdfium_lib_path())
        .map_err(|_| PdfError::new("PDF 元信息解析不可用", PdfErrorCategory::Parse))?;
    let pdfium = Pdfium::new(bindings);
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|_| PdfError::new("PDF 元信息解析失败", PdfErrorCategory::Parse))?;
    let metadata = document.metadata();
    let page_count = document.pages().len() as usize;
    let file_metadata = PdfFileMetadata {
        page_count,
        file_size,
        title: metadata_tag(metadata, PdfDocumentMetadataTagType::Title),
        author: metadata_tag(metadata, PdfDocumentMetadataTagType::Author),
        subject: metadata_tag(metadata, PdfDocumentMetadataTagType::Subject),
        keywords: metadata_tag(metadata, PdfDocumentMetadataTagType::Keywords),
        creator: metadata_tag(metadata, PdfDocumentMetadataTagType::Creator),
        producer: metadata_tag(metadata, PdfDocumentMetadataTagType::Producer),
        creation_date: metadata_tag(metadata, PdfDocumentMetadataTagType::CreationDate),
        modification_date: metadata_tag(metadata, PdfDocumentMetadataTagType::ModificationDate),
    };
    Ok(file_metadata)
}
