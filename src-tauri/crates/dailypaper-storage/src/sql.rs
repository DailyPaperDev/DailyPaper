//! Shared SQLite query helpers used across private storage modules.

use sqlx::SqliteConnection;

use crate::StorageError;

pub(crate) async fn sqlite_utc_now(
    connection: &mut SqliteConnection,
) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

pub(crate) async fn paper_exists(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<bool, StorageError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM papers WHERE id = ?")
        .bind(paper_id)
        .fetch_optional(&mut *connection)
        .await?;
    Ok(exists.is_some())
}
