//! Shared filesystem and SQLite snapshot helpers for backup/migration paths.

use std::path::{Path, PathBuf};

use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

pub(crate) fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

pub(crate) fn has_wal_sidecars(path: &Path) -> bool {
    std::fs::symlink_metadata(sidecar_path(path, "-wal")).is_ok()
        || std::fs::symlink_metadata(sidecar_path(path, "-shm")).is_ok()
}

/// Create a consistent SQLite snapshot with `VACUUM INTO`.
pub(crate) async fn vacuum_into(source: &Path, destination: &str) -> Result<(), sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(source)
        .create_if_missing(false)
        .read_only(true)
        .immutable(!has_wal_sidecars(source));
    let mut connection = SqliteConnection::connect_with(&options).await?;
    let escaped = destination.replace('\'', "''");
    let result = sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{escaped}'")))
        .execute(&mut connection)
        .await;
    let _ = connection.close().await;
    result.map(|_| ())
}
