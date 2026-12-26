use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};

use crate::sql::{paper_exists, sqlite_utc_now};
use crate::{PaperLink, Storage, StorageError};

const AUTO_DOWNLOAD_SETTING: &str = "pdf_auto_download";

pub const FAVORITE_PDF_MAX_AUTO_ATTEMPTS: u32 = 3;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalPdfRecord {
    pub paper_id: String,
    pub file_name: String,
    pub source_url: String,
    pub downloaded_at: String,
    pub size_bytes: i64,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalPdfUpdate {
    pub paper_id: String,
    pub file_name: String,
    pub source_url: String,
    pub size_bytes: i64,
    pub status: String,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperPdfInfo {
    pub id: String,
    pub title: String,
    pub doi: String,
    #[serde(default)]
    pub journal: String,
    #[serde(default)]
    pub links: Vec<PaperLink>,
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub pdf_checked_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritePdfAttemptState {
    pub paper_id: String,
    pub attempts: u32,
    pub max_attempts: u32,
    pub auto_exhausted: bool,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<String>,
}

impl FavoritePdfAttemptState {
    pub fn empty(paper_id: &str) -> Self {
        Self {
            paper_id: paper_id.to_owned(),
            attempts: 0,
            max_attempts: FAVORITE_PDF_MAX_AUTO_ATTEMPTS,
            auto_exhausted: false,
            last_error: None,
            last_attempt_at: None,
        }
    }

    fn from_row(
        paper_id: &str,
        attempts: i64,
        last_error: Option<String>,
        last_attempt_at: Option<String>,
    ) -> Self {
        let attempts = u32::try_from(attempts.max(0)).unwrap_or(u32::MAX);
        Self {
            paper_id: paper_id.to_owned(),
            attempts,
            max_attempts: FAVORITE_PDF_MAX_AUTO_ATTEMPTS,
            auto_exhausted: attempts >= FAVORITE_PDF_MAX_AUTO_ATTEMPTS,
            last_error,
            last_attempt_at,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperPdfCache {
    pub paper_id: String,
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub pdf_checked_at: String,
}

fn invalid(message: impl Into<String>) -> StorageError {
    StorageError::InvalidValue(message.into())
}

fn unknown_paper(paper_id: &str) -> StorageError {
    invalid(format!("未知的论文 id：'{paper_id}'"))
}

async fn ensure_paper(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<(), StorageError> {
    if !paper_exists(connection, paper_id).await? {
        return Err(unknown_paper(paper_id));
    }
    Ok(())
}

fn local_pdf_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<LocalPdfRecord, StorageError> {
    Ok(LocalPdfRecord {
        paper_id: row.try_get("paper_id")?,
        file_name: row.try_get("file_name")?,
        source_url: row.try_get("source_url")?,
        downloaded_at: row.try_get("downloaded_at")?,
        size_bytes: row.try_get("size_bytes")?,
        status: row.try_get("status")?,
        error: row.try_get("error")?,
    })
}

impl Storage {
    pub async fn pdf_auto_download_enabled(&self) -> Result<bool, StorageError> {
        let pool = self.pool();
        let value: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(AUTO_DOWNLOAD_SETTING)
                .fetch_optional(&pool)
                .await?;
        Ok(match value {
            None => true,
            Some(value) => value == "true",
        })
    }

    pub async fn set_pdf_auto_download(&self, enabled: bool) -> Result<bool, StorageError> {
        let pool = self.pool();
        let value = if enabled { "true" } else { "false" };
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(AUTO_DOWNLOAD_SETTING)
        .bind(value)
        .execute(&pool)
        .await?;
        Ok(enabled)
    }

    pub async fn upsert_local_pdf(
        &self,
        update: LocalPdfUpdate,
    ) -> Result<LocalPdfRecord, StorageError> {
        let pool = self.pool();
        if !matches!(update.status.as_str(), "ready" | "failed") {
            return Err(invalid("本地 PDF 状态无效"));
        }
        if update.file_name.trim().is_empty() {
            return Err(invalid("PDF 文件名不能为空"));
        }
        if update.size_bytes < 0 {
            return Err(invalid("PDF 大小不能为负数"));
        }
        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, &update.paper_id).await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO local_pdfs \
             (paper_id, file_name, source_url, downloaded_at, size_bytes, status, error) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(paper_id) DO UPDATE SET \
             file_name = excluded.file_name, source_url = excluded.source_url, \
             downloaded_at = excluded.downloaded_at, size_bytes = excluded.size_bytes, \
             status = excluded.status, error = excluded.error",
        )
        .bind(&update.paper_id)
        .bind(&update.file_name)
        .bind(&update.source_url)
        .bind(&now)
        .bind(update.size_bytes)
        .bind(&update.status)
        .bind(&update.error)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(LocalPdfRecord {
            paper_id: update.paper_id,
            file_name: update.file_name,
            source_url: update.source_url,
            downloaded_at: now,
            size_bytes: update.size_bytes,
            status: update.status,
            error: update.error,
        })
    }

    pub async fn local_pdf_record(
        &self,
        paper_id: &str,
    ) -> Result<Option<LocalPdfRecord>, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT paper_id, file_name, source_url, downloaded_at, size_bytes, status, error \
             FROM local_pdfs WHERE paper_id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        row.as_ref().map(local_pdf_from_row).transpose()
    }

    pub async fn local_pdf_records(&self) -> Result<Vec<LocalPdfRecord>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT paper_id, file_name, source_url, downloaded_at, size_bytes, status, error \
             FROM local_pdfs ORDER BY downloaded_at ASC, paper_id ASC",
        )
        .fetch_all(&pool)
        .await?;
        rows.iter().map(local_pdf_from_row).collect()
    }

    pub async fn paper_pdf_info(&self, paper_id: &str) -> Result<PaperPdfInfo, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT id, title, doi, journal, links_json, pdf_url, oa_url, pdf_checked_at \
             FROM papers WHERE id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        let Some(row) = row else {
            return Err(unknown_paper(paper_id));
        };
        let links_json: String = row.try_get("links_json")?;
        Ok(PaperPdfInfo {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            doi: row.try_get("doi")?,
            journal: row.try_get("journal")?,
            links: crate::papers::parse_links(&links_json),
            pdf_url: row.try_get("pdf_url")?,
            oa_url: row.try_get("oa_url")?,
            pdf_checked_at: row.try_get("pdf_checked_at")?,
        })
    }

    pub async fn set_paper_pdf_cache(
        &self,
        paper_id: &str,
        pdf_url: Option<&str>,
        oa_url: Option<&str>,
    ) -> Result<PaperPdfCache, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, paper_id).await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE papers SET pdf_url = ?, oa_url = ?, pdf_checked_at = ? WHERE id = ?")
            .bind(pdf_url)
            .bind(oa_url)
            .bind(&now)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(PaperPdfCache {
            paper_id: paper_id.to_owned(),
            pdf_url: pdf_url.map(str::to_owned),
            oa_url: oa_url.map(str::to_owned),
            pdf_checked_at: now,
        })
    }

    pub async fn favorite_pdf_attempt_state(
        &self,
        paper_id: &str,
    ) -> Result<FavoritePdfAttemptState, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT attempts, last_error, last_attempt_at \
             FROM favorite_pdf_attempts WHERE paper_id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        match row {
            Some(row) => Ok(FavoritePdfAttemptState::from_row(
                paper_id,
                row.try_get("attempts")?,
                row.try_get("last_error")?,
                row.try_get("last_attempt_at")?,
            )),
            None => Ok(FavoritePdfAttemptState::empty(paper_id)),
        }
    }

    pub async fn favorite_pdf_attempt_states(
        &self,
    ) -> Result<BTreeMap<String, FavoritePdfAttemptState>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT paper_id, attempts, last_error, last_attempt_at \
             FROM favorite_pdf_attempts ORDER BY paper_id ASC",
        )
        .fetch_all(&pool)
        .await?;
        let mut states = BTreeMap::new();
        for row in rows {
            let paper_id: String = row.try_get("paper_id")?;
            let state = FavoritePdfAttemptState::from_row(
                &paper_id,
                row.try_get("attempts")?,
                row.try_get("last_error")?,
                row.try_get("last_attempt_at")?,
            );
            states.insert(paper_id, state);
        }
        Ok(states)
    }

    pub async fn record_favorite_pdf_attempt_failure(
        &self,
        paper_id: &str,
        count_as_auto_attempt: bool,
        error: &str,
    ) -> Result<FavoritePdfAttemptState, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, paper_id).await?;
        let existing: Option<i64> =
            sqlx::query_scalar("SELECT attempts FROM favorite_pdf_attempts WHERE paper_id = ?")
                .bind(paper_id)
                .fetch_optional(&mut *transaction)
                .await?;
        let current = u32::try_from(existing.unwrap_or(0).max(0)).unwrap_or(0);
        let attempts = if count_as_auto_attempt {
            current
                .saturating_add(1)
                .min(FAVORITE_PDF_MAX_AUTO_ATTEMPTS)
        } else {
            current
        };
        let error: String = error.chars().take(500).collect();
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO favorite_pdf_attempts (paper_id, attempts, last_error, last_attempt_at) \
             VALUES (?, ?, ?, ?) \
             ON CONFLICT(paper_id) DO UPDATE SET \
             attempts = excluded.attempts, last_error = excluded.last_error, \
             last_attempt_at = excluded.last_attempt_at",
        )
        .bind(paper_id)
        .bind(i64::from(attempts))
        .bind(&error)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(FavoritePdfAttemptState::from_row(
            paper_id,
            i64::from(attempts),
            Some(error),
            Some(now),
        ))
    }

    pub async fn clear_favorite_pdf_attempts(&self, paper_id: &str) -> Result<(), StorageError> {
        let pool = self.pool();
        sqlx::query("DELETE FROM favorite_pdf_attempts WHERE paper_id = ?")
            .bind(paper_id)
            .execute(&pool)
            .await?;
        Ok(())
    }
}
