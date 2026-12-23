use std::path::Path;

use pdf4rag::{ParseOptions, parse_pdf, resolve_output_paths};
use serde::{Deserialize, Serialize};

use crate::{PdfError, PdfErrorCategory};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfParseOptions {
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub include_blocks: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPdf {
    pub markdown: String,
    pub markdown_path: String,
    pub page_count: usize,
}

/// Parse a local PDF into Markdown (+ figure crops under `output_dir`) with
/// `pdf4rag` in a single in-process PDFium worker.
///
/// Keeping `num_workers = 1` matches the existing single-worker parse behavior
/// and avoids spawning `--worker` subprocesses before the desktop binary wires
/// that mode. `llm = None` and `image_summary = false` keep parsing local.
pub fn parse_pdf_to_markdown(
    pdf_path: &Path,
    output_dir: &Path,
    options: &PdfParseOptions,
) -> Result<ParsedPdf, PdfError> {
    if !pdf_path.is_file() {
        return Err(PdfError::new("本地 PDF 不存在", PdfErrorCategory::NotFound));
    }
    let mut header = [0u8; 5];
    let mut file = std::fs::File::open(pdf_path)
        .map_err(|_| PdfError::new("PDF 文件无效", PdfErrorCategory::Content))?;
    use std::io::Read;
    file.read_exact(&mut header)
        .map_err(|_| PdfError::new("PDF 文件无效", PdfErrorCategory::Content))?;
    if !crate::validate_pdf_header(&header) {
        return Err(PdfError::new("PDF 文件无效", PdfErrorCategory::Content));
    }
    let (pdf, _out_dir, assets_dir, markdown_path) =
        resolve_output_paths(pdf_path, None, Some(output_dir)).map_err(map_parse_error)?;
    let parse_options = ParseOptions {
        num_workers: 1,
        llm: None,
        image_summary: false,
        plain: options.plain,
        write_files: true,
        include_blocks: options.include_blocks,
        ..Default::default()
    };
    let _pdfium_guard = crate::metadata::lock_pdfium();
    let outcome =
        parse_pdf(&pdf, &markdown_path, &assets_dir, &parse_options).map_err(map_parse_error)?;
    Ok(ParsedPdf {
        markdown: outcome.markdown,
        markdown_path: markdown_path.to_string_lossy().into_owned(),
        page_count: outcome.pages.len(),
    })
}

fn map_parse_error(_error: pdf4rag::Error) -> PdfError {
    PdfError::new("PDF 全文解析失败", PdfErrorCategory::Parse)
}
