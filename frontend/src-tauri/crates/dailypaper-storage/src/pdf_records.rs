use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};

use crate::{Storage, StorageError};

const AUTO_DOWNLOAD_SETTING: &str = "pdf_auto_download";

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
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub pdf_checked_at: Option<String>,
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

async fn sqlite_utc_now(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

async fn ensure_paper(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<(), StorageError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM papers WHERE id = ?")
        .bind(paper_id)
        .fetch_optional(&mut *connection)
        .await?;
    if exists.is_none() {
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
            "SELECT id, title, doi, pdf_url, oa_url, pdf_checked_at FROM papers WHERE id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        let Some(row) = row else {
            return Err(unknown_paper(paper_id));
        };
        Ok(PaperPdfInfo {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            doi: row.try_get("doi")?,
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
}
