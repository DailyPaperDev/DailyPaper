use dailypaper_storage::{BootstrapData, Storage};
use tauri::State;

#[tauri::command]
pub async fn get_bootstrap(storage: State<'_, Storage>) -> Result<BootstrapData, String> {
    storage.bootstrap().await.map_err(|error| error.to_string())
}
