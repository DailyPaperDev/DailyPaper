use dailypaper_storage::{BootstrapData, Storage};
use tauri::State;

#[tauri::command]
pub async fn get_bootstrap(storage: State<'_, Storage>) -> Result<BootstrapData, String> {
    storage.bootstrap().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn export_favorites_markdown(storage: State<'_, Storage>) -> Result<String, String> {
    storage
        .favorites_markdown()
        .await
        .map_err(|error| error.to_string())
}
