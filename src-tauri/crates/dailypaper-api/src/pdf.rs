use std::collections::BTreeMap;
use std::sync::Arc;

use dailypaper_pdf::{DownloadResponse, FavoritePdfResponse, PdfService};
use dailypaper_storage::{LocalPdfRecord, PdfAnnotation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::validation::{clean_annotation_id, clean_paper_id};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalPdfsResponse {
    pub ok: bool,
    pub local_pdfs: BTreeMap<String, LocalPdfRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfSettingsResponse {
    pub ok: bool,
    pub auto_download: bool,
    pub dir: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfAnnotationsResponse {
    pub ok: bool,
    pub paper_id: String,
    pub annotations: Vec<PdfAnnotation>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfAnnotationMutationResponse {
    pub ok: bool,
    pub annotation: PdfAnnotation,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfAnnotationDeleteResponse {
    pub ok: bool,
    pub annotation_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfMetadataResponse {
    pub ok: bool,
    pub paper_id: String,
    pub file_name: String,
    pub source_url: String,
    pub downloaded_at: String,
    pub file_size: u64,
    pub page_count: usize,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub modification_date: Option<String>,
}

fn ensure_allowed_keys(payload: &Value, allowed: &[&str], label: &str) -> Result<(), String> {
    let Some(object) = payload.as_object() else {
        return Ok(());
    };
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("不支持的{label}字段：{key}"));
        }
    }
    Ok(())
}

async fn settings_response(service: &PdfService) -> Result<PdfSettingsResponse, String> {
    let auto_download = service
        .storage()
        .pdf_auto_download_enabled()
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfSettingsResponse {
        ok: true,
        auto_download,
        dir: service.pdf_dir().to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub async fn get_pdf_settings(
    service: State<'_, Arc<PdfService>>,
) -> Result<PdfSettingsResponse, String> {
    settings_response(&service).await
}

#[tauri::command]
pub async fn save_pdf_settings(
    service: State<'_, Arc<PdfService>>,
    auto_download: bool,
) -> Result<PdfSettingsResponse, String> {
    service
        .storage()
        .set_pdf_auto_download(auto_download)
        .await
        .map_err(|error| error.to_string())?;
    settings_response(&service).await
}

#[tauri::command]
pub async fn download_paper_pdf(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    url: Option<String>,
) -> Result<DownloadResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    service
        .download_paper_pdf(&paper_id, url.as_deref())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn find_favorite_pdf(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<FavoritePdfResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    service
        .retry_favorite_pdf(&paper_id)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn read_local_pdf(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<tauri::ipc::Response, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let bytes = service
        .read_local_pdf(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn get_pdf_metadata(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<PdfMetadataResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let (record, metadata) = service
        .pdf_file_metadata(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfMetadataResponse {
        ok: true,
        paper_id,
        file_name: record.file_name,
        source_url: record.source_url,
        downloaded_at: record.downloaded_at,
        file_size: metadata.file_size,
        page_count: metadata.page_count,
        title: metadata.title,
        author: metadata.author,
        subject: metadata.subject,
        keywords: metadata.keywords,
        creator: metadata.creator,
        producer: metadata.producer,
        creation_date: metadata.creation_date,
        modification_date: metadata.modification_date,
    })
}

#[tauri::command]
pub async fn list_annotations(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
) -> Result<PdfAnnotationsResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let annotations = service
        .storage()
        .list_annotations(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfAnnotationsResponse {
        ok: true,
        paper_id,
        annotations,
    })
}

#[tauri::command]
pub async fn create_annotation(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    payload: Value,
) -> Result<PdfAnnotationMutationResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    ensure_allowed_keys(
        &payload,
        &[
            "pageIndex",
            "kind",
            "color",
            "quads",
            "pages",
            "quote",
            "prefix",
            "suffix",
            "note",
        ],
        "标注",
    )?;
    service
        .verified_local_pdf_path(&paper_id)
        .await
        .map_err(|error| error.to_string())?;
    let annotation = service
        .storage()
        .create_annotation(&paper_id, &payload)
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfAnnotationMutationResponse {
        ok: true,
        annotation,
    })
}

#[tauri::command]
pub async fn update_annotation(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    annotation_id: String,
    payload: Value,
) -> Result<PdfAnnotationMutationResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let annotation_id = clean_annotation_id(&annotation_id)?;
    ensure_allowed_keys(&payload, &["note", "color"], "标注更新")?;
    let annotation = service
        .storage()
        .update_annotation(&paper_id, &annotation_id, &payload)
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfAnnotationMutationResponse {
        ok: true,
        annotation,
    })
}

#[tauri::command]
pub async fn delete_annotation(
    service: State<'_, Arc<PdfService>>,
    paper_id: String,
    annotation_id: String,
) -> Result<PdfAnnotationDeleteResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let annotation_id = clean_annotation_id(&annotation_id)?;
    let deleted = service
        .storage()
        .delete_annotation(&paper_id, &annotation_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(PdfAnnotationDeleteResponse {
        ok: true,
        annotation_id: deleted,
    })
}

#[tauri::command]
pub async fn list_local_pdfs(
    service: State<'_, Arc<PdfService>>,
) -> Result<LocalPdfsResponse, String> {
    let local_pdfs = service
        .local_pdfs_state()
        .await
        .map_err(|error| error.to_string())?;
    Ok(LocalPdfsResponse {
        ok: true,
        local_pdfs,
    })
}
