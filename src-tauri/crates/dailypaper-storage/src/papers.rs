//! Read models for papers and normalized keyword aggregation.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;

use crate::{Storage, StorageError};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperLink {
    pub label: String,
    pub url: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperRecord {
    pub id: String,
    pub run_date: String,
    pub published: String,
    pub journal: String,
    pub journal_group: String,
    pub title: String,
    pub doi: String,
    pub method: String,
    pub contribution: String,
    pub data_code: String,
    pub availability: String,
    pub links: Vec<PaperLink>,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_title: Option<String>,
    #[serde(rename = "abstract", skip_serializing_if = "Option::is_none")]
    pub abstract_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_checked_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abstract_zh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_zh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_translated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_translation_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method_generated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contribution_generated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insight_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplementary_url: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pool_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pool_added_at: Option<String>,
    pub collected_date: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub library_member: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KeywordLookup {
    pub name: String,
    pub paper_ids: BTreeSet<String>,
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.is_empty())
}

pub(crate) fn parse_links(raw: &str) -> Vec<PaperLink> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .map(|item| {
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let url = item
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            PaperLink { label, url }
        })
        .collect()
}

fn parse_tags(raw: &str) -> Vec<String> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .map(|item| match item {
            Value::String(text) => text,
            other => other.to_string(),
        })
        .collect()
}

fn paper_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<PaperRecord, StorageError> {
    let links_raw: String = row.try_get("links_json")?;
    let tags_raw: String = row.try_get("tags_json")?;
    let pool_only = row.try_get::<i64, _>("pool_only")? != 0;
    let library_member = row.try_get::<i64, _>("library_member")? != 0;
    Ok(PaperRecord {
        id: row.try_get("id")?,
        run_date: row.try_get("run_date")?,
        published: row.try_get("published")?,
        journal: row.try_get("journal")?,
        journal_group: row.try_get("journal_group")?,
        title: row.try_get("title")?,
        doi: row.try_get("doi")?,
        method: row.try_get("method")?,
        contribution: row.try_get("contribution")?,
        data_code: row.try_get("data_code")?,
        availability: row.try_get("availability")?,
        links: parse_links(&links_raw),
        tags: parse_tags(&tags_raw),
        short_title: non_empty(row.try_get("short_title")?),
        abstract_text: non_empty(row.try_get("abstract")?),
        pdf_url: non_empty(row.try_get("pdf_url")?),
        oa_url: non_empty(row.try_get("oa_url")?),
        pdf_checked_at: non_empty(row.try_get("pdf_checked_at")?),
        abstract_zh: non_empty(row.try_get("abstract_zh")?),
        translated_at: non_empty(row.try_get("translated_at")?),
        translation_model: non_empty(row.try_get("translation_model")?),
        title_zh: non_empty(row.try_get("title_zh")?),
        title_translated_at: non_empty(row.try_get("title_translated_at")?),
        title_translation_model: non_empty(row.try_get("title_translation_model")?),
        method_generated_at: non_empty(row.try_get("method_generated_at")?),
        contribution_generated_at: non_empty(row.try_get("contribution_generated_at")?),
        insight_model: non_empty(row.try_get("insight_model")?),
        supplementary_url: non_empty(row.try_get("supplementary_url")?),
        pool_only,
        pool_added_at: non_empty(row.try_get("pool_added_at")?),
        collected_date: row.try_get("collected_date")?,
        library_member,
    })
}

macro_rules! paper_select_sql {
    ($filter:literal) => {
        concat!(
            "SELECT p.id, p.run_date, p.published, p.journal, p.journal_group, ",
            "p.title, p.short_title, p.doi, p.abstract, p.method, p.contribution, ",
            "p.data_code, p.availability, p.links_json, p.tags_json, p.pool_only, ",
            "p.pdf_url, p.oa_url, p.pdf_checked_at, p.pool_added_at, p.abstract_zh, ",
            "p.translated_at, p.translation_model, ",
            "p.title_zh, p.title_translated_at, p.title_translation_model, ",
            "i.method_generated_at, i.contribution_generated_at, ",
            "i.model AS insight_model, i.supplementary_url, ",
            "CASE WHEN EXISTS (SELECT 1 FROM library_papers lp WHERE lp.paper_id = p.id) ",
            "THEN 1 ELSE 0 END AS library_member, ",
            "CASE WHEN p.pool_only = 1 AND p.pool_added_at IS NOT NULL ",
            "AND p.pool_added_at <> '' ",
            "THEN COALESCE(date(p.pool_added_at, '+8 hours'), p.run_date) ",
            "ELSE p.run_date END AS collected_date ",
            "FROM papers p LEFT JOIN paper_insights i ON i.paper_id = p.id ",
            $filter,
            " ORDER BY p.position ASC, p.id ASC"
        )
    };
}

impl Storage {
    pub async fn list_papers(&self) -> Result<Vec<PaperRecord>, StorageError> {
        self.list_papers_by_query(paper_select_sql!("")).await
    }

    pub async fn list_pool_papers(&self) -> Result<Vec<PaperRecord>, StorageError> {
        self.list_papers_by_query(paper_select_sql!(
            "WHERE NOT EXISTS ( \
             SELECT 1 FROM paper_sources ps WHERE ps.paper_id = p.id \
             ) OR EXISTS ( \
             SELECT 1 FROM paper_sources ps \
             WHERE ps.paper_id = p.id \
             AND lower(ps.source) IN ( \
               'europepmc', 'pubmed', 'biorxiv', 'arxiv', 'openalex', 'frontiers', 'mdpi' \
             ) \
             )"
        ))
        .await
    }

    async fn list_papers_by_query(
        &self,
        sql: &'static str,
    ) -> Result<Vec<PaperRecord>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let rows = sqlx::query(sql).fetch_all(&mut *connection).await?;
        let mut papers = Vec::with_capacity(rows.len());
        for row in rows {
            papers.push(paper_from_row(&row)?);
        }
        Ok(papers)
    }

    pub async fn keyword_lookup(
        &self,
        normalized: &str,
    ) -> Result<Option<KeywordLookup>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let row = sqlx::query("SELECT id, name FROM keywords WHERE normalized = ?")
            .bind(normalized)
            .fetch_optional(&mut *connection)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let keyword_id: i64 = row.try_get("id")?;
        let name: String = row.try_get("name")?;
        let rows = sqlx::query("SELECT paper_id FROM paper_keywords WHERE keyword_id = ?")
            .bind(keyword_id)
            .fetch_all(&mut *connection)
            .await?;
        let mut paper_ids = BTreeSet::new();
        for row in rows {
            paper_ids.insert(row.try_get("paper_id")?);
        }
        Ok(Some(KeywordLookup { name, paper_ids }))
    }
}
