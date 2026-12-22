use dailypaper_storage::{
    LegacyDataSummary, LegacyImportReport, LegacyImportRequest, import_legacy_data_with_progress,
    inspect_legacy_data as inspect_storage_data,
};
use tauri::{AppHandle, Emitter};

pub const LEGACY_IMPORT_PROGRESS_EVENT: &str = "legacy-import-progress";

#[tauri::command]
pub async fn inspect_legacy_data(source_dir: String) -> Result<LegacyDataSummary, String> {
    inspect_storage_data(source_dir)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn import_legacy_data(
    app: AppHandle,
    request: LegacyImportRequest,
) -> Result<LegacyImportReport, String> {
    import_legacy_data_with_progress(request, |progress| {
        let _ = app.emit(LEGACY_IMPORT_PROGRESS_EVENT, progress.clone());
    })
    .await
    .map_err(|error| error.to_string())
}
