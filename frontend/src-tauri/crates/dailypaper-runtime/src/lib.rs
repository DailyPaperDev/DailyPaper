use std::{fs, path::Path, sync::Mutex};

use dailypaper_core::{AppError, AppResult};
use dailypaper_paths::ResolvedPaths;
use serde::Serialize;
use tracing_subscriber::EnvFilter;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub version: String,
    pub data_dir: String,
    pub database_path: String,
    pub pdf_dir: String,
    pub config_path: String,
}

pub struct RuntimeContext {
    info: RuntimeInfo,
    _log_guard: Mutex<tracing_appender::non_blocking::WorkerGuard>,
}

impl RuntimeContext {
    pub fn info(&self) -> &RuntimeInfo {
        &self.info
    }
}

pub struct RuntimeService;

impl RuntimeService {
    pub fn initialize(
        version: impl Into<String>,
        paths: ResolvedPaths,
        log_dir: impl AsRef<Path>,
    ) -> AppResult<RuntimeContext> {
        let data_dir = &paths.data_dir;
        let log_dir = log_dir.as_ref();
        fs::create_dir_all(data_dir)?;
        fs::create_dir_all(log_dir)?;
        set_private_directory_permissions(data_dir)?;
        set_private_directory_permissions(log_dir)?;

        let file_appender = tracing_appender::rolling::daily(log_dir, "dailypaper.log");
        let (writer, guard) = tracing_appender::non_blocking(file_appender);
        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(writer)
            .try_init()
            .map_err(|_| AppError::Unavailable)?;

        let context = RuntimeContext {
            info: RuntimeInfo {
                version: version.into(),
                data_dir: data_dir.to_string_lossy().into_owned(),
                database_path: paths.database_path.to_string_lossy().into_owned(),
                pdf_dir: paths.pdf_dir.to_string_lossy().into_owned(),
                config_path: paths.config_path.to_string_lossy().into_owned(),
            },
            _log_guard: Mutex::new(guard),
        };
        tracing::info!(version = %context.info.version, "DailyPaper runtime initialized");
        Ok(context)
    }
}

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> AppResult<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_path: &Path) -> AppResult<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::RuntimeService;
    use dailypaper_paths::ResolvedPaths;

    #[test]
    fn initializes_app_data_and_exposes_a_stable_runtime_info() {
        let temp = tempdir().expect("temporary directory should be available");
        let data_dir = temp.path().join("data");
        let log_dir = temp.path().join("logs");

        let paths = ResolvedPaths {
            data_dir: data_dir.clone(),
            database_path: data_dir.join("radar.db"),
            pdf_dir: data_dir.join("pdfs"),
            config_path: data_dir.join("paths.json"),
        };
        let runtime = RuntimeService::initialize("test-version", paths, &log_dir)
            .expect("runtime initialization should succeed");

        assert_eq!(runtime.info().version, "test-version");
        assert_eq!(runtime.info().data_dir, data_dir.to_string_lossy());
        assert_eq!(
            runtime.info().database_path,
            data_dir.join("radar.db").to_string_lossy()
        );
        assert_eq!(
            runtime.info().pdf_dir,
            data_dir.join("pdfs").to_string_lossy()
        );
        assert_eq!(
            runtime.info().config_path,
            data_dir.join("paths.json").to_string_lossy()
        );
        assert!(data_dir.is_dir());
        assert!(log_dir.is_dir());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            assert_eq!(
                std::fs::metadata(&data_dir)
                    .expect("data directory should exist")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(&log_dir)
                    .expect("log directory should exist")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }
    }
}
