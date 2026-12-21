use dailypaper_paths::{DataDirectoryStore, PathInputs};
use dailypaper_runtime::{RuntimeContext, RuntimeInfo, RuntimeService};
use dailypaper_storage::{BootstrapData, Storage};
use std::path::PathBuf;
use tauri::{Manager, State};

#[tauri::command]
fn get_runtime_info(runtime: State<'_, RuntimeContext>) -> RuntimeInfo {
    runtime.info().clone()
}

#[tauri::command]
async fn get_bootstrap(storage: State<'_, Storage>) -> Result<BootstrapData, String> {
    storage.bootstrap().await.map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_runtime_info, get_bootstrap])
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let log_dir = app.path().app_log_dir()?;
            let default_data_dir = if cfg!(debug_assertions) {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime")
            } else {
                app_data_dir.join("data")
            };
            let location_store = DataDirectoryStore::new(&app_data_dir);
            let mut inputs = PathInputs::from_process(default_data_dir.clone(), default_data_dir)
                .map_err(std::io::Error::other)?;
            inputs.persisted_data_dir = location_store.load().map_err(std::io::Error::other)?;
            let resolved_paths = inputs.resolve().map_err(std::io::Error::other)?;
            let data_dir = resolved_paths.data_dir.clone();
            let database_path = resolved_paths.database_path.clone();
            let runtime =
                RuntimeService::initialize(env!("CARGO_PKG_VERSION"), resolved_paths, log_dir)
                    .map_err(std::io::Error::other)?;
            location_store
                .save(&data_dir)
                .map_err(std::io::Error::other)?;
            let storage = tauri::async_runtime::block_on(Storage::open(database_path))
                .map_err(std::io::Error::other)?;
            app.manage(runtime);
            app.manage(storage);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
