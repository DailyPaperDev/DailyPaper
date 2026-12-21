//! Private favorites and notes stored in SQLite.

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};

use crate::{Storage, StorageError};

const DEFAULT_FOLDER: &str = "待精读";
const MAX_NOTE_LENGTH: usize = 10_000;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteRecord {
    pub paper_id: String,
    pub folder: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteToggleResult {
    pub paper_id: String,
    pub favorite: bool,
    pub favorite_record: Option<FavoriteRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteNoteResult {
    pub paper_id: String,
    pub favorite_record: Option<FavoriteRecord>,
}

async fn sqlite_utc_now(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

fn favorite_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<FavoriteRecord, StorageError> {
    Ok(FavoriteRecord {
        paper_id: row.try_get("paper_id")?,
        folder: row.try_get("folder")?,
        note: row.try_get("note")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

async fn load_favorite(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<Option<FavoriteRecord>, StorageError> {
    let row = sqlx::query(
        "SELECT paper_id, folder, note, created_at, updated_at \
         FROM favorites WHERE paper_id = ?",
    )
    .bind(paper_id)
    .fetch_optional(&mut *connection)
    .await?;
    row.as_ref().map(favorite_from_row).transpose()
}

async fn paper_exists(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<bool, StorageError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM papers WHERE id = ?")
        .bind(paper_id)
        .fetch_optional(&mut *connection)
        .await?;
    Ok(exists.is_some())
}

impl Storage {
    pub async fn set_favorite(
        &self,
        paper_id: &str,
        favorite: bool,
    ) -> Result<FavoriteToggleResult, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id:?}"
            )));
        }
        let record = if favorite {
            let existing = load_favorite(&mut transaction, paper_id).await?;
            let now = sqlite_utc_now(&mut transaction).await?;
            if existing.is_some() {
                sqlx::query("UPDATE favorites SET updated_at = ? WHERE paper_id = ?")
                    .bind(&now)
                    .bind(paper_id)
                    .execute(&mut *transaction)
                    .await?;
            } else {
                sqlx::query(
                    "INSERT INTO favorites \
                     (paper_id, folder, note, created_at, updated_at) \
                     VALUES (?, ?, '', ?, ?)",
                )
                .bind(paper_id)
                .bind(DEFAULT_FOLDER)
                .bind(&now)
                .bind(&now)
                .execute(&mut *transaction)
                .await?;
            }
            load_favorite(&mut transaction, paper_id).await?
        } else {
            sqlx::query("DELETE FROM favorites WHERE paper_id = ?")
                .bind(paper_id)
                .execute(&mut *transaction)
                .await?;
            None
        };
        transaction.commit().await?;
        Ok(FavoriteToggleResult {
            paper_id: paper_id.to_owned(),
            favorite,
            favorite_record: record,
        })
    }

    pub async fn set_favorite_note(
        &self,
        paper_id: &str,
        note: &str,
    ) -> Result<FavoriteNoteResult, StorageError> {
        if note.chars().count() > MAX_NOTE_LENGTH {
            return Err(StorageError::InvalidValue(format!(
                "笔记必须是最多 {MAX_NOTE_LENGTH} 字符的文本"
            )));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let existing = load_favorite(&mut transaction, paper_id).await?;
        if existing.is_none() {
            return Err(StorageError::InvalidValue(
                "只能给收藏夹中的论文保存笔记".to_owned(),
            ));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE favorites SET note = ?, updated_at = ? WHERE paper_id = ?")
            .bind(note.trim())
            .bind(&now)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        let record = load_favorite(&mut transaction, paper_id).await?;
        transaction.commit().await?;
        Ok(FavoriteNoteResult {
            paper_id: paper_id.to_owned(),
            favorite_record: record,
        })
    }
}
