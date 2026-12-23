//! Detached PDF reader window creation.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::validation::clean_paper_id;

const MAX_TITLE_CHARS: usize = 120;
const DEFAULT_WINDOW_TITLE: &str = "PDF 阅读";
const MAX_PDF_PAGE: u32 = 100_000;
const MIN_PDF_ZOOM_PERCENT: u32 = 25;
const MAX_PDF_ZOOM_PERCENT: u32 = 800;
const MAX_ANNOTATION_ID_CHARS: usize = 120;
const PDF_WINDOW_WIDTH: f64 = 1120.0;
const PDF_WINDOW_HEIGHT: f64 = 820.0;
const PDF_WINDOW_MIN_WIDTH: f64 = 640.0;
const PDF_WINDOW_MIN_HEIGHT: f64 = 480.0;

pub const PDF_RESTORE_EVENT: &str = "pdf-restore-to-main";

static PDF_WINDOW_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfWindowView {
    pub page: Option<u32>,
    pub zoom_percent: Option<u32>,
    pub fit_width: Option<bool>,
    pub notes_open: Option<bool>,
    pub annotation_id: Option<String>,
    pub anchor_x: Option<f64>,
    pub anchor_y: Option<f64>,
    pub attachment_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfRestorePayload {
    pub paper_id: String,
    pub view: PdfWindowView,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfWindowResponse {
    pub ok: bool,
    pub label: String,
}

pub fn pdf_window_label(paper_id: &str) -> String {
    let digest = Sha1::digest(paper_id.as_bytes());
    let short: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let seq = PDF_WINDOW_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("pdf-{short}-{seq}")
}

fn clean_window_subject(title: Option<&str>) -> Option<String> {
    let cleaned: String = title
        .unwrap_or_default()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    Some(collapsed.chars().take(MAX_TITLE_CHARS).collect())
}

pub fn clean_pdf_window_title(title: Option<&str>) -> String {
    match clean_window_subject(title) {
        Some(subject) => format!("{subject} · PDF"),
        None => DEFAULT_WINDOW_TITLE.to_owned(),
    }
}

fn valid_annotation_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_ANNOTATION_ID_CHARS
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

pub fn build_pdf_window_route(paper_id: &str, view: &PdfWindowView, title: Option<&str>) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("pdf", paper_id);
    if let Some(subject) = clean_window_subject(title) {
        query.append_pair("pdfTitle", &subject);
    }
    if let Some(page) = view.page.filter(|page| (1..=MAX_PDF_PAGE).contains(page)) {
        query.append_pair("pdfPage", &page.to_string());
    }
    if view.fit_width == Some(true) {
        query.append_pair("pdfFit", "1");
    } else if let Some(zoom) = view
        .zoom_percent
        .filter(|zoom| (MIN_PDF_ZOOM_PERCENT..=MAX_PDF_ZOOM_PERCENT).contains(zoom))
    {
        query.append_pair("pdfZoom", &zoom.to_string());
    }
    if let Some(notes_open) = view.notes_open {
        query.append_pair("pdfNotes", if notes_open { "1" } else { "0" });
    }
    if let Some(annotation_id) = view
        .annotation_id
        .as_deref()
        .filter(|id| valid_annotation_id(id))
    {
        query.append_pair("pdfAnnotation", annotation_id.trim());
    }
    if let Some(attachment_id) = view
        .attachment_id
        .as_deref()
        .filter(|id| valid_annotation_id(id))
    {
        query.append_pair("pdfAttachment", attachment_id.trim());
    }
    if let (Some(anchor_x), Some(anchor_y)) =
        (valid_anchor(view.anchor_x), valid_anchor(view.anchor_y))
    {
        query.append_pair("pdfAnchorX", &format!("{anchor_x:.6}"));
        query.append_pair("pdfAnchorY", &format!("{anchor_y:.6}"));
    }
    format!("index.html#/pdf-window?{}", query.finish())
}

fn valid_anchor(value: Option<f64>) -> Option<f64> {
    value.filter(|fraction| fraction.is_finite() && (0.0..=1.0).contains(fraction))
}

fn validate_window_paper_id(paper_id: &str) -> Result<(), String> {
    let length = paper_id.chars().count();
    if length == 0 || length > 120 {
        return Err("论文 ID 长度无效，无法分离窗口".to_owned());
    }
    if !paper_id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err("论文 ID 包含不支持分离窗口的字符".to_owned());
    }
    Ok(())
}

fn build_window(app: &AppHandle, label: &str, route: &str, title: &str) -> Result<(), String> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(route.into()))
        .title(title)
        .inner_size(PDF_WINDOW_WIDTH, PDF_WINDOW_HEIGHT)
        .min_inner_size(PDF_WINDOW_MIN_WIDTH, PDF_WINDOW_MIN_HEIGHT)
        .resizable(true)
        .decorations(false)
        .shadow(false)
        .center()
        .focused(true)
        .devtools(cfg!(debug_assertions))
        .build()
        .map(|_| ())
        .map_err(|error| format!("无法创建 PDF 独立窗口：{error}"))
}

#[tauri::command]
pub async fn restore_pdf_window(
    app: AppHandle,
    paper_id: String,
    view: Option<PdfWindowView>,
) -> Result<(), String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let Some(main) = app.get_webview_window("main") else {
        return Err("主窗口不存在，无法还原 PDF".to_owned());
    };
    app.emit_to(
        "main",
        PDF_RESTORE_EVENT,
        PdfRestorePayload {
            paper_id,
            view: view.unwrap_or_default(),
        },
    )
    .map_err(|error| format!("无法还原 PDF 到主窗口：{error}"))?;
    let _ = main.unminimize();
    let _ = main.show();
    let _ = main.set_focus();
    Ok(())
}

#[tauri::command]
pub async fn open_pdf_window(
    app: AppHandle,
    paper_id: String,
    title: Option<String>,
    view: Option<PdfWindowView>,
) -> Result<PdfWindowResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    validate_window_paper_id(&paper_id)?;
    let view = view.unwrap_or_default();
    let label = pdf_window_label(&paper_id);
    let route = build_pdf_window_route(&paper_id, &view, title.as_deref());
    let title = clean_pdf_window_title(title.as_deref());
    build_window(&app, &label, &route, &title)?;
    Ok(PdfWindowResponse { ok: true, label })
}
