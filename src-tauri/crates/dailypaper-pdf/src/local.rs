use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};

use crate::{PdfError, PdfErrorCategory};

pub const AUTO_DOWNLOAD_SETTING: &str = "pdf_auto_download";
pub const DEFAULT_AUTO_DOWNLOAD: bool = true;

/// Derive a stable, path-safe file name from a paper id.
pub fn safe_file_name(paper_id: &str) -> String {
    let digest = Sha1::digest(paper_id.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("{}.pdf", &digest[..24])
}

pub fn is_safe_file_name(file_name: &str) -> bool {
    let bytes = file_name.as_bytes();
    bytes.len() == 28
        && bytes.ends_with(b".pdf")
        && bytes[..24]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Resolve a stored file name inside the PDF root, rejecting traversal and
/// non-DailyPaper names.
pub fn resolve_pdf_path(pdf_dir: &Path, file_name: &str) -> Result<PathBuf, PdfError> {
    if !is_safe_file_name(file_name) {
        return Err(PdfError::new("非法的 PDF 文件名", PdfErrorCategory::Path));
    }
    Ok(pdf_dir.join(file_name))
}

pub fn validate_pdf_header(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}
