//! Transactional persistence for collected public-source paper candidates.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};
use unicode_normalization::UnicodeNormalization;

use crate::{Storage, StorageError};

const AUTO_DATA_CODE: &str = "自动采集候选，尚未核实数据或代码。";
const AUTO_RUN_LABEL: &str = "公开来源采集";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperLinkRecord {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperKeyRecord {
    pub doi: String,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckedJournalRecord {
    pub name: String,
    pub group: String,
    pub records: i64,
    pub new: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionSourceStatus {
    pub source: String,
    pub raw_hits: i64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionCandidate {
    pub id: String,
    pub title: String,
    pub short_title: Option<String>,
    pub doi: String,
    pub journal: String,
    pub journal_group: String,
    pub published: String,
    pub abstract_text: String,
    pub tags: Vec<String>,
    pub links: Vec<PaperLinkRecord>,
    pub source: String,
    pub source_id: String,
    pub source_url: String,
    pub authors: Vec<String>,
    pub issn: String,
    pub extra: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionBatch {
    pub collected_date: String,
    pub window_start: String,
    pub window_end: String,
    pub raw_hits: i64,
    pub sources: Vec<CollectionSourceStatus>,
    pub checked_journals: Vec<CheckedJournalRecord>,
    pub candidates: Vec<CollectionCandidate>,
    pub fetched_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionApplyReport {
    pub applied: usize,
    pub skipped_duplicates: usize,
    pub run_created: bool,
}

impl Storage {
    pub async fn meta_value(&self, key: &str) -> Result<Option<String>, StorageError> {
        let pool = self.pool();
        let value: Option<String> = sqlx::query_scalar("SELECT value FROM meta WHERE key = ?")
            .bind(key)
            .fetch_optional(&pool)
            .await?;
        Ok(value)
    }

    pub async fn existing_paper_keys(&self) -> Result<Vec<PaperKeyRecord>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query("SELECT doi, title FROM papers ORDER BY position ASC, id ASC")
            .fetch_all(&pool)
            .await?;
        rows.into_iter()
            .map(|row| {
                Ok(PaperKeyRecord {
                    doi: row.try_get("doi")?,
                    title: row.try_get("title")?,
                })
            })
            .collect()
    }

    pub async fn apply_collection_batch(
        &self,
        batch: &CollectionBatch,
    ) -> Result<CollectionApplyReport, StorageError> {
        let pool = self.pool();
        validate_batch(batch)?;
        let mut transaction = pool.begin().await?;
        let run_created = ensure_run(&mut transaction, batch).await?;
        let mut existing_journals: BTreeSet<String> =
            sqlx::query_scalar("SELECT name FROM journals")
                .fetch_all(&mut *transaction)
                .await?
                .into_iter()
                .collect();
        let mut next_journal_position: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(position), -1) + 1 FROM journals")
                .fetch_one(&mut *transaction)
                .await?;
        let mut next_paper_position: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM papers WHERE run_date = ?",
        )
        .bind(&batch.collected_date)
        .fetch_one(&mut *transaction)
        .await?;

        let mut applied = 0usize;
        let mut skipped_duplicates = 0usize;
        for candidate in &batch.candidates {
            if paper_exists(&mut transaction, candidate).await? {
                skipped_duplicates += 1;
                continue;
            }
            if !existing_journals.contains(&candidate.journal) {
                sqlx::query("INSERT INTO journals (name, tier, position) VALUES (?, ?, ?)")
                    .bind(&candidate.journal)
                    .bind(&candidate.journal_group)
                    .bind(next_journal_position)
                    .execute(&mut *transaction)
                    .await?;
                existing_journals.insert(candidate.journal.clone());
                next_journal_position += 1;
            }
            let links_json = serde_json::to_string(&candidate.links)?;
            let tags_json = serde_json::to_string(&candidate.tags)?;
            let short_title = candidate
                .short_title
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            sqlx::query(
                "INSERT INTO papers (id, run_date, position, published, journal, journal_group, \
                 title, short_title, doi, method, contribution, data_code, availability, \
                 links_json, tags_json, abstract, pool_only, pool_added_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, '', '', ?, 'unverified', ?, ?, ?, 1, ?)",
            )
            .bind(&candidate.id)
            .bind(&batch.collected_date)
            .bind(next_paper_position)
            .bind(&candidate.published)
            .bind(&candidate.journal)
            .bind(&candidate.journal_group)
            .bind(&candidate.title)
            .bind(short_title)
            .bind(&candidate.doi)
            .bind(AUTO_DATA_CODE)
            .bind(links_json)
            .bind(tags_json)
            .bind(&candidate.abstract_text)
            .bind(format!("{}T00:00:00Z", batch.collected_date))
            .execute(&mut *transaction)
            .await?;
            next_paper_position += 1;
            sync_paper_keywords(&mut transaction, &candidate.id, &candidate.tags).await?;
            upsert_candidate_source(&mut transaction, batch, candidate).await?;
            applied += 1;
        }

        let latest_run =
            sqlx::query_scalar::<_, String>("SELECT value FROM meta WHERE key = 'latestRun'")
                .fetch_optional(&mut *transaction)
                .await?
                .unwrap_or_default();
        let latest = if latest_run.as_str() >= batch.collected_date.as_str() {
            latest_run
        } else {
            batch.collected_date.clone()
        };
        sqlx::query(
            "INSERT INTO meta (key, value) VALUES ('latestRun', ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(latest)
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "INSERT INTO meta (key, value) VALUES ('lastSyncAt', ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(&batch.fetched_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(CollectionApplyReport {
            applied,
            skipped_duplicates,
            run_created,
        })
    }
}

fn validate_batch(batch: &CollectionBatch) -> Result<(), StorageError> {
    if batch.collected_date.trim().is_empty() || batch.fetched_at.trim().is_empty() {
        return Err(StorageError::InvalidRecord);
    }
    for candidate in &batch.candidates {
        if candidate.id.trim().is_empty()
            || candidate.title.trim().is_empty()
            || candidate.doi.trim().is_empty()
            || candidate.journal.trim().is_empty()
            || candidate.published.trim().is_empty()
            || !matches!(candidate.journal_group.as_str(), "core" | "extended")
        {
            return Err(StorageError::InvalidRecord);
        }
    }
    Ok(())
}

async fn ensure_run(
    connection: &mut SqliteConnection,
    batch: &CollectionBatch,
) -> Result<bool, StorageError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM runs WHERE date = ?")
        .bind(&batch.collected_date)
        .fetch_optional(&mut *connection)
        .await?;
    if exists.is_some() {
        return Ok(false);
    }
    let sources_note = batch
        .sources
        .iter()
        .map(|source| {
            let detail = source
                .error
                .clone()
                .unwrap_or_else(|| format!("{} 条命中", source.raw_hits));
            format!("{}: {detail}", source.source)
        })
        .collect::<Vec<_>>()
        .join("；");
    let checked_json = serde_json::to_string(&batch.checked_journals)?;
    sqlx::query(
        "INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, \
         summary, conclusion, sources_note, checked_journals_json) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&batch.collected_date)
    .bind(AUTO_RUN_LABEL)
    .bind(&batch.fetched_at)
    .bind(&batch.window_start)
    .bind(&batch.window_end)
    .bind(format!("{} .. {}", batch.window_start, batch.window_end))
    .bind(format!(
        "采集到 {} 条记录，新增 {} 篇候选论文。",
        batch.raw_hits,
        batch.candidates.len()
    ))
    .bind(format!(
        "已将 {} 篇通过校验的候选论文写入本地数据库。",
        batch.candidates.len()
    ))
    .bind(sources_note)
    .bind(checked_json)
    .execute(&mut *connection)
    .await?;
    Ok(true)
}

async fn paper_exists(
    connection: &mut SqliteConnection,
    candidate: &CollectionCandidate,
) -> Result<bool, StorageError> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM papers WHERE id = ? OR doi = ? LIMIT 1")
            .bind(&candidate.id)
            .bind(&candidate.doi)
            .fetch_optional(&mut *connection)
            .await?;
    Ok(exists.is_some())
}

async fn upsert_candidate_source(
    connection: &mut SqliteConnection,
    batch: &CollectionBatch,
    candidate: &CollectionCandidate,
) -> Result<(), StorageError> {
    let authors = serde_json::to_string(&candidate.authors)?;
    let keywords = serde_json::to_string(&candidate.tags)?;
    let extra = serde_json::to_string(&candidate.extra)?;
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
    .bind(&candidate.id)
    .bind(&candidate.source)
    .bind(&candidate.source_id)
    .bind(&candidate.source_url)
    .bind(&candidate.published)
    .bind(&candidate.journal)
    .bind(&candidate.issn)
    .bind(authors)
    .bind(keywords)
    .bind(extra)
    .bind(&batch.fetched_at)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub fn normalize_keyword(value: &str) -> String {
    let normalized: String = value.nfkc().collect();
    normalized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn keyword_pairs(tags: &[String]) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let mut pairs = Vec::new();
    for raw in tags {
        let display = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let normalized = normalize_keyword(&display);
        if normalized.is_empty() || !seen.insert(normalized.clone()) {
            continue;
        }
        pairs.push((normalized, display));
    }
    pairs
}

pub(crate) async fn sync_paper_keywords(
    connection: &mut SqliteConnection,
    paper_id: &str,
    tags: &[String],
) -> Result<(), StorageError> {
    let mut wanted = Vec::new();
    for (position, (normalized, display)) in keyword_pairs(tags).into_iter().enumerate() {
        let existing_id: Option<i64> =
            sqlx::query_scalar("SELECT id FROM keywords WHERE normalized = ?")
                .bind(&normalized)
                .fetch_optional(&mut *connection)
                .await?;
        let keyword_id = match existing_id {
            Some(id) => id,
            None => {
                let result = sqlx::query("INSERT INTO keywords (name, normalized) VALUES (?, ?)")
                    .bind(&display)
                    .bind(&normalized)
                    .execute(&mut *connection)
                    .await?;
                result.last_insert_rowid()
            }
        };
        sqlx::query(
            "INSERT INTO paper_keywords (paper_id, keyword_id, position) VALUES (?, ?, ?) \
             ON CONFLICT(paper_id, keyword_id) DO UPDATE SET position = excluded.position",
        )
        .bind(paper_id)
        .bind(keyword_id)
        .bind(position as i64)
        .execute(&mut *connection)
        .await?;
        wanted.push(keyword_id);
    }
    let existing_ids: Vec<i64> =
        sqlx::query_scalar("SELECT keyword_id FROM paper_keywords WHERE paper_id = ?")
            .bind(paper_id)
            .fetch_all(&mut *connection)
            .await?;
    for keyword_id in existing_ids {
        if !wanted.contains(&keyword_id) {
            sqlx::query("DELETE FROM paper_keywords WHERE paper_id = ? AND keyword_id = ?")
                .bind(paper_id)
                .bind(keyword_id)
                .execute(&mut *connection)
                .await?;
        }
    }
    sqlx::query(
        "DELETE FROM keywords WHERE id NOT IN (SELECT DISTINCT keyword_id FROM paper_keywords)",
    )
    .execute(&mut *connection)
    .await?;
    Ok(())
}
