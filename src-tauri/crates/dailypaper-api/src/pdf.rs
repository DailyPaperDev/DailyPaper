use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use dailypaper_pdf::{DownloadResponse, FavoritePdfResponse, PdfService};
use dailypaper_storage::PdfAnnotation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::validation::{clean_annotation_id, clean_paper_id};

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

fn pdf_index_in_flight() -> &'static Mutex<HashSet<(PathBuf, String)>> {
    static IN_FLIGHT: OnceLock<Mutex<HashSet<(PathBuf, String)>>> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

struct PdfIndexInFlightGuard {
    key: (PathBuf, String),
}

impl Drop for PdfIndexInFlightGuard {
    fn drop(&mut self) {
        let mut in_flight = pdf_index_in_flight()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        in_flight.remove(&self.key);
    }
}

fn claim_pdf_index(service: &PdfService, kind: &str, id: &str) -> Option<PdfIndexInFlightGuard> {
    let key = (service.index_dir(), format!("{kind}:{id}"));
    let mut in_flight = pdf_index_in_flight()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    in_flight
        .insert(key.clone())
        .then_some(PdfIndexInFlightGuard { key })
}

pub(crate) fn spawn_pdf_index_for_paper(service: &Arc<PdfService>, paper_id: String) {
    let paper_id = paper_id.trim().to_owned();
    if paper_id.is_empty() {
        return;
    }
    let Some(guard) = claim_pdf_index(service, "paper", &paper_id) else {
        return;
    };
    let service = Arc::clone(service);
    tokio::spawn(async move {
        let _guard = guard;
        if let Err(error) = service.ensure_index_for_paper(&paper_id).await {
            eprintln!("PDF index build failed for paper {paper_id}: {error}");
        }
    });
}

pub(crate) fn spawn_pdf_index_for_attachment(service: &Arc<PdfService>, attachment_id: String) {
    let attachment_id = attachment_id.trim().to_owned();
    if attachment_id.is_empty() {
        return;
    }
    let Some(guard) = claim_pdf_index(service, "attachment", &attachment_id) else {
        return;
    };
    let service = Arc::clone(service);
    tokio::spawn(async move {
        let _guard = guard;
        if let Err(error) = service.ensure_index_for_attachment(&attachment_id).await {
            eprintln!("PDF index build failed for attachment {attachment_id}: {error}");
        }
    });
}

pub(crate) fn spawn_pdf_index_for_attachment_detached(service: &PdfService, attachment_id: String) {
    let service = Arc::new(
        PdfService::new_with_policy(
            service.storage().clone(),
            service.pdf_dir(),
            service.enforces_url_policy(),
        )
        .with_page_discovery(service.page_discovery_enabled())
        .with_index_dir(service.index_dir()),
    );
    spawn_pdf_index_for_attachment(&service, attachment_id);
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
    let response = service
        .download_paper_pdf(&paper_id, url.as_deref())
        .await
        .map_err(|error| error.to_string())?;
    if !response.cached && response.local_pdf.is_some() {
        spawn_pdf_index_for_paper(service.inner(), paper_id);
    }
    Ok(response)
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
    spawn_pdf_index_for_paper(service.inner(), paper_id);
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
    attachment_id: Option<String>,
) -> Result<PdfAnnotationsResponse, String> {
    list_annotations_with_service(service.inner().as_ref(), paper_id, attachment_id).await
}

#[doc(hidden)]
pub async fn list_annotations_with_service(
    service: &PdfService,
    paper_id: String,
    attachment_id: Option<String>,
) -> Result<PdfAnnotationsResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let attachment_id = attachment_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let annotations = service
        .storage()
        .list_annotations_filtered(&paper_id, None, false)
        .await
        .map_err(|error| error.to_string())?;
    let annotations = match attachment_id.as_deref() {
        Some(target) => annotations
            .into_iter()
            .filter(|annotation| {
                annotation
                    .attachment_id
                    .as_deref()
                    .is_none_or(|existing| existing == target)
            })
            .collect(),
        None => annotations,
    };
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
    create_annotation_with_service(service.inner().as_ref(), paper_id, payload).await
}

#[doc(hidden)]
pub async fn create_annotation_with_service(
    service: &PdfService,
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
            "attachmentId",
        ],
        "标注",
    )?;
    if service.verified_local_pdf_path(&paper_id).await.is_err() {
        crate::library::verify_library_pdf_available(service, &paper_id).await?;
    }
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
