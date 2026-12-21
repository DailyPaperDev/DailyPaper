use dailypaper_storage::{FavoriteNoteResult, FavoriteToggleResult, Storage};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteToggleResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FavoriteToggleResult,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteNoteResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub result: FavoriteNoteResult,
}

fn clean_paper_id(paper_id: &str) -> Result<String, String> {
    let cleaned = paper_id.trim();
    if cleaned.is_empty() {
        return Err("paperId 必须是非空字符串".to_owned());
    }
    Ok(cleaned.to_owned())
}

#[tauri::command]
pub async fn set_favorite(
    storage: State<'_, Storage>,
    paper_id: String,
    favorite: bool,
) -> Result<FavoriteToggleResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let result = storage
        .set_favorite(&paper_id, favorite)
        .await
        .map_err(|error| error.to_string())?;
    Ok(FavoriteToggleResponse { ok: true, result })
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
