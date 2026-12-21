use dailypaper_runtime::{RuntimeContext, RuntimeInfo, RuntimeService};
use tauri::{Manager, State};

#[tauri::command]
fn get_runtime_info(runtime: State<'_, RuntimeContext>) -> RuntimeInfo {
    runtime.info().clone()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_runtime_info])
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let log_dir = app.path().app_log_dir()?;
            let runtime = RuntimeService::initialize(env!("CARGO_PKG_VERSION"), data_dir, log_dir)
                .map_err(std::io::Error::other)?;
            app.manage(runtime);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
