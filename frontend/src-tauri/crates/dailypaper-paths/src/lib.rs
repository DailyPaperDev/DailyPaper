use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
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

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use tempfile::tempdir;

    use super::{DataDirectoryStore, PathError, PathInputs};

    fn inputs(root: &std::path::Path) -> PathInputs {
        PathInputs {
            default_data_dir: root.join("default-data"),
            default_config_dir: root.join("legacy-runtime"),
            current_dir: root.to_path_buf(),
            home_dir: Some(root.join("home")),
            env_data_dir: None,
            env_db_path: None,
            env_pdf_dir: None,
            env_paths_config: None,
            persisted_data_dir: None,
            explicit_data_dir: None,
            explicit_db_path: None,
        }
    }

    #[test]
    fn resolves_legacy_paths_file_and_environment_precedence() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
        fs::write(
            root.join("legacy-runtime/paths.json"),
            r#"{"dataDir":"./configured-data","dbPath":"./configured.db","pdfDir":"./configured-pdfs"}"#,
        )
        .expect("paths config should be written");
        let mut inputs = inputs(root);

        let configured = inputs.resolve().expect("config paths should resolve");
        assert_eq!(configured.data_dir, root.join("configured-data"));
        assert_eq!(configured.database_path, root.join("configured.db"));
        assert_eq!(configured.pdf_dir, root.join("configured-pdfs"));

        inputs.env_data_dir = Some("./environment-data".to_owned());
        inputs.env_db_path = Some("./environment.db".to_owned());
        let from_environment = inputs.resolve().expect("environment paths should resolve");
        assert_eq!(from_environment.data_dir, root.join("environment-data"));
        assert_eq!(from_environment.database_path, root.join("environment.db"));
        assert_eq!(
            from_environment.pdf_dir,
            root.join("environment-data/pdfs"),
            "the paths file follows DAILYPAPER_DATA_DIR unless explicitly overridden"
        );

        inputs.env_paths_config = Some(
            root.join("legacy-runtime/paths.json")
                .to_string_lossy()
                .into_owned(),
        );
        let configured_resource = inputs.resolve().expect("explicit paths config should load");
        assert_eq!(configured_resource.pdf_dir, root.join("configured-pdfs"));

        inputs.explicit_data_dir = Some("./explicit-data".to_owned());
        inputs.explicit_db_path = Some("./explicit.db".to_owned());
        let explicit = inputs.resolve().expect("explicit paths should resolve");
        assert_eq!(explicit.data_dir, root.join("explicit-data"));
        assert_eq!(explicit.database_path, root.join("explicit.db"));
    }

    #[test]
    fn ignores_empty_values_in_legacy_config() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
        fs::write(
            root.join("legacy-runtime/paths.json"),
            r#"{"dataDir":"","dbPath":"","pdfDir":""}"#,
        )
        .expect("paths config should be written");

        let resolved = inputs(root)
            .resolve()
            .expect("empty config values should fall back to defaults");

        assert_eq!(resolved.data_dir, root.join("default-data"));
        assert_eq!(resolved.database_path, root.join("default-data/radar.db"));
        assert_eq!(resolved.pdf_dir, root.join("default-data/pdfs"));
    }

    #[test]
    fn resolves_tilde_and_default_paths_to_absolute_paths() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        let mut inputs = inputs(root);

        let default = inputs.resolve().expect("default paths should resolve");
        assert_eq!(default.data_dir, root.join("default-data"));
        assert_eq!(default.database_path, root.join("default-data/radar.db"));
        assert_eq!(default.pdf_dir, root.join("default-data/pdfs"));

        inputs.env_data_dir = Some("~/papers".to_owned());
        let home = inputs.resolve().expect("tilde paths should resolve");
        assert_eq!(home.data_dir, root.join("home/papers"));
    }

    #[test]
    fn rejects_invalid_path_config_without_silently_using_defaults() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        let config = root.join("broken.json");
        fs::write(&config, r#"{"dataDir": 42}"#).expect("invalid config should be written");
        let mut inputs = inputs(root);
        inputs.env_paths_config = Some(config.to_string_lossy().into_owned());

        assert!(matches!(inputs.resolve(), Err(PathError::InvalidConfig(_))));

        fs::write(&config, r#"{"dataDir":"   "}"#).expect("blank path should be written");
        assert!(matches!(inputs.resolve(), Err(PathError::InvalidValue)));
    }

    #[test]
    fn expands_a_missing_home_as_an_explicit_error() {
        let temp = tempdir().expect("temporary directory should be available");
        let mut inputs = inputs(temp.path());
        inputs.home_dir = None;
        inputs.env_data_dir = Some("~/papers".to_owned());

        assert!(matches!(inputs.resolve(), Err(PathError::HomeUnavailable)));
    }

    #[test]
    fn persisted_data_directory_takes_precedence_over_legacy_config() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
        fs::write(
            root.join("legacy-runtime/paths.json"),
            r#"{"dataDir":"./legacy-data"}"#,
        )
        .expect("paths config should be written");
        let mut inputs = inputs(root);
        inputs.persisted_data_dir = Some("./remembered-data".to_owned());

        let resolved = inputs.resolve().expect("persisted path should resolve");

        assert_eq!(resolved.data_dir, root.join("remembered-data"));
    }

    #[test]
    fn app_data_directory_store_round_trips_and_replaces_the_pointer() {
        let temp = tempdir().expect("temporary directory should be available");
        let store = DataDirectoryStore::new(temp.path().join("app-data"));
        let first = temp.path().join("first-data");
        let second = temp.path().join("second-data");

        assert_eq!(store.load().expect("missing pointer should be okay"), None);
        store.save(&first).expect("first pointer should save");
        assert_eq!(
            store.load().expect("first pointer should load"),
            Some(first.to_string_lossy().into_owned())
        );
        store.save(&second).expect("updated pointer should save");
        assert_eq!(
            store.load().expect("updated pointer should load"),
            Some(second.to_string_lossy().into_owned())
        );
        assert!(store.file_path().is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            assert_eq!(
                fs::metadata(store.file_path())
                    .expect("pointer file should exist")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(store.file_path().parent().expect("parent should exist"))
                    .expect("app data directory should exist")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }
    }

    #[test]
    fn first_launch_default_is_persisted_and_reused_on_next_resolution() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        let store = DataDirectoryStore::new(root.join("app-data"));
        let initial_inputs = inputs(root);

        assert_eq!(store.load().expect("pointer should be absent"), None);
        let first = initial_inputs
            .resolve()
            .expect("first-run paths should resolve");
        store
            .save(&first.data_dir)
            .expect("first-run path should persist");

        let mut next_inputs = inputs(root);
        next_inputs.persisted_data_dir = store.load().expect("pointer should load");
        let next = next_inputs
            .resolve()
            .expect("persisted paths should resolve");

        assert_eq!(next.data_dir, first.data_dir);
    }

    #[test]
    fn rejects_corrupt_or_relative_app_data_location_records() {
        let temp = tempdir().expect("temporary directory should be available");
        let app_data = temp.path().join("app-data");
        fs::create_dir_all(&app_data).expect("app data directory should exist");
        let store = DataDirectoryStore::new(&app_data);
        fs::write(store.file_path(), r#"{"version":99,"dataDir":"./old"}"#)
            .expect("unsupported pointer should be written");
        assert!(matches!(
            store.load(),
            Err(PathError::UnsupportedLocationVersion)
        ));
        fs::write(store.file_path(), r#"{"version":1,"dataDir":"./relative"}"#)
            .expect("relative pointer should be written");
        assert!(matches!(store.load(), Err(PathError::InvalidValue)));

        assert!(matches!(
            store.save(Path::new("relative")),
            Err(PathError::InvalidValue)
        ));
    }

    #[test]
    fn explicit_paths_can_override_all_configured_locations() {
        let temp = tempdir().expect("temporary directory should be available");
        let root = temp.path();
        let mut inputs = inputs(root);
        inputs.explicit_data_dir = Some(root.join("chosen").to_string_lossy().into_owned());
        inputs.env_db_path = Some(root.join("environment.db").to_string_lossy().into_owned());

        let result = inputs.resolve().expect("paths should resolve");
        assert_eq!(result.data_dir, PathBuf::from(root).join("chosen"));
        assert_eq!(result.database_path, root.join("environment.db"));
        assert_eq!(
            result.pdf_dir,
            root.join("chosen/pdfs"),
            "PDF directory follows the selected data directory unless explicitly configured"
        );
    }
}
