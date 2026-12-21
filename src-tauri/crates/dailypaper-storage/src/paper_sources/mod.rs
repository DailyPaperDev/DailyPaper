//! Per-paper source metadata (provenance, identifiers, authors, keywords).

use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::{Storage, StorageError};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperSourceRecord {
    pub paper_id: String,
    pub source: String,
    pub source_id: String,
    pub source_url: String,
    pub published: String,
    pub journal: String,
    pub issn: String,
    pub authors: Vec<String>,
    pub keywords: Vec<String>,
    pub extra: serde_json::Value,
    pub fetched_at: String,
}

impl PaperSourceRecord {
    fn validate(&self) -> Result<(), StorageError> {
        if self.paper_id.trim().is_empty() || self.source.trim().is_empty() {
            return Err(StorageError::InvalidRecord);
        }
        Ok(())
    }
}

impl Storage {
    pub async fn upsert_paper_source(
        &self,
        record: &PaperSourceRecord,
    ) -> Result<(), StorageError> {
        let pool = self.pool();
        record.validate()?;
        let authors = serde_json::to_string(&record.authors)?;
        let keywords = serde_json::to_string(&record.keywords)?;
        let extra = serde_json::to_string(&record.extra)?;
        sqlx::query(
            "INSERT INTO paper_sources \
             (paper_id, source, source_id, source_url, published, journal, issn, \
              authors_json, keywords_json, extra_json, fetched_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(paper_id, source, source_id) DO UPDATE SET \
             source_url = excluded.source_url, published = excluded.published, \
             journal = excluded.journal, issn = excluded.issn, \
             authors_json = excluded.authors_json, keywords_json = excluded.keywords_json, \
             extra_json = excluded.extra_json, fetched_at = excluded.fetched_at",
        )
        .bind(&record.paper_id)
        .bind(&record.source)
        .bind(&record.source_id)
        .bind(&record.source_url)
        .bind(&record.published)
        .bind(&record.journal)
        .bind(&record.issn)
        .bind(authors)
        .bind(keywords)
        .bind(extra)
        .bind(&record.fetched_at)
        .execute(&pool)
        .await?;
        Ok(())
    }

    pub async fn paper_sources(
        &self,
        paper_id: &str,
    ) -> Result<Vec<PaperSourceRecord>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT paper_id, source, source_id, source_url, published, journal, issn, \
             authors_json, keywords_json, extra_json, fetched_at \
             FROM paper_sources WHERE paper_id = ? ORDER BY source ASC, source_id ASC",
        )
        .bind(paper_id)
        .fetch_all(&pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let authors_json: String = row.try_get("authors_json")?;
                let keywords_json: String = row.try_get("keywords_json")?;
                let extra_json: String = row.try_get("extra_json")?;
                Ok(PaperSourceRecord {
                    paper_id: row.try_get("paper_id")?,
                    source: row.try_get("source")?,
                    source_id: row.try_get("source_id")?,
                    source_url: row.try_get("source_url")?,
                    published: row.try_get("published")?,
                    journal: row.try_get("journal")?,
                    issn: row.try_get("issn")?,
                    authors: serde_json::from_str(&authors_json)?,
                    keywords: serde_json::from_str(&keywords_json)?,
                    extra: serde_json::from_str(&extra_json)?,
                    fetched_at: row.try_get("fetched_at")?,
                })
            })
            .collect()
    }

    pub async fn find_paper_by_source(
        &self,
        source: &str,
        source_id: &str,
    ) -> Result<Option<String>, StorageError> {
        let pool = self.pool();
        if source.trim().is_empty() || source_id.trim().is_empty() {
            return Err(StorageError::InvalidRecord);
        }
        let paper_id: Option<String> = sqlx::query_scalar(
            "SELECT paper_id FROM paper_sources WHERE source = ? AND source_id = ? LIMIT 1",
        )
        .bind(source)
        .bind(source_id)
        .fetch_optional(&pool)
        .await?;
        Ok(paper_id)
    }
}
