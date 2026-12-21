use dailypaper_runtime::{RuntimeContext, RuntimeInfo};
use tauri::State;

#[tauri::command]
pub fn get_runtime_info(runtime: State<'_, RuntimeContext>) -> RuntimeInfo {
    runtime.info().clone()
}
