use dailypaper_storage::{BootstrapData, KeywordCount, Storage};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KeywordsResponse {
    pub ok: bool,
    pub keywords: Vec<KeywordCount>,
}

#[tauri::command]
pub async fn get_bootstrap(storage: State<'_, Storage>) -> Result<BootstrapData, String> {
    storage.bootstrap().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_keywords(storage: State<'_, Storage>) -> Result<KeywordsResponse, String> {
    let keywords = storage
        .keyword_counts()
        .await
        .map_err(|error| error.to_string())?;
    Ok(KeywordsResponse { ok: true, keywords })
}

#[tauri::command]
pub async fn export_favorites_markdown(storage: State<'_, Storage>) -> Result<String, String> {
    storage
        .favorites_markdown()
        .await
        .map_err(|error| error.to_string())
}
