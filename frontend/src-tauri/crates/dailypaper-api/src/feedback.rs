use dailypaper_storage::{
    FeedbackArchiveDeleteResult, FeedbackArchiveResult, FeedbackBulkResult, FeedbackClearResult,
    FeedbackRestoreResult, FeedbackSaveResult, RatingArchive, Storage,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackSaveResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackSaveResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackBulkResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackBulkResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackClearResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackClearResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackArchiveResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackArchiveResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackRestoreResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackRestoreResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackArchiveDeleteResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FeedbackArchiveDeleteResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackArchivesResponse {
    pub ok: bool,
    pub archives: Vec<RatingArchive>,
}

fn clean_paper_id(paper_id: &str) -> Result<String, String> {
    let cleaned = paper_id.trim();
    if cleaned.is_empty() {
        return Err("paperId 必须是非空字符串".to_owned());
    }
    Ok(cleaned.to_owned())
}

#[tauri::command]
pub async fn save_feedback(
    storage: State<'_, Storage>,
    paper_id: String,
    rating: Option<i64>,
) -> Result<FeedbackSaveResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let rating = match rating {
        Some(0) => None,
        other => other,
    };
    let result = storage
        .set_feedback(&paper_id, rating)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackSaveResponse { ok: true, result })
}

#[tauri::command]
pub async fn save_feedback_bulk(
    storage: State<'_, Storage>,
    ratings: Value,
    replace: Option<bool>,
) -> Result<FeedbackBulkResponse, String> {
    let result = storage
        .set_feedback_many(&ratings, replace.unwrap_or(true))
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackBulkResponse { ok: true, result })
}

#[tauri::command]
pub async fn reset_feedback(storage: State<'_, Storage>) -> Result<FeedbackClearResponse, String> {
    let result = storage
        .clear_feedback()
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackClearResponse { ok: true, result })
}

#[tauri::command]
pub async fn list_feedback_archives(
    storage: State<'_, Storage>,
) -> Result<FeedbackArchivesResponse, String> {
    let archives = storage
        .list_feedback_archives()
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackArchivesResponse { ok: true, archives })
}

#[tauri::command]
pub async fn archive_feedback(
    storage: State<'_, Storage>,
    label: Option<String>,
) -> Result<FeedbackArchiveResponse, String> {
    let result = storage
        .archive_feedback(label.as_deref(), true)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackArchiveResponse { ok: true, result })
}

#[tauri::command]
pub async fn restore_feedback_archive(
    storage: State<'_, Storage>,
    archive_id: String,
) -> Result<FeedbackRestoreResponse, String> {
    let result = storage
        .restore_feedback_archive(&archive_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackRestoreResponse { ok: true, result })
}

#[tauri::command]
pub async fn delete_feedback_archive(
    storage: State<'_, Storage>,
    archive_id: String,
) -> Result<FeedbackArchiveDeleteResponse, String> {
    let result = storage
        .delete_feedback_archive(&archive_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FeedbackArchiveDeleteResponse { ok: true, result })
}
