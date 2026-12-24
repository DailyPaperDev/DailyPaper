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

impl Storage {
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
}
