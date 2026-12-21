use std::{
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use dailypaper_collector::{
    BUNDLED_COLLECTOR_CONFIG, CollectorConfig, CollectorManager, load_config,
};
use dailypaper_paths::{DataDirectoryStore, PathsDescription, RuntimePaths};
use dailypaper_pdf::PdfService;
use dailypaper_storage::{DataMigrationReport, Storage, migrate_data_dir_with_progress};
use serde::{Deserialize, Serialize};
use tauri::State;

pub const PATH_HINT: &str = "数据目录、数据库、PDF 与本地配置可一起保存在数据目录；可在设置页迁移数据目录或运行 dailypaper migrate";

#[derive(Clone)]
pub struct DesktopPathState {
    pub runtime_paths: RuntimePaths,
    pub location_store: DataDirectoryStore,
    pub pdf_service: Arc<PdfService>,
    pub collector_manager: Arc<CollectorManager>,
}

impl DesktopPathState {
    pub fn new(
        runtime_paths: RuntimePaths,
        location_store: DataDirectoryStore,
        pdf_service: Arc<PdfService>,
        collector_manager: Arc<CollectorManager>,
    ) -> Self {
        Self {
            runtime_paths,
            location_store,
            pdf_service,
            collector_manager,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathsResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub paths: PathsDescription,
    pub hint: String,
}

impl PathsResponse {
    pub fn new(paths: PathsDescription) -> Self {
        Self {
            ok: true,
            paths,
            hint: PATH_HINT.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationProgress {
    pub active: bool,
    pub stage: String,
    pub percent: u8,
    pub message: String,
    pub started_at: Option<String>,
    pub updated_at: Option<String>,
}

impl Default for MigrationProgress {
    fn default() -> Self {
        Self {
            active: false,
            stage: "idle".to_owned(),
            percent: 0,
            message: String::new(),
            started_at: None,
            updated_at: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathMigrationResult {
    pub ok: bool,
    pub changed: bool,
    #[serde(flatten)]
    pub paths: PathsDescription,
    pub hint: String,
    pub report: DataMigrationReport,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathMigrationStartResponse {
    pub ok: bool,
    pub running: bool,
    pub progress: MigrationProgress,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathMigrationStatusResponse {
    pub ok: bool,
    pub running: bool,
    pub progress: MigrationProgress,
    pub result: Option<PathMigrationResult>,
    pub error: Option<String>,
}

#[derive(Debug)]
struct MigrationRuntime {
    running: bool,
    progress: MigrationProgress,
    result: Option<PathMigrationResult>,
    error: Option<String>,
}

impl Default for MigrationRuntime {
    fn default() -> Self {
        Self {
            running: false,
            progress: MigrationProgress::default(),
            result: None,
            error: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct DataMigrationState {
    inner: Arc<Mutex<MigrationRuntime>>,
}

impl DataMigrationState {
    fn lock(&self) -> std::sync::MutexGuard<'_, MigrationRuntime> {
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }

    fn status(&self) -> PathMigrationStatusResponse {
        let runtime = self.lock();
        PathMigrationStatusResponse {
            ok: true,
            running: runtime.running,
            progress: runtime.progress.clone(),
            result: runtime.result.clone(),
            error: runtime.error.clone(),
        }
    }

    fn start(&self) -> Result<PathMigrationStartResponse, String> {
        let mut runtime = self.lock();
        if runtime.running {
            return Err("数据目录迁移正在进行中".to_owned());
        }
        let now = utc_now();
        runtime.running = true;
        runtime.result = None;
        runtime.error = None;
        runtime.progress = MigrationProgress {
            active: true,
            stage: "prepare".to_owned(),
            percent: 2,
            message: "正在开始迁移…".to_owned(),
            started_at: Some(now.clone()),
            updated_at: Some(now),
        };
        Ok(PathMigrationStartResponse {
            ok: true,
            running: true,
            progress: runtime.progress.clone(),
        })
    }

    fn update_progress(&self, stage: &str, percent: u8, message: &str) {
        let mut runtime = self.lock();
        let now = utc_now();
        let started_at = runtime
            .progress
            .started_at
            .clone()
            .unwrap_or_else(|| now.clone());
        let percent = runtime.progress.percent.max(percent.min(100));
        runtime.progress = MigrationProgress {
            active: true,
            stage: stage.to_owned(),
            percent,
            message: message.to_owned(),
            started_at: Some(started_at),
            updated_at: Some(now),
        };
    }

    fn finish_success(&self, result: PathMigrationResult) {
        let mut runtime = self.lock();
        let now = utc_now();
        let started_at = runtime
            .progress
            .started_at
            .clone()
            .unwrap_or_else(|| now.clone());
        runtime.running = false;
        runtime.result = Some(result);
        runtime.error = None;
        runtime.progress = MigrationProgress {
            active: false,
            stage: "done".to_owned(),
            percent: 100,
            message: "迁移完成".to_owned(),
            started_at: Some(started_at),
            updated_at: Some(now),
        };
    }

    fn finish_failure(&self, error: String) {
        let mut runtime = self.lock();
        let now = utc_now();
        let started_at = runtime
            .progress
            .started_at
            .clone()
            .unwrap_or_else(|| now.clone());
        runtime.running = false;
        runtime.result = None;
        runtime.error = Some(error);
        runtime.progress = MigrationProgress {
            active: false,
            stage: "failed".to_owned(),
            percent: runtime.progress.percent,
            message: "迁移失败".to_owned(),
            started_at: Some(started_at),
            updated_at: Some(now),
        };
    }
}

pub(crate) fn utc_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds_of_day / 3_600,
        (seconds_of_day % 3_600) / 60,
        seconds_of_day % 60
    )
}

pub(crate) fn resolve_user_path(raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err("请填写绝对路径".to_owned());
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(std::fs::canonicalize(&normalized).unwrap_or(normalized))
}

pub(crate) async fn reload_collector_config(storage: &Storage, state: &DesktopPathState) {
    let config = load_config(storage).await.unwrap_or_else(|_| {
        CollectorConfig::from_json_str(BUNDLED_COLLECTOR_CONFIG)
            .expect("bundled collector configuration should be valid")
    });
    state.collector_manager.replace_config(config);
}

#[tauri::command]
pub async fn get_local_paths(paths: State<'_, DesktopPathState>) -> Result<PathsResponse, String> {
    let description = paths
        .runtime_paths
        .describe()
        .map_err(|error| error.to_string())?;
    Ok(PathsResponse::new(description))
}

#[tauri::command]
pub async fn get_path_migration_status(
    migration: State<'_, DataMigrationState>,
) -> Result<PathMigrationStatusResponse, String> {
    Ok(migration.status())
}

#[tauri::command]
pub async fn migrate_data_dir(
    storage: State<'_, Storage>,
    paths: State<'_, DesktopPathState>,
    migration: State<'_, DataMigrationState>,
    data_dir: String,
) -> Result<PathMigrationStartResponse, String> {
    if paths.collector_manager.is_running() {
        return Err("采集任务正在运行，请稍后再迁移数据目录".to_owned());
    }
    if migration.is_running() {
        return Err("数据目录迁移正在进行中".to_owned());
    }
    let current = paths.runtime_paths.current();
    dailypaper_storage::validate_data_dir_migration(
        &current.database_path,
        &current.pdf_dir,
        &current.data_dir,
        &data_dir,
    )
    .map_err(|error| error.to_string())?;
    let started = migration.start()?;

    let storage = storage.inner().clone();
    let desktop_paths = paths.inner().clone();
    let migration_worker = migration.inner().clone();
    let data_dir = data_dir.trim().to_owned();
    let source_db = current.database_path;
    let source_pdf = current.pdf_dir;
    let source_data = current.data_dir;
    let active_config = desktop_paths.runtime_paths.config_path().to_path_buf();

    tauri::async_runtime::spawn(async move {
        let mut on_progress = |stage: &str, percent: u8, message: &str| {
            migration_worker.update_progress(stage, percent, message);
        };
        let result = migrate_data_dir_with_progress(
            &source_db,
            &source_pdf,
            &source_data,
            &data_dir,
            BUNDLED_COLLECTOR_CONFIG,
            &active_config,
            &mut on_progress,
        )
        .await;
        let report = match result {
            Ok(report) => report,
            Err(error) => {
                migration_worker.finish_failure(error.to_string());
                return;
            }
        };
        let target_data = PathBuf::from(&report.data_dir);
        let target_db = PathBuf::from(&report.db_path);
        let target_pdf = PathBuf::from(&report.pdf_dir);
        if let Err(error) = storage.swap_to(&target_db, &target_data).await {
            migration_worker.finish_failure(format!("数据目录迁移失败：{error}"));
            return;
        }
        desktop_paths.pdf_service.set_pdf_dir(target_pdf.clone());
        desktop_paths
            .runtime_paths
            .update(target_data.clone(), target_db, target_pdf);
        if let Err(error) = desktop_paths.location_store.save(&target_data) {
            migration_worker.finish_failure(format!("保存数据目录位置失败：{error}"));
            return;
        }
        reload_collector_config(&storage, &desktop_paths).await;
        match desktop_paths.runtime_paths.describe() {
            Ok(paths) => migration_worker.finish_success(PathMigrationResult {
                ok: true,
                changed: true,
                paths,
                hint: PATH_HINT.to_owned(),
                report,
            }),
            Err(error) => migration_worker.finish_failure(format!("读取路径配置失败：{error}")),
        }
    });

    Ok(started)
}
