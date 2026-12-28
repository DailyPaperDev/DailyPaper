//! Pre-parsed, per-page PDF index used by the reading agent. The cache keeps
//! page-space geometry (`page-v1`), reading order, Markdown and deduplicated
//! image assets so later tool calls never re-parse the PDF.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use dailypaper_paths::{set_private_directory_permissions, set_private_file_permissions};
use pdf_oxide::{PdfDocument, ReadingOrder, converters::ConversionOptions, layout::TextSpan};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::{PdfError, PdfErrorCategory};

pub const PDF_INDEX_DIRNAME: &str = "pdf-index";
pub const PDF_INDEX_SCHEMA_VERSION: u32 = 1;
const PDF_INDEX_PARSER: &str = "pdf_oxide";
const PDF_INDEX_PARSER_VERSION: &str = "0.3.80";
const PDF_INDEX_CONFIG: &str = "page-v1|reading=column-aware|images=png-sha1|interleave=v2";
const DEFAULT_PAGE_WIDTH: f64 = 612.0;
const DEFAULT_PAGE_HEIGHT: f64 = 792.0;
const MAX_INDEXED_PAGES: usize = 500_000;
const CAPTION_PROXIMITY_POINTS: f64 = 96.0;

static STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfIndexManifest {
    pub schema_version: u32,
    pub parser: String,
    pub parser_version: String,
    pub config_hash: String,
    pub source_id: String,
    pub pdf_sha1: String,
    pub page_count: usize,
    pub width: f64,
    pub height: f64,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfTextSpan {
    pub id: String,
    pub text: String,
    pub bbox: [f64; 4],
    pub font_name: String,
    pub font_size: f64,
    pub rotation_degrees: f64,
    pub reading_order: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfImageRef {
    pub id: String,
    pub image_id: String,
    pub path: String,
    pub bbox: Option<[f64; 4]>,
    pub width: u32,
    pub height: u32,
    pub reading_order: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageIndex {
    pub page_index: usize,
    pub width: f64,
    pub height: f64,
    pub rotation: i32,
    pub visible_box: [f64; 4],
    pub media_box: [f64; 4],
    pub spans: Vec<PdfTextSpan>,
    pub images: Vec<PdfImageRef>,
    pub reading_order: Vec<String>,
    pub markdown_file: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageDocument {
    pub page: PdfPageIndex,
    pub markdown: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfSearchHit {
    pub page_index: usize,
    pub element_id: String,
    pub quote: String,
    pub bbox: [f64; 4],
    pub score: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfRegionContext {
    pub page_index: usize,
    pub rect: [f64; 4],
    pub spans: Vec<PdfTextSpan>,
    pub images: Vec<PdfImageRef>,
    pub before: Vec<PdfTextSpan>,
    pub after: Vec<PdfTextSpan>,
    pub captions: Vec<PdfTextSpan>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfPassageMatch {
    pub page_index: usize,
    pub element_id: String,
    pub bbox: [f64; 4],
    pub quads: Vec<Vec<f64>>,
    pub quote: String,
}

#[derive(Clone, Debug)]
pub struct PdfIndexStore {
    index_dir: PathBuf,
}

impl PdfIndexStore {
    pub fn new(index_dir: PathBuf) -> Self {
        Self { index_dir }
    }

    pub fn index_dir(&self) -> &Path {
        &self.index_dir
    }

    /// Resolve a cache-relative asset (for example an image from a page index)
    /// inside the immutable cache directory for this source and PDF hash.
    pub fn asset_path(
        &self,
        source_id: &str,
        pdf_sha1: &str,
        relative_path: &str,
    ) -> Result<PathBuf, PdfError> {
        let pdf_sha1 = normalize_pdf_sha1(pdf_sha1)?;
        let cache_dir = self.cache_dir(source_id, &pdf_sha1);
        safe_cache_relative(&cache_dir, relative_path)
    }

    pub fn ensure_index(
        &self,
        source_id: &str,
        pdf_path: &Path,
    ) -> Result<PdfIndexManifest, PdfError> {
        if source_id.trim().is_empty() {
            return Err(PdfError::new(
                "PDF 索引来源 ID 不能为空",
                PdfErrorCategory::Path,
            ));
        }
        let pdf_sha1 = sha1_pdf_file(pdf_path)?;
        let source_dir = self.index_dir.join(safe_source_id(source_id));
        let cache_dir = source_dir.join(&pdf_sha1);

        if let Ok(manifest) = self.load_manifest(source_id, &pdf_sha1)
            && index_files_complete(&cache_dir, &manifest)
        {
            return Ok(manifest);
        }

        ensure_private_directory(&self.index_dir)?;
        ensure_private_directory(&source_dir)?;
        let staging = source_dir.join(format!(
            ".{pdf_sha1}.{}.{}.tmp",
            std::process::id(),
            STAGING_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = remove_path(&staging);
        ensure_private_directory(&staging)?;

        let build_result = (|| -> Result<PdfIndexManifest, PdfError> {
            ensure_private_directory(&staging.join("pages"))?;
            ensure_private_directory(&staging.join("markdown"))?;
            ensure_private_directory(&staging.join("images"))?;
            let manifest = build_index_in_staging(source_id, &pdf_sha1, pdf_path, &staging)?;
            let backup = source_dir.join(format!(
                ".{pdf_sha1}.old.{}.{}.tmp",
                std::process::id(),
                STAGING_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = remove_path(&backup);
            if cache_dir.exists() {
                fs::rename(&cache_dir, &backup)
                    .map_err(|_| PdfError::new("PDF 索引缓存更新失败", PdfErrorCategory::Io))?;
            }
            if fs::rename(&staging, &cache_dir).is_err() {
                let _ = remove_path(&cache_dir);
                if backup.exists() {
                    let _ = fs::rename(&backup, &cache_dir);
                }
                return Err(PdfError::new("PDF 索引缓存写入失败", PdfErrorCategory::Io));
            }
            let _ = remove_path(&backup);
            let _ = set_private_directory_permissions(&cache_dir);
            for child in ["pages", "markdown", "images"] {
                let _ = set_private_directory_permissions(&cache_dir.join(child));
            }
            Ok(manifest)
        })();

        if build_result.is_err() {
            let _ = remove_path(&staging);
        }
        build_result
    }

    pub fn load_manifest(
        &self,
        source_id: &str,
        pdf_sha1: &str,
    ) -> Result<PdfIndexManifest, PdfError> {
        if source_id.trim().is_empty() {
            return Err(PdfError::new(
                "PDF 索引来源 ID 不能为空",
                PdfErrorCategory::Path,
            ));
        }
        let pdf_sha1 = normalize_pdf_sha1(pdf_sha1)?;
        let cache_dir = self.cache_dir(source_id, &pdf_sha1);
        let manifest = read_manifest_at(&cache_dir)?;
        if !manifest_matches(&manifest, source_id, &pdf_sha1) {
            return Err(PdfError::new("PDF 索引缓存已过期", PdfErrorCategory::Parse));
        }
        Ok(manifest)
    }

    pub fn load_page(
        &self,
        source_id: &str,
        pdf_sha1: &str,
        page_index: usize,
    ) -> Result<PdfPageDocument, PdfError> {
        let pdf_sha1 = normalize_pdf_sha1(pdf_sha1)?;
        let manifest = self.load_manifest(source_id, &pdf_sha1)?;
        if page_index >= manifest.page_count {
            return Err(PdfError::new("PDF 页码不存在", PdfErrorCategory::NotFound));
        }
        let cache_dir = self.cache_dir(source_id, &pdf_sha1);
        read_page_at(&cache_dir, page_index)
    }

    pub fn search_pages(
        &self,
        source_id: &str,
        pdf_sha1: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<PdfSearchHit>, PdfError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let terms = query
            .split_whitespace()
            .map(normalize_search_text)
            .filter(|term| !term.is_empty())
            .collect::<Vec<_>>();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let phrase = terms.join(" ");
        let pdf_sha1 = normalize_pdf_sha1(pdf_sha1)?;
        let manifest = self.load_manifest(source_id, &pdf_sha1)?;
        let cache_dir = self.cache_dir(source_id, &pdf_sha1);
        let mut hits = Vec::new();

        for page_index in 0..manifest.page_count {
            let document = read_page_at(&cache_dir, page_index)?;
            let mut page_hits = Vec::new();
            for span in &document.page.spans {
                let haystack = normalize_search_text(&span.text);
                let exact = haystack.contains(&phrase);
                let all_terms = terms.iter().all(|term| haystack.contains(term.as_str()));
                if !exact && !all_terms {
                    continue;
                }
                let matched_terms = terms
                    .iter()
                    .filter(|term| haystack.contains(term.as_str()))
                    .count() as f64;
                let density = (phrase.chars().count() as f64
                    / haystack.chars().count().max(1) as f64)
                    .min(0.5);
                let score = if exact {
                    3.0 + density
                } else {
                    2.0 + 0.5 * matched_terms / terms.len() as f64
                };
                page_hits.push(PdfSearchHit {
                    page_index,
                    element_id: span.id.clone(),
                    quote: span.text.clone(),
                    bbox: span.bbox,
                    score,
                });
            }
            if page_hits.is_empty() {
                let markdown = normalize_search_text(&document.markdown);
                let exact = markdown.contains(&phrase);
                let all_terms = terms.iter().all(|term| markdown.contains(term.as_str()));
                if exact || all_terms {
                    page_hits.push(PdfSearchHit {
                        page_index,
                        element_id: format!("p{page_index}-markdown"),
                        quote: snippet_around_terms(&document.markdown, &terms),
                        bbox: [0.0, 0.0, document.page.width, document.page.height],
                        score: if exact { 1.5 } else { 1.0 },
                    });
                }
            }
            hits.extend(page_hits);
        }

        hits.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then(left.page_index.cmp(&right.page_index))
                .then(left.element_id.cmp(&right.element_id))
        });
        hits.truncate(limit.min(500));
        Ok(hits)
    }

    pub fn locate_region(
        &self,
        source_id: &str,
        pdf_sha1: &str,
        page_index: usize,
        rect: [f64; 4],
        max_spans: usize,
    ) -> Result<PdfRegionContext, PdfError> {
        let document = self.load_page(source_id, pdf_sha1, page_index)?;
        let page = document.page;
        let rect = normalize_region_rect(rect, page.width, page.height);
        let overlapping_indices = page
            .spans
            .iter()
            .enumerate()
            .filter(|(_, span)| rects_overlap(span.bbox, rect))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let spans = overlapping_indices
            .iter()
            .take(max_spans)
            .filter_map(|index| page.spans.get(*index).cloned())
            .collect::<Vec<_>>();
        let images = page
            .images
            .iter()
            .filter(|image| image.bbox.is_some_and(|bbox| rects_overlap(bbox, rect)))
            .cloned()
            .collect::<Vec<_>>();

        let (before, after) = if max_spans == 0 {
            (Vec::new(), Vec::new())
        } else if let (Some(first), Some(last)) = (
            overlapping_indices.first().copied(),
            overlapping_indices.last().copied(),
        ) {
            let before_start = first.saturating_sub(max_spans);
            let after_end = (last + 1 + max_spans).min(page.spans.len());
            (
                page.spans[before_start..first].to_vec(),
                page.spans[(last + 1).min(after_end)..after_end].to_vec(),
            )
        } else if let Some(nearest) = nearest_span_index(&page.spans, rect) {
            let before_start = nearest.saturating_sub(max_spans);
            let after_end = (nearest + 1 + max_spans).min(page.spans.len());
            (
                page.spans[before_start..nearest].to_vec(),
                page.spans[(nearest + 1).min(after_end)..after_end].to_vec(),
            )
        } else {
            (Vec::new(), Vec::new())
        };

        let expanded = expand_rect(rect, CAPTION_PROXIMITY_POINTS, page.width, page.height);
        let image_rects = images
            .iter()
            .filter_map(|image| image.bbox)
            .collect::<Vec<_>>();
        let mut captions = Vec::new();
        if max_spans > 0 {
            for span in &page.spans {
                if !looks_like_caption(&span.text) || captions.len() >= max_spans {
                    continue;
                }
                let near_region = rects_overlap(span.bbox, expanded);
                let near_image = image_rects.iter().any(|image| {
                    rects_overlap(
                        span.bbox,
                        expand_rect(*image, CAPTION_PROXIMITY_POINTS, page.width, page.height),
                    )
                });
                if near_region || near_image {
                    captions.push(span.clone());
                }
            }
        }

        Ok(PdfRegionContext {
            page_index,
            rect,
            spans,
            images,
            before,
            after,
            captions,
        })
    }

    pub fn find_passage(
        &self,
        source_id: &str,
        pdf_sha1: &str,
        page_index: Option<usize>,
        quote: &str,
        element_id: Option<&str>,
    ) -> Result<Option<PdfPassageMatch>, PdfError> {
        let pdf_sha1 = normalize_pdf_sha1(pdf_sha1)?;
        let manifest = self.load_manifest(source_id, &pdf_sha1)?;
        let pages = match page_index {
            Some(index) if index < manifest.page_count => vec![index],
            Some(_) => return Ok(None),
            None => (0..manifest.page_count).collect(),
        };
        let cache_dir = self.cache_dir(source_id, &pdf_sha1);
        for page_index in pages {
            let document = read_page_at(&cache_dir, page_index)?;
            if let Some(matched) = match_passage_in_page(&document, quote, element_id) {
                return Ok(Some(matched));
            }
        }
        Ok(None)
    }

    fn cache_dir(&self, source_id: &str, pdf_sha1: &str) -> PathBuf {
        self.index_dir
            .join(safe_source_id(source_id))
            .join(pdf_sha1)
    }
}

pub fn page_v1_quad(bbox: [f64; 4]) -> Vec<f64> {
    let x0 = bbox[0].min(bbox[2]);
    let y0 = bbox[1].min(bbox[3]);
    let x1 = bbox[0].max(bbox[2]);
    let y1 = bbox[1].max(bbox[3]);
    vec![x0, y0, x1, y0, x1, y1, x0, y1]
}

pub fn page_v1_quads_for_region(rect: [f64; 4]) -> Vec<Vec<f64>> {
    vec![page_v1_quad(rect)]
}

pub fn element_quads(bbox: [f64; 4]) -> Vec<Vec<f64>> {
    vec![page_v1_quad(bbox)]
}

pub fn pdf_rect_to_page_v1(rect: [f64; 4], visible_box: [f64; 4]) -> [f64; 4] {
    let width = (visible_box[2] - visible_box[0]).max(0.0);
    let height = (visible_box[3] - visible_box[1]).max(0.0);
    let rx0 = rect[0].min(rect[2]);
    let rx1 = rect[0].max(rect[2]);
    let ry0 = rect[1].min(rect[3]);
    let ry1 = rect[1].max(rect[3]);
    [
        round4((rx0 - visible_box[0]).clamp(0.0, width)),
        round4((visible_box[3] - ry1).clamp(0.0, height)),
        round4((rx1 - visible_box[0]).clamp(0.0, width)),
        round4((visible_box[3] - ry0).clamp(0.0, height)),
    ]
}

fn build_index_in_staging(
    source_id: &str,
    pdf_sha1: &str,
    pdf_path: &Path,
    staging: &Path,
) -> Result<PdfIndexManifest, PdfError> {
    let document = PdfDocument::open(pdf_path)
        .map_err(|_| PdfError::new("PDF 索引解析失败", PdfErrorCategory::Parse))?;
    let page_count = document
        .page_count()
        .map_err(|_| PdfError::new("PDF 索引解析失败", PdfErrorCategory::Parse))?;
    if page_count > MAX_INDEXED_PAGES {
        return Err(PdfError::new(
            "PDF 页数过多，无法建立索引",
            PdfErrorCategory::Parse,
        ));
    }
    let mut first_page_size = (0.0, 0.0);

    for page_index in 0..page_count {
        let (page, markdown) = build_page_index(&document, page_index, staging)?;
        if page_index == 0 {
            first_page_size = (page.width, page.height);
        }
        let markdown_path = staging.join(&page.markdown_file);
        write_private_file(&markdown_path, markdown.as_bytes())?;
        let page_path = staging.join(page_json_relative(page_index));
        let payload = serde_json::to_string_pretty(&page)
            .map_err(|_| PdfError::new("PDF 索引序列化失败", PdfErrorCategory::Io))?;
        write_private_file(&page_path, format!("{payload}\n").as_bytes())?;
    }

    let manifest = PdfIndexManifest {
        schema_version: PDF_INDEX_SCHEMA_VERSION,
        parser: PDF_INDEX_PARSER.to_owned(),
        parser_version: PDF_INDEX_PARSER_VERSION.to_owned(),
        config_hash: config_hash(),
        source_id: source_id.to_owned(),
        pdf_sha1: pdf_sha1.to_owned(),
        page_count,
        width: first_page_size.0,
        height: first_page_size.1,
        created_at: utc_now_iso8601(),
    };
    let payload = serde_json::to_string_pretty(&manifest)
        .map_err(|_| PdfError::new("PDF 索引清单序列化失败", PdfErrorCategory::Io))?;
    write_private_file(
        &staging.join("manifest.json"),
        format!("{payload}\n").as_bytes(),
    )?;
    Ok(manifest)
}

fn build_page_index(
    document: &PdfDocument,
    page_index: usize,
    staging: &Path,
) -> Result<(PdfPageIndex, String), PdfError> {
    let fallback_media = [0.0, 0.0, DEFAULT_PAGE_WIDTH, DEFAULT_PAGE_HEIGHT];
    let media_box = document
        .get_page_media_box(page_index)
        .ok()
        .map(|value| normalized_pdf_box(value, fallback_media))
        .unwrap_or(fallback_media);
    let visible_box = document
        .get_page_visible_box(page_index)
        .ok()
        .map(|value| normalized_pdf_box(value, media_box))
        .unwrap_or(media_box);
    let rotation = document
        .get_page_rotation(page_index)
        .map(normalize_rotation)
        .unwrap_or(0);
    let width = round4((visible_box[2] - visible_box[0]).max(0.0));
    let height = round4((visible_box[3] - visible_box[1]).max(0.0));

    let raw_spans = document
        .extract_spans_with_reading_order(page_index, ReadingOrder::ColumnAware)
        .unwrap_or_default();
    let mut spans = Vec::new();
    for span in raw_spans {
        let text = span.text.trim().to_owned();
        if text.is_empty() {
            continue;
        }
        let bbox = span_bbox_page_v1(&span, media_box, visible_box);
        if bbox[2] <= bbox[0] && bbox[3] <= bbox[1] {
            continue;
        }
        let reading_order = spans.len();
        spans.push(PdfTextSpan {
            id: format!("p{page_index}-t{reading_order}"),
            text,
            bbox,
            font_name: span.font_name,
            font_size: round4(span.font_size as f64),
            rotation_degrees: round4(span.rotation_degrees as f64),
            reading_order,
        });
    }

    let mut pending_images = Vec::new();
    for (source_order, image) in document
        .extract_images(page_index)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        let Ok(png) = image.to_png_bytes() else {
            continue;
        };
        if png.is_empty() {
            continue;
        }
        let image_id = sha1_hex(&png);
        let relative_path = format!("images/{image_id}.png");
        let target = staging.join(&relative_path);
        if !target.exists() {
            write_private_file(&target, &png)?;
        }
        let bbox = image
            .bbox()
            .map(|rect| image_bbox_page_v1(rect, visible_box))
            .filter(|bbox| bbox[2] > bbox[0] && bbox[3] > bbox[1]);
        pending_images.push(PendingImage {
            image_id,
            path: relative_path,
            bbox,
            width: image.width(),
            height: image.height(),
            source_order,
        });
    }
    pending_images.sort_by(|left, right| match (left.bbox, right.bbox) {
        (Some(left_bbox), Some(right_bbox)) => left_bbox[1]
            .total_cmp(&right_bbox[1])
            .then(left_bbox[0].total_cmp(&right_bbox[0]))
            .then(left.source_order.cmp(&right.source_order)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => left.source_order.cmp(&right.source_order),
    });
    let mut images = pending_images
        .into_iter()
        .enumerate()
        .map(|(index, image)| PdfImageRef {
            id: format!("p{page_index}-i{index}"),
            image_id: image.image_id,
            path: image.path,
            bbox: image.bbox,
            width: image.width,
            height: image.height,
            reading_order: 0,
        })
        .collect::<Vec<_>>();

    let markdown = document
        .to_markdown(page_index, &ConversionOptions::default())
        .unwrap_or_else(|_| {
            spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        });
    let markdown_file = markdown_relative(page_index);
    let reading_order = interleave_reading_order(&mut spans, &mut images);

    Ok((
        PdfPageIndex {
            page_index,
            width,
            height,
            rotation,
            visible_box,
            media_box,
            spans,
            images,
            reading_order,
            markdown_file,
        },
        markdown,
    ))
}

struct PendingImage {
    image_id: String,
    path: String,
    bbox: Option<[f64; 4]>,
    width: u32,
    height: u32,
    source_order: usize,
}

fn interleave_reading_order(spans: &mut [PdfTextSpan], images: &mut [PdfImageRef]) -> Vec<String> {
    let mut images_by_gap = vec![Vec::new(); spans.len() + 1];
    for (image_index, image) in images.iter().enumerate() {
        let gap = image_insertion_gap(spans, image.bbox);
        images_by_gap[gap].push(image_index);
    }
    let mut ordered = Vec::with_capacity(spans.len() + images.len());
    let mut reading_order = 0usize;
    for (gap, image_indexes) in images_by_gap.into_iter().enumerate() {
        for image_index in image_indexes {
            images[image_index].reading_order = reading_order;
            ordered.push(images[image_index].id.clone());
            reading_order += 1;
        }
        if let Some(span) = spans.get_mut(gap) {
            span.reading_order = reading_order;
            ordered.push(span.id.clone());
            reading_order += 1;
        }
    }
    ordered
}

fn image_insertion_gap(spans: &[PdfTextSpan], bbox: Option<[f64; 4]>) -> usize {
    let Some(bbox) = bbox else {
        return spans.len();
    };
    let image_center_y = rect_center_y(bbox);
    let mut candidates = spans
        .iter()
        .enumerate()
        .filter(|(_, span)| horizontal_overlap(span.bbox, bbox) > 0.5)
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        candidates = spans.iter().enumerate().collect();
    }
    if let Some((index, _)) = candidates
        .iter()
        .find(|(_, span)| rect_center_y(span.bbox) >= image_center_y)
    {
        return *index;
    }
    candidates
        .last()
        .map(|(index, _)| index + 1)
        .unwrap_or(spans.len())
}

fn rect_center_y(rect: [f64; 4]) -> f64 {
    (rect[1] + rect[3]) / 2.0
}

fn horizontal_overlap(left: [f64; 4], right: [f64; 4]) -> f64 {
    (left[2].min(right[2]) - left[0].max(right[0])).max(0.0)
}

fn span_bbox_page_v1(span: &TextSpan, media_box: [f64; 4], visible_box: [f64; 4]) -> [f64; 4] {
    let x0 = span.bbox.x as f64;
    let y0 = span.bbox.y as f64;
    let x1 = x0 + span.bbox.width as f64;
    let y1 = y0 + span.bbox.height as f64;
    let rect = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    let rotation = span.page_rotation_applied.rem_euclid(360);
    let raw_rect = if rotation == 0 {
        rect
    } else {
        unrotate_displayed_rect(rect, rotation, media_box)
    };
    pdf_rect_to_page_v1(raw_rect, visible_box)
}

fn unrotate_displayed_rect(rect: [f64; 4], rotation: i32, media_box: [f64; 4]) -> [f64; 4] {
    let width = (media_box[2] - media_box[0]).max(0.0);
    let height = (media_box[3] - media_box[1]).max(0.0);
    let llx = media_box[0];
    let lly = media_box[1];
    let dx0 = rect[0] - llx;
    let dy0 = rect[1] - lly;
    let dx1 = rect[2] - llx;
    let dy1 = rect[3] - lly;
    let (rx0, ry0, rx1, ry1) = match rotation {
        90 => (width - dy1, dx0, width - dy0, dx1),
        180 => (width - dx1, height - dy1, width - dx0, height - dy0),
        270 => (dy0, height - dx1, dy1, height - dx0),
        _ => (dx0, dy0, dx1, dy1),
    };
    [
        llx + rx0.min(rx1),
        lly + ry0.min(ry1),
        llx + rx0.max(rx1),
        lly + ry0.max(ry1),
    ]
}

fn image_bbox_page_v1(rect: &pdf_oxide::geometry::Rect, visible_box: [f64; 4]) -> [f64; 4] {
    let x0 = rect.x as f64;
    let y0 = rect.y as f64;
    pdf_rect_to_page_v1(
        [x0, y0, x0 + rect.width as f64, y0 + rect.height as f64],
        visible_box,
    )
}

fn normalized_pdf_box(value: (f32, f32, f32, f32), fallback: [f64; 4]) -> [f64; 4] {
    let values = [
        value.0 as f64,
        value.1 as f64,
        value.2 as f64,
        value.3 as f64,
    ];
    if !values.iter().all(|value| value.is_finite()) {
        return fallback;
    }
    let x0 = values[0].min(values[2]);
    let x1 = values[0].max(values[2]);
    let y0 = values[1].min(values[3]);
    let y1 = values[1].max(values[3]);
    if x1 <= x0 || y1 <= y0 {
        return fallback;
    }
    [round4(x0), round4(y0), round4(x1), round4(y1)]
}

fn normalize_rotation(value: i32) -> i32 {
    let normalized = value.rem_euclid(360);
    if normalized % 90 == 0 { normalized } else { 0 }
}

fn read_manifest_at(cache_dir: &Path) -> Result<PdfIndexManifest, PdfError> {
    let path = cache_dir.join("manifest.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PdfError::new("PDF 索引不存在", PdfErrorCategory::NotFound));
        }
        Err(_) => return Err(PdfError::new("PDF 索引清单读取失败", PdfErrorCategory::Io)),
    };
    let manifest: PdfIndexManifest = serde_json::from_str(&text)
        .map_err(|_| PdfError::new("PDF 索引清单损坏", PdfErrorCategory::Parse))?;
    if manifest.parser.trim().is_empty()
        || manifest.parser_version.trim().is_empty()
        || manifest.config_hash.trim().is_empty()
        || manifest.created_at.trim().is_empty()
        || manifest.page_count > MAX_INDEXED_PAGES
        || !manifest.width.is_finite()
        || !manifest.height.is_finite()
        || manifest.width < 0.0
        || manifest.height < 0.0
    {
        return Err(PdfError::new("PDF 索引清单损坏", PdfErrorCategory::Parse));
    }
    Ok(manifest)
}

fn manifest_matches(manifest: &PdfIndexManifest, source_id: &str, pdf_sha1: &str) -> bool {
    manifest.schema_version == PDF_INDEX_SCHEMA_VERSION
        && manifest.parser == PDF_INDEX_PARSER
        && manifest.parser_version == PDF_INDEX_PARSER_VERSION
        && manifest.config_hash == config_hash()
        && manifest.source_id == source_id
        && manifest.pdf_sha1 == pdf_sha1
}

fn index_files_complete(cache_dir: &Path, manifest: &PdfIndexManifest) -> bool {
    (0..manifest.page_count).all(|page_index| {
        cache_dir.join(page_json_relative(page_index)).is_file()
            && cache_dir.join(markdown_relative(page_index)).is_file()
    })
}

fn read_page_at(cache_dir: &Path, page_index: usize) -> Result<PdfPageDocument, PdfError> {
    let page_path = cache_dir.join(page_json_relative(page_index));
    let page_text = match fs::read_to_string(&page_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PdfError::new("PDF 页索引缺失", PdfErrorCategory::NotFound));
        }
        Err(_) => return Err(PdfError::new("PDF 页索引读取失败", PdfErrorCategory::Io)),
    };
    let page: PdfPageIndex = serde_json::from_str(&page_text)
        .map_err(|_| PdfError::new("PDF 页索引损坏", PdfErrorCategory::Parse))?;
    if page.page_index != page_index {
        return Err(PdfError::new("PDF 页索引不匹配", PdfErrorCategory::Parse));
    }
    let markdown_path = safe_cache_relative(cache_dir, &page.markdown_file)?;
    let markdown = match fs::read_to_string(&markdown_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PdfError::new(
                "PDF 页 Markdown 缺失",
                PdfErrorCategory::NotFound,
            ));
        }
        Err(_) => {
            return Err(PdfError::new(
                "PDF 页 Markdown 读取失败",
                PdfErrorCategory::Io,
            ));
        }
    };
    Ok(PdfPageDocument { page, markdown })
}

fn match_passage_in_page(
    document: &PdfPageDocument,
    quote: &str,
    element_id: Option<&str>,
) -> Option<PdfPassageMatch> {
    let page = &document.page;
    if !quote.trim().is_empty()
        && let Some(matched) = match_quote_in_page(page, quote)
    {
        return Some(matched);
    }
    if let Some(element_id) = element_id {
        if let Some(span) = page.spans.iter().find(|span| span.id == element_id) {
            return Some(passage_from_spans(page.page_index, &[span]));
        }
        if let Some(image) = page.images.iter().find(|image| image.id == element_id)
            && let Some(bbox) = image.bbox
        {
            return Some(PdfPassageMatch {
                page_index: page.page_index,
                element_id: image.id.clone(),
                bbox,
                quads: vec![page_v1_quad(bbox)],
                quote: if quote.trim().is_empty() {
                    image.id.clone()
                } else {
                    quote.trim().to_owned()
                },
            });
        }
    }
    None
}

fn match_quote_in_page(page: &PdfPageIndex, quote: &str) -> Option<PdfPassageMatch> {
    let needle = normalize_quote_chars(quote);
    if needle.is_empty() {
        return None;
    }
    let mut haystack = Vec::new();
    let mut mapping = Vec::new();
    for (index, span) in page.spans.iter().enumerate() {
        let normalized = normalize_quote_chars(&span.text);
        if normalized.is_empty() {
            continue;
        }
        if !haystack.is_empty() {
            haystack.push(' ');
            mapping.push(index);
        }
        for character in normalized {
            haystack.push(character);
            mapping.push(index);
        }
    }
    let position = find_subsequence(&haystack, &needle)?;
    let mut matched_indices = BTreeSet::new();
    for index in &mapping[position..position + needle.len()] {
        matched_indices.insert(*index);
    }
    let matched_spans = matched_indices
        .iter()
        .filter_map(|index| page.spans.get(*index))
        .collect::<Vec<_>>();
    if matched_spans.is_empty() {
        return None;
    }
    let bbox = union_bboxes(matched_spans.iter().map(|span| span.bbox))?;
    let quads = matched_spans
        .iter()
        .map(|span| page_v1_quad(span.bbox))
        .collect();
    let quote = passage_quote(&matched_spans);
    Some(PdfPassageMatch {
        page_index: page.page_index,
        element_id: matched_spans[0].id.clone(),
        bbox,
        quads,
        quote,
    })
}

fn passage_from_spans(page_index: usize, spans: &[&PdfTextSpan]) -> PdfPassageMatch {
    let bbox = union_bboxes(spans.iter().map(|span| span.bbox)).unwrap_or([0.0; 4]);
    PdfPassageMatch {
        page_index,
        element_id: spans
            .first()
            .map(|span| span.id.clone())
            .unwrap_or_default(),
        bbox,
        quads: spans.iter().map(|span| page_v1_quad(span.bbox)).collect(),
        quote: passage_quote(spans),
    }
}

fn passage_quote(spans: &[&PdfTextSpan]) -> String {
    let mut quote = String::new();
    let mut previous_bbox = None;
    for span in spans {
        let text = span.text.trim();
        if text.is_empty() {
            continue;
        }
        if !quote.is_empty() {
            if previous_bbox.is_some_and(|bbox| spans_share_line(bbox, span.bbox)) {
                quote.push(' ');
            } else {
                quote.push('\n');
            }
        }
        quote.push_str(text);
        previous_bbox = Some(span.bbox);
    }
    quote
}

fn spans_share_line(left: [f64; 4], right: [f64; 4]) -> bool {
    let left_top = left[1].min(left[3]);
    let left_bottom = left[1].max(left[3]);
    let right_top = right[1].min(right[3]);
    let right_bottom = right[1].max(right[3]);
    let min_height = (left_bottom - left_top)
        .min(right_bottom - right_top)
        .max(0.0);
    if min_height <= 0.0 {
        return false;
    }
    let overlap = (left_bottom.min(right_bottom) - left_top.max(right_top)).max(0.0);
    overlap / min_height >= 0.5
}

fn union_bboxes(mut bboxes: impl Iterator<Item = [f64; 4]>) -> Option<[f64; 4]> {
    let first = bboxes.next()?;
    let mut union = [first[0], first[1], first[2], first[3]];
    for bbox in bboxes {
        union[0] = union[0].min(bbox[0]);
        union[1] = union[1].min(bbox[1]);
        union[2] = union[2].max(bbox[2]);
        union[3] = union[3].max(bbox[3]);
    }
    Some(union)
}

fn normalize_region_rect(rect: [f64; 4], page_width: f64, page_height: f64) -> [f64; 4] {
    let x0 = rect[0].min(rect[2]).clamp(0.0, page_width.max(0.0));
    let x1 = rect[0].max(rect[2]).clamp(0.0, page_width.max(0.0));
    let y0 = rect[1].min(rect[3]).clamp(0.0, page_height.max(0.0));
    let y1 = rect[1].max(rect[3]).clamp(0.0, page_height.max(0.0));
    [x0, y0, x1, y1]
}

fn rects_overlap(left: [f64; 4], right: [f64; 4]) -> bool {
    let left_x0 = left[0].min(left[2]);
    let left_x1 = left[0].max(left[2]);
    let left_y0 = left[1].min(left[3]);
    let left_y1 = left[1].max(left[3]);
    let right_x0 = right[0].min(right[2]);
    let right_x1 = right[0].max(right[2]);
    let right_y0 = right[1].min(right[3]);
    let right_y1 = right[1].max(right[3]);
    left_x1 > right_x0 && left_x0 < right_x1 && left_y1 > right_y0 && left_y0 < right_y1
}

fn expand_rect(rect: [f64; 4], padding: f64, page_width: f64, page_height: f64) -> [f64; 4] {
    [
        (rect[0] - padding).clamp(0.0, page_width),
        (rect[1] - padding).clamp(0.0, page_height),
        (rect[2] + padding).clamp(0.0, page_width),
        (rect[3] + padding).clamp(0.0, page_height),
    ]
}

fn nearest_span_index(spans: &[PdfTextSpan], rect: [f64; 4]) -> Option<usize> {
    let target_x = (rect[0] + rect[2]) / 2.0;
    let target_y = (rect[1] + rect[3]) / 2.0;
    spans
        .iter()
        .enumerate()
        .min_by(|(_, left), (_, right)| {
            let left_x = (left.bbox[0] + left.bbox[2]) / 2.0;
            let left_y = (left.bbox[1] + left.bbox[3]) / 2.0;
            let right_x = (right.bbox[0] + right.bbox[2]) / 2.0;
            let right_y = (right.bbox[1] + right.bbox[3]) / 2.0;
            let left_distance = (left_x - target_x).powi(2) + (left_y - target_y).powi(2);
            let right_distance = (right_x - target_x).powi(2) + (right_y - target_y).powi(2);
            left_distance
                .total_cmp(&right_distance)
                .then(left.reading_order.cmp(&right.reading_order))
        })
        .map(|(index, _)| index)
}

fn looks_like_caption(text: &str) -> bool {
    let normalized = text.trim_start().to_lowercase();
    [
        "fig.",
        "fig ",
        "figure",
        "table",
        "tab.",
        "scheme",
        "chart",
        "supplementary",
        "图",
        "表",
    ]
    .iter()
    .any(|prefix| normalized.starts_with(prefix))
}

fn normalize_search_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn normalize_quote_chars(text: &str) -> Vec<char> {
    let mut characters = Vec::new();
    let mut pending_space = false;
    for character in text.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            if pending_space && !characters.is_empty() {
                characters.push(' ');
            }
            pending_space = false;
            characters.push(character);
        } else {
            pending_space = true;
        }
    }
    characters
}

fn find_subsequence(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn snippet_around_terms(text: &str, terms: &[String]) -> String {
    let original = text.chars().collect::<Vec<_>>();
    let lowered = text
        .chars()
        .map(|character| character.to_lowercase().next().unwrap_or(character))
        .collect::<Vec<_>>();
    let position = terms.iter().find_map(|term| {
        let needle = term
            .chars()
            .map(|character| character.to_lowercase().next().unwrap_or(character))
            .collect::<Vec<_>>();
        find_subsequence(&lowered, &needle)
    });
    let start = position.map_or(0, |position| position.saturating_sub(80));
    let end = (start + 320).min(original.len());
    original[start..end]
        .iter()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sha1_pdf_file(path: &Path) -> Result<String, PdfError> {
    let metadata = fs::metadata(path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            PdfError::new("本地 PDF 不存在", PdfErrorCategory::NotFound)
        } else {
            PdfError::new("PDF 文件无法读取", PdfErrorCategory::Io)
        }
    })?;
    if !metadata.is_file() {
        return Err(PdfError::new("本地 PDF 不存在", PdfErrorCategory::NotFound));
    }
    let mut file = fs::File::open(path)
        .map_err(|_| PdfError::new("PDF 文件无法读取", PdfErrorCategory::Io))?;
    let mut hasher = Sha1::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut first_chunk = true;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| PdfError::new("PDF 文件无法读取", PdfErrorCategory::Io))?;
        if read == 0 {
            break;
        }
        if first_chunk {
            if !crate::validate_pdf_header(&buffer[..read]) {
                return Err(PdfError::new("PDF 文件无效", PdfErrorCategory::Content));
            }
            first_chunk = false;
        }
        hasher.update(&buffer[..read]);
    }
    if first_chunk {
        return Err(PdfError::new("PDF 文件无效", PdfErrorCategory::Content));
    }
    Ok(hex_digest(&hasher.finalize()))
}

fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    hex_digest(&hasher.finalize())
}

fn hex_digest(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn config_hash() -> String {
    sha1_hex(PDF_INDEX_CONFIG.as_bytes())
}

fn safe_source_id(source_id: &str) -> String {
    let mut sanitized = String::new();
    for character in source_id.trim().chars() {
        if character.is_ascii_alphanumeric() {
            sanitized.push(character.to_ascii_lowercase());
        } else if matches!(character, '-' | '_') {
            sanitized.push(character);
        } else {
            sanitized.push('-');
        }
    }
    while sanitized.contains("--") {
        sanitized = sanitized.replace("--", "-");
    }
    let sanitized = sanitized
        .trim_matches(|character| character == '-' || character == '_' || character == '.')
        .to_owned();
    let base = if sanitized.is_empty() {
        "source".to_owned()
    } else {
        sanitized.chars().take(64).collect()
    };
    let unchanged = base == source_id;
    if unchanged {
        base
    } else {
        format!("{base}-{}", &sha1_hex(source_id.as_bytes())[..12])
    }
}

fn normalize_pdf_sha1(pdf_sha1: &str) -> Result<String, PdfError> {
    if pdf_sha1.len() != 40 || !pdf_sha1.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(PdfError::new("非法的 PDF 哈希", PdfErrorCategory::Path));
    }
    Ok(pdf_sha1.to_ascii_lowercase())
}

fn page_json_relative(page_index: usize) -> String {
    format!("pages/page-{:04}.json", page_index + 1)
}

fn markdown_relative(page_index: usize) -> String {
    format!("markdown/page-{:04}.md", page_index + 1)
}

fn safe_cache_relative(root: &Path, relative: &str) -> Result<PathBuf, PdfError> {
    let path = Path::new(relative);
    if relative.trim().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(PdfError::new("PDF 索引路径无效", PdfErrorCategory::Path));
    }
    Ok(root.join(path))
}

fn ensure_private_directory(path: &Path) -> Result<(), PdfError> {
    fs::create_dir_all(path)
        .map_err(|_| PdfError::new("PDF 索引目录创建失败", PdfErrorCategory::Io))?;
    let _ = set_private_directory_permissions(path);
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), PdfError> {
    fs::write(path, bytes)
        .map_err(|_| PdfError::new("PDF 索引文件写入失败", PdfErrorCategory::Io))?;
    let _ = set_private_file_permissions(path);
    Ok(())
}

fn remove_path(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            fs::remove_dir_all(path)
        }
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn utc_now_iso8601() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds_of_day / 3_600,
        (seconds_of_day % 3_600) / 60,
        seconds_of_day % 60
    )
}
