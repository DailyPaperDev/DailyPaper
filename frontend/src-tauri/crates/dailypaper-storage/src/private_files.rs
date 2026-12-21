//! Validated private file access under the selected data directory.
//!
//! Collectors keep their configuration, state, journal selection and staging
//! snapshots as small JSON files next to the database. These helpers keep that
//! data inside the resolved data directory, reject traversal/absolute paths,
//! and write atomically with private permissions.

use std::{
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::{
    Storage, StorageError, set_private_directory_permissions, set_private_file_permissions,
};

const MAX_PRIVATE_PATH_LEN: usize = 256;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl Storage {
    pub fn data_dir(&self) -> PathBuf {
        self.current_state().data_dir
    }

    pub fn private_file_path(&self, relative_path: &str) -> Result<PathBuf, StorageError> {
        let relative = validate_relative_private_path(relative_path)?;
        Ok(self.data_dir().join(relative))
    }

    pub async fn read_private_text(
        &self,
        relative_path: &str,
    ) -> Result<Option<String>, StorageError> {
        let path = self.private_file_path(relative_path)?;
        match tokio::fs::symlink_metadata(&path).await {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(StorageError::InvalidPath);
            }
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(StorageError::InvalidPath);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        match tokio::fs::read_to_string(&path).await {
            Ok(contents) => Ok(Some(contents)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn read_private_json(
        &self,
        relative_path: &str,
    ) -> Result<Option<Value>, StorageError> {
        let Some(contents) = self.read_private_text(relative_path).await? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str(&contents)?))
    }

    pub async fn write_private_text(
        &self,
        relative_path: &str,
        contents: &str,
    ) -> Result<(), StorageError> {
        let path = self.private_file_path(relative_path)?;
        atomic_write(&path, contents.as_bytes()).await
    }

    pub async fn write_private_json(
        &self,
        relative_path: &str,
        value: &Value,
    ) -> Result<(), StorageError> {
        let path = self.private_file_path(relative_path)?;
        let mut payload = serde_json::to_vec_pretty(value)?;
        payload.push(b'\n');
        atomic_write(&path, &payload).await
    }
}

fn validate_relative_private_path(relative_path: &str) -> Result<PathBuf, StorageError> {
    if relative_path.is_empty()
        || relative_path.len() > MAX_PRIVATE_PATH_LEN
        || relative_path.contains('\0')
        || relative_path.contains('\\')
    {
        return Err(StorageError::InvalidPath);
    }
    let path = Path::new(relative_path);
    if path.is_absolute() {
        return Err(StorageError::InvalidPath);
    }
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => cleaned.push(part),
            _ => return Err(StorageError::InvalidPath),
        }
    }
    if cleaned.as_os_str().is_empty() {
        return Err(StorageError::InvalidPath);
    }
    Ok(cleaned)
}

async fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), StorageError> {
    let parent = path.parent().ok_or(StorageError::InvalidPath)?;
    tokio::fs::create_dir_all(parent).await?;
    set_private_directory_permissions(parent)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(StorageError::InvalidPath)?;
    let temporary = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = async {
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await?;
        file.write_all(contents).await?;
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        set_private_file_permissions(&temporary)?;
        tokio::fs::rename(&temporary, path).await?;
        Ok::<(), StorageError>(())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result
}
