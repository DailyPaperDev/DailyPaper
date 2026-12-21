use dailypaper_paths::{DataDirectoryStore, PathInputs};
use dailypaper_runtime::RuntimeService;
use dailypaper_storage::Storage;
use std::path::PathBuf;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            dailypaper_api::get_runtime_info,
            dailypaper_api::get_bootstrap,
            dailypaper_api::inspect_legacy_data,
            dailypaper_api::import_legacy_data
        ])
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
            let storage = tauri::async_runtime::block_on(Storage::open_with_data_dir(
                database_path,
                data_dir,
            ))
            .map_err(std::io::Error::other)?;
            app.manage(runtime);
            app.manage(storage);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
