//! Shared paper alias lookup and recording for collection and library writes.

use sqlx::{Row, SqliteConnection};

use crate::{StorageError, normalize_dedup_doi, normalize_title_key};

pub(crate) async fn find_existing_paper_id(
    connection: &mut SqliteConnection,
    doi_key: &str,
    title_key: &str,
) -> Result<Option<String>, StorageError> {
    if !doi_key.is_empty() {
        let primary: Option<String> =
            sqlx::query_scalar("SELECT id FROM papers WHERE doi = ? COLLATE NOCASE LIMIT 1")
                .bind(doi_key)
                .fetch_optional(&mut *connection)
                .await?;
        if primary.is_some() {
            return Ok(primary);
        }
        let alias: Option<String> = sqlx::query_scalar(
            "SELECT paper_id FROM paper_aliases \
             WHERE alias_type = 'doi' AND alias_key = ? \
             ORDER BY created_at ASC, paper_id ASC LIMIT 1",
        )
        .bind(doi_key)
        .fetch_optional(&mut *connection)
        .await?;
        if alias.is_some() {
            return Ok(alias);
        }
    }
    if title_key.is_empty() {
        return Ok(None);
    }
    let rows = sqlx::query("SELECT id, title FROM papers ORDER BY position ASC, id ASC")
        .fetch_all(&mut *connection)
        .await?;
    for row in rows {
        let title: String = row.try_get("title")?;
        if normalize_title_key(&title) == title_key {
            return Ok(Some(row.try_get("id")?));
        }
    }
    let alias: Option<String> = sqlx::query_scalar(
        "SELECT paper_id FROM paper_aliases \
         WHERE alias_type = 'title' AND alias_key = ? \
         ORDER BY created_at ASC, paper_id ASC LIMIT 1",
    )
    .bind(title_key)
    .fetch_optional(&mut *connection)
    .await?;
    Ok(alias)
}

async fn record_paper_alias(
    connection: &mut SqliteConnection,
    paper_id: &str,
    alias_type: &str,
    raw_key: &str,
    now: &str,
) -> Result<(), StorageError> {
    let key = match alias_type {
        "doi" => normalize_dedup_doi(raw_key),
        "title" => normalize_title_key(raw_key),
        _ => String::new(),
    };
    if key.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT OR IGNORE INTO paper_aliases (paper_id, alias_type, alias_key, created_at) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(paper_id)
    .bind(alias_type)
    .bind(key)
    .bind(now)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub(crate) async fn record_non_primary_aliases(
    connection: &mut SqliteConnection,
    paper_id: &str,
    primary_doi: &str,
    primary_title: &str,
    doi: &str,
    title: &str,
    now: &str,
) -> Result<(), StorageError> {
    let primary_doi_key = normalize_dedup_doi(primary_doi);
    let primary_title_key = normalize_title_key(primary_title);
    if normalize_dedup_doi(doi) != primary_doi_key {
        record_paper_alias(connection, paper_id, "doi", doi, now).await?;
    }
    if normalize_title_key(title) != primary_title_key {
        record_paper_alias(connection, paper_id, "title", title, now).await?;
    }
    Ok(())
}
