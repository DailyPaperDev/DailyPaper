use std::{fs, path::Path};

use pdf_oxide::{PdfDocument, converters::ConversionOptions};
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

/// Parse a local PDF into Markdown (+ extracted image files under
/// `output_dir/extracted_assets`) with the pure-Rust `pdf_oxide` backend.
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
    fs::create_dir_all(output_dir)
        .map_err(|_| PdfError::new("PDF 全文解析失败", PdfErrorCategory::Io))?;
    let document = PdfDocument::open(pdf_path)
        .map_err(|_| PdfError::new("PDF 全文解析失败", PdfErrorCategory::Parse))?;
    let page_count = document
        .page_count()
        .map_err(|_| PdfError::new("PDF 全文解析失败", PdfErrorCategory::Parse))?;
    let assets_dir = output_dir.join("extracted_assets");
    let conversion_options = ConversionOptions {
        detect_headings: !options.plain,
        extract_tables: !options.plain,
        include_images: true,
        embed_images: false,
        image_output_dir: Some(assets_dir.to_string_lossy().into_owned()),
        ..Default::default()
    };
    let markdown = document
        .to_markdown_all(&conversion_options)
        .map_err(|_| PdfError::new("PDF 全文解析失败", PdfErrorCategory::Parse))?;
    let assets_prefix = format!("{}/", assets_dir.to_string_lossy());
    let markdown = markdown.replace(&assets_prefix, "extracted_assets/");
    let stem = pdf_path
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("document");
    let markdown_path = output_dir.join(format!("{stem}.md"));
    fs::write(&markdown_path, &markdown)
        .map_err(|_| PdfError::new("PDF 全文解析结果写入失败", PdfErrorCategory::Io))?;
    Ok(ParsedPdf {
        markdown,
        markdown_path: markdown_path.to_string_lossy().into_owned(),
        page_count,
    })
}
