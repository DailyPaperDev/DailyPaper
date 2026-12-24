use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

const DATA_LOCATION_VERSION: u8 = 1;
const DATA_LOCATION_FILE: &str = "data-location.json";

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("current directory could not be resolved")]
    CurrentDir(#[source] std::io::Error),
    #[error("path configuration could not be read")]
    ConfigRead(#[source] std::io::Error),
    #[error("path configuration contains invalid data")]
    InvalidConfig(#[source] serde_json::Error),
    #[error("data location could not be read")]
    LocationRead(#[source] std::io::Error),
    #[error("data location could not be written")]
    LocationWrite(#[source] std::io::Error),
    #[error("data location contains invalid data")]
    InvalidLocation(#[source] serde_json::Error),
    #[error("data location file has an unsupported version")]
    UnsupportedLocationVersion,
    #[error("configured paths must be non-empty strings")]
    InvalidValue,
    #[error("home directory is unavailable for a tilde path")]
    HomeUnavailable,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredPaths {
    data_dir: Option<String>,
    db_path: Option<String>,
    pdf_dir: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PathInputs {
    pub default_data_dir: PathBuf,
    pub default_config_dir: PathBuf,
    pub current_dir: PathBuf,
    pub home_dir: Option<PathBuf>,
    pub env_data_dir: Option<String>,
    pub env_db_path: Option<String>,
    pub env_pdf_dir: Option<String>,
    pub env_paths_config: Option<String>,
    pub persisted_data_dir: Option<String>,
    pub explicit_data_dir: Option<String>,
    pub explicit_db_path: Option<String>,
}

impl PathInputs {
    pub fn from_process(
        default_data_dir: impl Into<PathBuf>,
        default_config_dir: impl Into<PathBuf>,
    ) -> Result<Self, PathError> {
        let current_dir = std::env::current_dir().map_err(PathError::CurrentDir)?;
        Ok(Self {
            default_data_dir: default_data_dir.into(),
            default_config_dir: default_config_dir.into(),
            current_dir,
            home_dir: home_dir_from_process(),
            env_data_dir: non_empty_env("DAILYPAPER_DATA_DIR"),
            env_db_path: non_empty_env("DAILYPAPER_DB_PATH"),
            env_pdf_dir: non_empty_env("DAILYPAPER_PDF_DIR"),
            env_paths_config: non_empty_env("DAILYPAPER_PATHS_CONFIG"),
            persisted_data_dir: None,
            explicit_data_dir: None,
            explicit_db_path: None,
        })
    }

    pub fn resolve(&self) -> Result<ResolvedPaths, PathError> {
        let env_data_dir = self
            .env_data_dir
            .as_deref()
            .map(|value| expand_path(value, self))
            .transpose()?;
        let config_path = match self.env_paths_config.as_deref() {
            Some(value) => expand_path(value, self)?,
            None => {
                let base = env_data_dir.as_deref().unwrap_or(&self.default_config_dir);
                absolute_path(&base.join("paths.json"), &self.current_dir)
            }
        };
        let stored = read_stored_paths(&config_path)?;

        let data_dir = if let Some(value) = self.explicit_data_dir.as_deref() {
            expand_path(value, self)?
        } else if let Some(path) = env_data_dir {
            path
        } else if let Some(value) = self.persisted_data_dir.as_deref() {
            expand_path(value, self)?
        } else {
            first_path(
                None,
                None,
                stored.data_dir.as_deref(),
                &self.default_data_dir,
                self,
            )?
        };
        let database_path = first_path(
            self.explicit_db_path.as_deref(),
            self.env_db_path.as_deref(),
            stored.db_path.as_deref(),
            &data_dir.join("radar.db"),
            self,
        )?;
        let pdf_dir = first_path(
            None,
            self.env_pdf_dir.as_deref(),
            stored.pdf_dir.as_deref(),
            &data_dir.join("pdfs"),
            self,
        )?;

        Ok(ResolvedPaths {
            data_dir,
            database_path,
            pdf_dir,
            config_path,
        })
    }
}

#[derive(Clone, Debug)]
pub struct DataDirectoryStore {
    file_path: PathBuf,
}

impl DataDirectoryStore {
    pub fn new(app_data_dir: impl AsRef<Path>) -> Self {
        Self {
            file_path: app_data_dir.as_ref().join(DATA_LOCATION_FILE),
        }
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    pub fn load(&self) -> Result<Option<String>, PathError> {
        if let Some(parent) = self.file_path.parent() {
            match fs::metadata(parent) {
                Ok(_) => {
                    set_private_directory_permissions(parent).map_err(PathError::LocationRead)?
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(PathError::LocationRead(error)),
            }
        }
        let contents = match fs::read(&self.file_path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(PathError::LocationRead(error)),
        };
        let record: DataDirectoryRecord =
            serde_json::from_slice(&contents).map_err(PathError::InvalidLocation)?;
        if record.version != DATA_LOCATION_VERSION {
            return Err(PathError::UnsupportedLocationVersion);
        }
        if record.data_dir.trim().is_empty() {
            return Err(PathError::InvalidValue);
        }
        if !Path::new(&record.data_dir).is_absolute() {
            return Err(PathError::InvalidValue);
        }
        Ok(Some(record.data_dir))
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), PathError> {
        if !data_dir.is_absolute() {
            return Err(PathError::InvalidValue);
        }
        let data_dir_string = data_dir.to_string_lossy().into_owned();
        if self.load()?.as_deref() == Some(data_dir_string.as_str()) {
            return Ok(());
        }
        let parent = self.file_path.parent().ok_or(PathError::InvalidValue)?;
        fs::create_dir_all(parent).map_err(PathError::LocationWrite)?;
        set_private_directory_permissions(parent).map_err(PathError::LocationWrite)?;
        let record = DataDirectoryRecord {
            version: DATA_LOCATION_VERSION,
            data_dir: data_dir_string,
        };
        let contents = serde_json::to_vec_pretty(&record).map_err(PathError::InvalidLocation)?;
        let mut temporary = NamedTempFile::new_in(parent).map_err(PathError::LocationWrite)?;
        temporary
            .write_all(&contents)
            .and_then(|()| temporary.write_all(b"\n"))
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(PathError::LocationWrite)?;
        set_private_file_permissions(temporary.path()).map_err(PathError::LocationWrite)?;
        temporary
            .persist(&self.file_path)
            .map_err(|error| PathError::LocationWrite(error.error))?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPaths {
    pub data_dir: PathBuf,
    pub database_path: PathBuf,
    pub pdf_dir: PathBuf,
    pub config_path: PathBuf,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_dir: Option<String>,
}

impl PathConfig {
    pub fn for_paths(data_dir: &Path, db_path: &Path, pdf_dir: &Path) -> Self {
        Self {
            data_dir: Some(data_dir.to_string_lossy().into_owned()),
            db_path: Some(db_path.to_string_lossy().into_owned()),
            pdf_dir: Some(pdf_dir.to_string_lossy().into_owned()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathsDescription {
    pub data_dir: String,
    pub db_path: String,
    pub pdf_dir: String,
    pub data_source: String,
    pub db_source: String,
    pub pdf_source: String,
    pub config_path: String,
    pub config_exists: bool,
}

/// Read/write `paths.json` atomically with private permissions.
pub fn write_path_config(path: &Path, config: &PathConfig) -> Result<(), PathError> {
    let target = Path::new(path);
    let parent = target.parent().ok_or(PathError::InvalidValue)?;
    fs::create_dir_all(parent).map_err(PathError::LocationWrite)?;
    set_private_directory_permissions(parent).map_err(PathError::LocationWrite)?;
    let contents = serde_json::to_vec_pretty(config).map_err(PathError::InvalidLocation)?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(PathError::LocationWrite)?;
    temporary
        .write_all(&contents)
        .and_then(|()| temporary.write_all(b"\n"))
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(PathError::LocationWrite)?;
    set_private_file_permissions(temporary.path()).map_err(PathError::LocationWrite)?;
    temporary
        .persist(target)
        .map_err(|error| PathError::LocationWrite(error.error))?;
    Ok(())
}

pub fn read_path_config(path: &Path) -> Result<PathConfig, PathError> {
    if !path.is_file() {
        return Ok(PathConfig::default());
    }
    let contents = fs::read(path).map_err(PathError::ConfigRead)?;
    let stored: StoredPaths =
        serde_json::from_slice(&contents).map_err(PathError::InvalidConfig)?;
    for value in [&stored.data_dir, &stored.db_path, &stored.pdf_dir] {
        if let Some(raw) = value.as_deref()
            && raw.trim().is_empty()
            && !raw.is_empty()
        {
            return Err(PathError::InvalidValue);
        }
    }
    Ok(PathConfig {
        data_dir: stored.data_dir.filter(|value| !value.is_empty()),
        db_path: stored.db_path.filter(|value| !value.is_empty()),
        pdf_dir: stored.pdf_dir.filter(|value| !value.is_empty()),
    })
}

#[derive(Clone)]
pub struct RuntimePaths {
    resolved: Arc<RwLock<ResolvedPaths>>,
    config_path: PathBuf,
    env_data_dir: bool,
    env_db_path: bool,
    env_pdf_dir: bool,
}

impl RuntimePaths {
    pub fn from_inputs(inputs: &PathInputs) -> Result<Self, PathError> {
        let resolved = inputs.resolve()?;
        Ok(Self {
            config_path: resolved.config_path.clone(),
            resolved: Arc::new(RwLock::new(resolved)),
            env_data_dir: inputs
                .env_data_dir
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty()),
            env_db_path: inputs
                .env_db_path
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty()),
            env_pdf_dir: inputs
                .env_pdf_dir
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty()),
        })
    }

    pub fn current(&self) -> ResolvedPaths {
        self.resolved
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub fn update(&self, data_dir: PathBuf, database_path: PathBuf, pdf_dir: PathBuf) {
        let mut resolved = self
            .resolved
            .write()
            .unwrap_or_else(|error| error.into_inner());
        resolved.data_dir = data_dir;
        resolved.database_path = database_path;
        resolved.pdf_dir = pdf_dir;
    }

    pub fn has_resource_env_overrides(&self) -> bool {
        self.env_db_path || self.env_pdf_dir
    }

    pub fn describe(&self) -> Result<PathsDescription, PathError> {
        let resolved = self.current();
        let stored = read_path_config(&self.config_path)?;
        let data_source = if self.env_data_dir {
            "environment"
        } else {
            "default"
        };
        let db_source = if self.env_db_path {
            "environment"
        } else if stored.db_path.is_some() {
            "config"
        } else {
            "default"
        };
        let pdf_source = if self.env_pdf_dir {
            "environment"
        } else if stored.pdf_dir.is_some() {
            "config"
        } else {
            "default"
        };
        Ok(PathsDescription {
            data_dir: resolved.data_dir.to_string_lossy().into_owned(),
            db_path: resolved.database_path.to_string_lossy().into_owned(),
            pdf_dir: resolved.pdf_dir.to_string_lossy().into_owned(),
            data_source: data_source.to_owned(),
            db_source: db_source.to_owned(),
            pdf_source: pdf_source.to_owned(),
            config_path: self.config_path.to_string_lossy().into_owned(),
            config_exists: self.config_path.is_file(),
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DataDirectoryRecord {
    version: u8,
    data_dir: String,
}

fn first_path(
    explicit: Option<&str>,
    environment: Option<&str>,
    stored: Option<&str>,
    fallback: &Path,
    inputs: &PathInputs,
) -> Result<PathBuf, PathError> {
    let raw = explicit.or(environment).or(stored);
    match raw {
        Some(value) => expand_path(value, inputs),
        None => Ok(absolute_path(fallback, &inputs.current_dir)),
    }
}

fn read_stored_paths(path: &Path) -> Result<StoredPaths, PathError> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(StoredPaths::default());
        }
        Err(error) => return Err(PathError::ConfigRead(error)),
    };
    let mut stored: StoredPaths =
        serde_json::from_slice(&contents).map_err(PathError::InvalidConfig)?;
    for value in [
        &mut stored.data_dir,
        &mut stored.db_path,
        &mut stored.pdf_dir,
    ] {
        if let Some(raw) = value.as_mut() {
            if raw.is_empty() {
                *value = None;
            } else if raw.trim().is_empty() {
                return Err(PathError::InvalidValue);
            } else {
                *raw = raw.trim().to_owned();
            }
        }
    }
    Ok(stored)
}

fn expand_path(raw: &str, inputs: &PathInputs) -> Result<PathBuf, PathError> {
    if raw.trim().is_empty() {
        return Err(PathError::InvalidValue);
    }
    let expanded = if raw == "~" {
        inputs
            .home_dir
            .as_deref()
            .ok_or(PathError::HomeUnavailable)?
    } else if let Some(rest) = raw.strip_prefix("~/") {
        return inputs
            .home_dir
            .as_deref()
            .map(|home| absolute_path(&home.join(rest), &inputs.current_dir))
            .ok_or(PathError::HomeUnavailable);
    } else if let Some(rest) = raw.strip_prefix("~\\") {
        return inputs
            .home_dir
            .as_deref()
            .map(|home| absolute_path(&home.join(rest), &inputs.current_dir))
            .ok_or(PathError::HomeUnavailable);
    } else {
        Path::new(raw)
    };
    Ok(absolute_path(expanded, &inputs.current_dir))
}

fn absolute_path(path: &Path, current_dir: &Path) -> PathBuf {
    let combined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        current_dir.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in combined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn home_dir_from_process() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

/// Restrict a directory to owner-only access on Unix.
#[cfg(unix)]
pub fn set_private_directory_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Restrict a directory to owner-only access on Unix.
#[cfg(not(unix))]
pub fn set_private_directory_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Restrict a file to owner-only access on Unix.
#[cfg(unix)]
pub fn set_private_file_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

/// Restrict a file to owner-only access on Unix.
#[cfg(not(unix))]
pub fn set_private_file_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}
