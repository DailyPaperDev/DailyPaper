use dailypaper_runtime::{RuntimeContext, RuntimeInfo};
use tauri::State;

#[tauri::command]
pub async fn get_runtime_info(runtime: State<'_, RuntimeContext>) -> Result<RuntimeInfo, String> {
    Ok(runtime.info().clone())
}
