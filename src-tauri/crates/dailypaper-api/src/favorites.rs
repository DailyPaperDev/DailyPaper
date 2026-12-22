use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use dailypaper_pdf::PdfService;
use dailypaper_storage::{
    FavoriteNoteResult, FavoritePdfAttemptState, FavoriteRecord, FavoriteToggleResult,
    FavoritesPage, LocalPdfRecord, Storage,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::{
    favorite_pdf::{FavoritePdfJobs, start_favorite_pdf_job_if_needed},
    validation::clean_paper_id,
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteToggleResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FavoriteToggleResult,
    #[serde(default)]
    pub pdf_auto_started: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteNoteResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FavoriteNoteResult,
}

#[tauri::command]
pub async fn set_favorite(
    app: AppHandle,
    storage: State<'_, Storage>,
    service: State<'_, Arc<PdfService>>,
    jobs: State<'_, Arc<FavoritePdfJobs>>,
    paper_id: String,
    favorite: bool,
) -> Result<FavoriteToggleResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let result = storage
        .set_favorite(&paper_id, favorite)
        .await
        .map_err(|error| error.to_string())?;
    let mut pdf_auto_started = false;
    if favorite {
        match start_favorite_pdf_job_if_needed(app, service.inner(), jobs.inner(), &paper_id).await
        {
            Ok(started) => pdf_auto_started = started,
            Err(error) => eprintln!("failed to start favorite PDF auto job: {error}"),
        }
    } else {
        jobs.cancel(&paper_id);
    }
    Ok(FavoriteToggleResponse {
        ok: true,
        result,
        pdf_auto_started,
    })
}

#[tauri::command]
pub async fn save_favorite_note(
    storage: State<'_, Storage>,
    paper_id: String,
    note: String,
) -> Result<FavoriteNoteResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let result = storage
        .set_favorite_note(&paper_id, &note)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FavoriteNoteResponse { ok: true, result })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesPageResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub page: FavoritesPage,
    pub local_pdfs: BTreeMap<String, LocalPdfRecord>,
    pub pdf_states: BTreeMap<String, FavoritePdfAttemptState>,
}

#[tauri::command]
pub async fn get_favorites_page(
    service: State<'_, Arc<PdfService>>,
    page: i64,
    page_size: i64,
    show_hidden: bool,
) -> Result<FavoritesPageResponse, String> {
    let page = usize::try_from(page)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| "page 必须是正整数".to_owned())?;
    let page_size = usize::try_from(page_size)
        .ok()
        .filter(|value| (1..=dailypaper_storage::FAVORITES_MAX_PAGE_SIZE).contains(value))
        .ok_or_else(|| "pageSize 必须是 1–100 的整数".to_owned())?;
    let data = service
        .storage()
        .favorites_page(page, page_size, show_hidden)
        .await
        .map_err(|error| error.to_string())?;
    let item_ids: HashSet<String> = data.items.iter().map(|paper| paper.id.clone()).collect();
    let local_pdfs = service
        .local_pdfs_state()
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|(paper_id, _)| item_ids.contains(paper_id))
        .collect();
    let pdf_states = service
        .storage()
        .favorite_pdf_attempt_states()
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|(paper_id, _)| item_ids.contains(paper_id))
        .collect();
    Ok(FavoritesPageResponse {
        ok: true,
        page: data,
        local_pdfs,
        pdf_states,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesListResponse {
    pub ok: bool,
    pub favorites: Vec<FavoriteRecord>,
}

#[tauri::command]
pub async fn list_favorites(storage: State<'_, Storage>) -> Result<FavoritesListResponse, String> {
    let favorites = storage
        .list_favorites()
        .await
        .map_err(|error| error.to_string())?;
    Ok(FavoritesListResponse {
        ok: true,
        favorites,
    })
}
