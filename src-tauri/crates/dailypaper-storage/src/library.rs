//! Zotero-style library: collections, freeform tags, multiple PDF attachments
//! and manually imported literature metadata.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sqlx::{Row, SqliteConnection};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::collection::{PaperLinkRecord, sync_paper_keywords};
use crate::sql::sqlite_utc_now;
use crate::{FavoriteRecord, PaperRecord, Storage, StorageError};

pub const LIBRARY_MAX_COLLECTION_NAME_CHARS: usize = 80;
pub const LIBRARY_MAX_TAG_CHARS: usize = 64;
pub const LIBRARY_MAX_TAGS_PER_PAPER: usize = 50;
pub const LIBRARY_MAX_PAGE_SIZE: usize = 100;
pub const LIBRARY_DATA_CODE: &str = "文献库导入，尚未核实数据或代码。";
pub const LIBRARY_UNKNOWN_JOURNAL: &str = "Library";

static LIBRARY_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCollection {
    pub id: String,
    pub name: String,
    pub paper_count: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTag {
    pub id: String,
    pub name: String,
    pub paper_count: usize,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAttachment {
    pub id: String,
    pub paper_id: String,
    pub display_name: String,
    pub source_url: String,
    pub kind: String,
    pub size_bytes: i64,
    pub page_count: Option<i64>,
    pub added_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryAttachmentFile {
    pub attachment: LibraryAttachment,
    pub file_name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPaperItem {
    #[serde(flatten)]
    pub paper: PaperRecord,
    pub authors: Vec<String>,
    pub attachments: Vec<LibraryAttachment>,
    pub user_tags: Vec<LibraryTag>,
    pub collection_ids: Vec<String>,
    pub volume: String,
    pub issue: String,
    pub pages: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDuplicateCandidate {
    pub paper: LibraryPaperItem,
    pub match_reasons: Vec<String>,
    pub matched_doi: Option<String>,
    pub matched_title: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPaperMetadata {
    #[serde(default)]
    pub doi: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub journal: String,
    #[serde(default)]
    pub published: String,
    #[serde(default, rename = "abstract")]
    pub abstract_text: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub volume: String,
    #[serde(default)]
    pub issue: String,
    #[serde(default)]
    pub pages: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct LibrarySourceExtra {
    #[serde(default)]
    volume: String,
    #[serde(default)]
    issue: String,
    #[serde(default)]
    pages: String,
}

#[derive(Clone, Debug)]
pub struct LibraryPaperInput {
    pub metadata: LibraryPaperMetadata,
    pub source: String,
    pub source_id: String,
    pub source_url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPaperUpsert {
    pub paper: PaperRecord,
    pub created: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAttachmentInput {
    pub id: String,
    pub paper_id: String,
    pub file_name: String,
    pub display_name: String,
    pub source_url: String,
    pub kind: String,
    pub size_bytes: i64,
    pub page_count: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPage {
    pub items: Vec<LibraryPaperItem>,
    pub collections: Vec<LibraryCollection>,
    pub tags: Vec<LibraryTag>,
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub total_pages: usize,
    pub all_count: usize,
    pub query: String,
    pub collection_id: Option<String>,
    pub tag_id: Option<String>,
    pub sort: String,
    pub ratings: BTreeMap<String, i64>,
    pub ratings_labels: BTreeMap<String, String>,
    pub favorites: Vec<FavoriteRecord>,
}

fn invalid(message: impl Into<String>) -> StorageError {
    StorageError::InvalidValue(message.into())
}

fn digest_hex(value: impl AsRef<[u8]>) -> String {
    Sha1::digest(value.as_ref())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unique_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = LIBRARY_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{}-{nanos}-{counter}", std::process::id());
    format!("{prefix}-{}", &digest_hex(seed)[..16])
}

fn clean_text(value: &str, max_chars: usize) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

fn clean_list(values: &[String], max_items: usize, max_chars: usize) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for raw in values {
        let value = clean_text(raw, max_chars);
        if value.is_empty() {
            continue;
        }
        let key = value.to_lowercase();
        if seen.insert(key) {
            result.push(value);
            if result.len() >= max_items {
                break;
            }
        }
    }
    result
}

pub fn normalize_library_doi(raw: &str) -> Result<String, StorageError> {
    let mut text = raw.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let lower = text.to_ascii_lowercase();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ] {
        if lower.starts_with(prefix) {
            text = &text[prefix.len()..];
            break;
        }
    }
    let normalized = text
        .trim()
        .trim_end_matches(['.', ';', ','])
        .to_ascii_lowercase();
    if !normalized.starts_with("10.") || !normalized.contains('/') {
        return Err(invalid("DOI 格式无效"));
    }
    if normalized.len() > 255 || normalized.contains(char::is_whitespace) {
        return Err(invalid("DOI 格式无效"));
    }
    Ok(normalized)
}

/// Lenient DOI normalization used for duplicate matching: invalid or synthetic
/// identifiers collapse to an empty key instead of failing the import.
pub fn normalize_dedup_doi(raw: &str) -> String {
    normalize_library_doi(raw).unwrap_or_default()
}

/// Normalize a title for duplicate matching: NFKD, drop combining marks,
/// lowercase Unicode alphanumerics and collapse all punctuation/whitespace.
/// Mirrors `dailypaper_collector::normalize_title` so collector keys and
/// storage aliases agree.
pub fn normalize_title_key(raw: &str) -> String {
    let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut output = String::new();
    for ch in cleaned.nfkd() {
        if is_combining_mark(ch) {
            continue;
        }
        for lower in ch.to_lowercase() {
            if lower.is_alphanumeric() {
                output.push(lower);
            } else {
                output.push(' ');
            }
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True when the DOI or journal name indicates a preprint version.
pub fn is_preprint_identifier(doi: &str, journal: &str) -> bool {
    let normalized_doi = normalize_dedup_doi(doi);
    const PREFIXES: [&str; 9] = [
        "10.1101/",
        "10.64898/",
        "10.21203/",
        "10.48550/",
        "10.2139/",
        "10.31234/",
        "10.31219/",
        "10.20944/",
        "10.36227/",
    ];
    if PREFIXES
        .iter()
        .any(|prefix| normalized_doi.starts_with(prefix))
    {
        return true;
    }
    let journal = journal.trim().to_lowercase();
    !journal.is_empty()
        && (journal.contains("biorxiv")
            || journal.contains("medrxiv")
            || journal.contains("arxiv")
            || journal.contains("research square")
            || journal.contains("ssrn")
            || journal.contains("preprint"))
}

fn title_similarity(left: &str, right: &str) -> f64 {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for (row, left_char) in a.iter().enumerate() {
        current[0] = row + 1;
        for (column, right_char) in b.iter().enumerate() {
            let substitution = usize::from(left_char != right_char);
            current[column + 1] = (previous[column + 1] + 1)
                .min(current[column] + 1)
                .min(previous[column] + substitution);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    let distance = previous[b.len()];
    let maximum = a.len().max(b.len());
    1.0 - (distance as f64 / maximum as f64)
}

fn rating_labels() -> BTreeMap<String, String> {
    [
        ("1", "不感兴趣"),
        ("2", "较少关注"),
        ("3", "一般"),
        ("4", "感兴趣"),
        ("5", "很感兴趣"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

fn parse_string_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn parse_links(raw: &str) -> Vec<PaperLinkRecord> {
    serde_json::from_str::<Vec<PaperLinkRecord>>(raw).unwrap_or_default()
}

fn attachment_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<LibraryAttachment, StorageError> {
    Ok(LibraryAttachment {
        id: row.try_get("id")?,
        paper_id: row.try_get("paper_id")?,
        display_name: row.try_get("display_name")?,
        source_url: row.try_get("source_url")?,
        kind: row.try_get("kind")?,
        size_bytes: row.try_get("size_bytes")?,
        page_count: row.try_get("page_count")?,
        added_at: row.try_get("added_at")?,
    })
}

async fn ensure_run(connection: &mut SqliteConnection, now: &str) -> Result<String, StorageError> {
    let date: String = sqlx::query_scalar("SELECT date('now', '+8 hours')")
        .fetch_one(&mut *connection)
        .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO runs \
         (date, label, run_at, window_start, window_end, window_label, \
          summary, conclusion, sources_note, checked_journals_json) \
         VALUES (?, '文献库导入', ?, ?, ?, '文献库', '', '', '', '[]')",
    )
    .bind(&date)
    .bind(now)
    .bind(&date)
    .bind(&date)
    .execute(&mut *connection)
    .await?;
    Ok(date)
}

async fn ensure_journal(
    connection: &mut SqliteConnection,
    journal: &str,
) -> Result<(), StorageError> {
    if journal.trim().is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT OR IGNORE INTO journals (name, tier, position) \
         VALUES (?, 'extended', (SELECT COALESCE(MAX(position), -1) + 1 FROM journals))",
    )
    .bind(journal)
    .execute(&mut *connection)
    .await?;
    Ok(())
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

async fn next_paper_id(
    connection: &mut SqliteConnection,
    doi: &str,
) -> Result<String, StorageError> {
    if doi.is_empty() {
        loop {
            let candidate = unique_id("lib");
            if !paper_exists(&mut *connection, &candidate).await? {
                return Ok(candidate);
            }
        }
    }
    let base = format!("lib-{}", &digest_hex(doi)[..16]);
    let mut candidate = base.clone();
    let mut suffix = 1u32;
    while paper_exists(&mut *connection, &candidate).await? {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }
    Ok(candidate)
}

async fn upsert_source(
    connection: &mut SqliteConnection,
    paper_id: &str,
    input: &LibraryPaperInput,
    metadata: &LibraryPaperMetadata,
    now: &str,
    overwrite_existing_extra: bool,
) -> Result<(), StorageError> {
    let source = if input.source.trim().is_empty() {
        "library"
    } else {
        input.source.trim()
    };
    let source_id = if input.source_id.trim().is_empty() {
        if metadata.doi.trim().is_empty() {
            paper_id
        } else {
            metadata.doi.trim()
        }
    } else {
        input.source_id.trim()
    };
    let source_url = if input.source_url.trim().is_empty() {
        metadata.url.as_deref().unwrap_or("")
    } else {
        input.source_url.trim()
    };
    let authors = serde_json::to_string(&metadata.authors)?;
    let keywords = serde_json::to_string(&metadata.keywords)?;
    let extra = serde_json::to_string(&LibrarySourceExtra {
        volume: metadata.volume.trim().chars().take(80).collect(),
        issue: metadata.issue.trim().chars().take(80).collect(),
        pages: metadata.pages.trim().chars().take(80).collect(),
    })?;
    sqlx::query(
        "INSERT INTO paper_sources \
         (paper_id, source, source_id, source_url, published, journal, issn, \
          authors_json, keywords_json, extra_json, fetched_at) \
         VALUES (?, ?, ?, ?, ?, ?, '', ?, ?, ?, ?) \
         ON CONFLICT(paper_id, source, source_id) DO UPDATE SET \
         source_url = excluded.source_url, published = excluded.published, \
         journal = excluded.journal, authors_json = excluded.authors_json, \
         keywords_json = excluded.keywords_json, extra_json = excluded.extra_json, \
         fetched_at = excluded.fetched_at",
    )
    .bind(paper_id)
    .bind(source)
    .bind(source_id)
    .bind(source_url)
    .bind(&metadata.published)
    .bind(&metadata.journal)
    .bind(authors)
    .bind(keywords)
    .bind(&extra)
    .bind(now)
    .execute(&mut *connection)
    .await?;
    if overwrite_existing_extra {
        sqlx::query("UPDATE paper_sources SET extra_json = ? WHERE paper_id = ?")
            .bind(&extra)
            .bind(paper_id)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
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

async fn record_non_primary_aliases(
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

async fn find_existing_paper_id(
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

async fn ensure_library_member(
    connection: &mut SqliteConnection,
    paper_id: &str,
    now: &str,
) -> Result<(), StorageError> {
    sqlx::query("INSERT OR IGNORE INTO library_papers (paper_id, added_at) VALUES (?, ?)")
        .bind(paper_id)
        .bind(now)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

impl Storage {
    pub async fn library_collections(&self) -> Result<Vec<LibraryCollection>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT c.id, c.name, c.created_at, c.updated_at, \
             (SELECT COUNT(*) FROM library_collection_papers cp WHERE cp.collection_id = c.id) AS paper_count \
             FROM library_collections c \
             ORDER BY c.created_at ASC, c.name COLLATE NOCASE ASC",
        )
        .fetch_all(&pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let paper_count: i64 = row.try_get("paper_count")?;
                Ok(LibraryCollection {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    paper_count: usize::try_from(paper_count.max(0)).unwrap_or(0),
                    created_at: row.try_get("created_at")?,
                    updated_at: row.try_get("updated_at")?,
                })
            })
            .collect()
    }

    pub async fn create_library_collection(
        &self,
        name: &str,
    ) -> Result<LibraryCollection, StorageError> {
        let name = clean_text(name, LIBRARY_MAX_COLLECTION_NAME_CHARS);
        if name.is_empty() {
            return Err(invalid("分组名称不能为空"));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM library_collections WHERE name = ? COLLATE NOCASE LIMIT 1",
        )
        .bind(&name)
        .fetch_optional(&mut *transaction)
        .await?;
        if exists.is_some() {
            return Err(invalid("分组名称已存在"));
        }
        let id = unique_id("col");
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO library_collections (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(&now)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(LibraryCollection {
            id,
            name,
            paper_count: 0,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn rename_library_collection(
        &self,
        collection_id: &str,
        name: &str,
    ) -> Result<LibraryCollection, StorageError> {
        let name = clean_text(name, LIBRARY_MAX_COLLECTION_NAME_CHARS);
        if collection_id.trim().is_empty() {
            return Err(invalid("分组 ID 无效"));
        }
        if name.is_empty() {
            return Err(invalid("分组名称不能为空"));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM library_collections WHERE id = ? LIMIT 1")
                .bind(collection_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if exists.is_none() {
            return Err(invalid("分组不存在"));
        }
        let duplicate: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM library_collections WHERE name = ? COLLATE NOCASE AND id <> ? LIMIT 1",
        )
        .bind(&name)
        .bind(collection_id)
        .fetch_optional(&mut *transaction)
        .await?;
        if duplicate.is_some() {
            return Err(invalid("分组名称已存在"));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE library_collections SET name = ?, updated_at = ? WHERE id = ?")
            .bind(&name)
            .bind(&now)
            .bind(collection_id)
            .execute(&mut *transaction)
            .await?;
        let paper_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM library_collection_papers WHERE collection_id = ?",
        )
        .bind(collection_id)
        .fetch_one(&mut *transaction)
        .await?;
        let created_at: String =
            sqlx::query_scalar("SELECT created_at FROM library_collections WHERE id = ?")
                .bind(collection_id)
                .fetch_one(&mut *transaction)
                .await?;
        transaction.commit().await?;
        Ok(LibraryCollection {
            id: collection_id.to_owned(),
            name,
            paper_count: usize::try_from(paper_count.max(0)).unwrap_or(0),
            created_at,
            updated_at: now,
        })
    }

    pub async fn delete_library_collection(&self, collection_id: &str) -> Result<(), StorageError> {
        let pool = self.pool();
        let result = sqlx::query("DELETE FROM library_collections WHERE id = ?")
            .bind(collection_id)
            .execute(&pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(invalid("分组不存在"));
        }
        Ok(())
    }

    pub async fn add_library_paper(&self, paper_id: &str) -> Result<(), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(invalid(format!("未知的论文 id：'{paper_id}'")));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        ensure_library_member(&mut transaction, paper_id, &now).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn add_library_paper_to_collection(
        &self,
        paper_id: &str,
        collection_id: &str,
    ) -> Result<Vec<String>, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(invalid(format!("未知的论文 id：'{paper_id}'")));
        }
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM library_collections WHERE id = ? LIMIT 1")
                .bind(collection_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if exists.is_none() {
            return Err(invalid("分组不存在"));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        ensure_library_member(&mut transaction, paper_id, &now).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO library_collection_papers (collection_id, paper_id, added_at) \
             VALUES (?, ?, ?)",
        )
        .bind(collection_id)
        .bind(paper_id)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.library_collection_ids_for_paper(paper_id).await
    }

    pub async fn library_collection_ids_for_paper(
        &self,
        paper_id: &str,
    ) -> Result<Vec<String>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT cp.collection_id FROM library_collection_papers cp \
             JOIN library_collections c ON c.id = cp.collection_id \
             WHERE cp.paper_id = ? ORDER BY c.created_at ASC, c.name COLLATE NOCASE ASC",
        )
        .bind(paper_id)
        .fetch_all(&pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                row.try_get::<String, _>("collection_id")
                    .map_err(StorageError::from)
            })
            .collect()
    }

    pub async fn set_library_paper_collections(
        &self,
        paper_id: &str,
        collection_ids: &[String],
    ) -> Result<Vec<String>, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(invalid(format!("未知的论文 id：'{paper_id}'")));
        }
        let mut unique_ids = Vec::new();
        let mut seen = BTreeSet::new();
        for raw in collection_ids {
            let id = raw.trim();
            if id.is_empty() || !seen.insert(id.to_owned()) {
                continue;
            }
            let exists: Option<i64> =
                sqlx::query_scalar("SELECT 1 FROM library_collections WHERE id = ? LIMIT 1")
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?;
            if exists.is_none() {
                return Err(invalid("分组不存在"));
            }
            unique_ids.push(id.to_owned());
        }
        sqlx::query("DELETE FROM library_collection_papers WHERE paper_id = ?")
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        if !unique_ids.is_empty() {
            ensure_library_member(&mut transaction, paper_id, &now).await?;
        }
        for id in &unique_ids {
            sqlx::query(
                "INSERT INTO library_collection_papers (collection_id, paper_id, added_at) \
                 VALUES (?, ?, ?)",
            )
            .bind(id)
            .bind(paper_id)
            .bind(&now)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(unique_ids)
    }

    pub async fn library_tags(&self) -> Result<Vec<LibraryTag>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT t.id, t.name, t.created_at, \
             (SELECT COUNT(*) FROM library_paper_tags pt WHERE pt.tag_id = t.id) AS paper_count \
             FROM library_tags t \
             ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .fetch_all(&pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let paper_count: i64 = row.try_get("paper_count")?;
                Ok(LibraryTag {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    paper_count: usize::try_from(paper_count.max(0)).unwrap_or(0),
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect()
    }

    pub async fn set_library_paper_tags(
        &self,
        paper_id: &str,
        tags: &[String],
    ) -> Result<Vec<LibraryTag>, StorageError> {
        let cleaned = clean_list(tags, LIBRARY_MAX_TAGS_PER_PAPER, LIBRARY_MAX_TAG_CHARS);
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(invalid(format!("未知的论文 id：'{paper_id}'")));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        if !cleaned.is_empty() {
            ensure_library_member(&mut transaction, paper_id, &now).await?;
        }
        sqlx::query("DELETE FROM library_paper_tags WHERE paper_id = ?")
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        let mut assigned_ids = Vec::new();
        for name in &cleaned {
            let existing_id: Option<String> = sqlx::query_scalar(
                "SELECT id FROM library_tags WHERE name = ? COLLATE NOCASE LIMIT 1",
            )
            .bind(name)
            .fetch_optional(&mut *transaction)
            .await?;
            let tag_id = match existing_id {
                Some(id) => id,
                None => {
                    let id = unique_id("tag");
                    sqlx::query("INSERT INTO library_tags (id, name, created_at) VALUES (?, ?, ?)")
                        .bind(&id)
                        .bind(name)
                        .bind(&now)
                        .execute(&mut *transaction)
                        .await?;
                    id
                }
            };
            sqlx::query(
                "INSERT INTO library_paper_tags (paper_id, tag_id, added_at) VALUES (?, ?, ?)",
            )
            .bind(paper_id)
            .bind(&tag_id)
            .bind(&now)
            .execute(&mut *transaction)
            .await?;
            assigned_ids.push(tag_id);
        }
        sqlx::query(
            "DELETE FROM library_tags WHERE id NOT IN (SELECT DISTINCT tag_id FROM library_paper_tags)",
        )
        .execute(&mut *transaction)
        .await?;
        let mut result = Vec::with_capacity(assigned_ids.len());
        for tag_id in assigned_ids {
            let row = sqlx::query(
                "SELECT t.id, t.name, t.created_at, \
                 (SELECT COUNT(*) FROM library_paper_tags pt WHERE pt.tag_id = t.id) AS paper_count \
                 FROM library_tags t WHERE t.id = ?",
            )
            .bind(&tag_id)
            .fetch_optional(&mut *transaction)
            .await?;
            if let Some(row) = row {
                let paper_count: i64 = row.try_get("paper_count")?;
                result.push(LibraryTag {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    paper_count: usize::try_from(paper_count.max(0)).unwrap_or(0),
                    created_at: row.try_get("created_at")?,
                });
            }
        }
        result.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.id.cmp(&right.id))
        });
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn delete_library_tag(&self, tag_id: &str) -> Result<(), StorageError> {
        let pool = self.pool();
        let result = sqlx::query("DELETE FROM library_tags WHERE id = ?")
            .bind(tag_id)
            .execute(&pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(invalid("标签不存在"));
        }
        Ok(())
    }

    pub async fn add_library_attachment(
        &self,
        input: &LibraryAttachmentInput,
    ) -> Result<LibraryAttachment, StorageError> {
        let id = input.id.trim();
        let paper_id = input.paper_id.trim();
        let file_name = input.file_name.trim();
        let display_name = clean_text(&input.display_name, 255);
        let kind = input.kind.trim();
        if id.is_empty() || id.len() > 120 {
            return Err(invalid("PDF 附件 ID 无效"));
        }
        if paper_id.is_empty() {
            return Err(invalid("论文 ID 不能为空"));
        }
        if file_name.is_empty() || file_name.contains(['/', '\\']) {
            return Err(invalid("PDF 文件名无效"));
        }
        if display_name.is_empty() {
            return Err(invalid("PDF 显示名称不能为空"));
        }
        if !matches!(kind, "uploaded" | "downloaded") {
            return Err(invalid("PDF 来源类型无效"));
        }
        if input.size_bytes < 0 {
            return Err(invalid("PDF 大小不能为负数"));
        }
        if let Some(page_count) = input.page_count
            && page_count < 0
        {
            return Err(invalid("PDF 页数不能为负数"));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(invalid(format!("未知的论文 id：'{paper_id}'")));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        ensure_library_member(&mut transaction, paper_id, &now).await?;
        let source_url = input.source_url.trim();
        sqlx::query(
            "INSERT INTO library_attachments \
             (id, paper_id, file_name, display_name, source_url, kind, size_bytes, page_count, added_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(paper_id)
        .bind(file_name)
        .bind(&display_name)
        .bind(source_url)
        .bind(kind)
        .bind(input.size_bytes)
        .bind(input.page_count)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(LibraryAttachment {
            id: id.to_owned(),
            paper_id: paper_id.to_owned(),
            display_name,
            source_url: source_url.to_owned(),
            kind: kind.to_owned(),
            size_bytes: input.size_bytes,
            page_count: input.page_count,
            added_at: now,
        })
    }

    pub async fn library_attachments_for_paper(
        &self,
        paper_id: &str,
    ) -> Result<Vec<LibraryAttachment>, StorageError> {
        let pool = self.pool();
        let rows = sqlx::query(
            "SELECT id, paper_id, display_name, source_url, kind, size_bytes, page_count, added_at \
             FROM library_attachments WHERE paper_id = ? ORDER BY added_at ASC, id ASC",
        )
        .bind(paper_id)
        .fetch_all(&pool)
        .await?;
        rows.iter().map(attachment_from_row).collect()
    }

    pub async fn library_attachment_file(
        &self,
        attachment_id: &str,
    ) -> Result<Option<LibraryAttachmentFile>, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT id, paper_id, file_name, display_name, source_url, kind, size_bytes, page_count, added_at \
             FROM library_attachments WHERE id = ?",
        )
        .bind(attachment_id)
        .fetch_optional(&pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(LibraryAttachmentFile {
            attachment: attachment_from_row(&row)?,
            file_name: row.try_get("file_name")?,
        }))
    }

    pub async fn remove_library_attachment(
        &self,
        attachment_id: &str,
    ) -> Result<Option<LibraryAttachmentFile>, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let row = sqlx::query(
            "SELECT id, paper_id, file_name, display_name, source_url, kind, size_bytes, page_count, added_at \
             FROM library_attachments WHERE id = ?",
        )
        .bind(attachment_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let file_name: String = row.try_get("file_name")?;
        let attachment = attachment_from_row(&row)?;
        sqlx::query("DELETE FROM library_attachments WHERE id = ?")
            .bind(attachment_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(Some(LibraryAttachmentFile {
            attachment,
            file_name,
        }))
    }

    pub async fn upsert_library_paper(
        &self,
        input: LibraryPaperInput,
    ) -> Result<LibraryPaperUpsert, StorageError> {
        self.upsert_library_paper_with_options(input, false).await
    }

    pub async fn upsert_library_paper_with_options(
        &self,
        input: LibraryPaperInput,
        force_new: bool,
    ) -> Result<LibraryPaperUpsert, StorageError> {
        let mut metadata = input.metadata.clone();
        metadata.authors = clean_list(&metadata.authors, 200, 160);
        metadata.keywords = clean_list(&metadata.keywords, 80, 80);
        let title = clean_text(&metadata.title, 500);
        if title.is_empty() {
            return Err(invalid("论文标题不能为空"));
        }
        let input_doi = normalize_library_doi(&metadata.doi)?;
        let keywords = metadata.keywords.clone();
        let journal_input = clean_text(&metadata.journal, 200);
        let published_input = metadata
            .published
            .trim()
            .chars()
            .take(32)
            .collect::<String>();
        let abstract_text = metadata
            .abstract_text
            .as_deref()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let url = metadata
            .url
            .as_deref()
            .map(str::trim)
            .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
            .map(ToOwned::to_owned);
        let doi_key = normalize_dedup_doi(&input_doi);
        let title_key = normalize_title_key(&title);

        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let existing_id = if force_new {
            if !input_doi.is_empty() {
                let collision: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM papers WHERE doi = ? COLLATE NOCASE LIMIT 1",
                )
                .bind(&input_doi)
                .fetch_optional(&mut *transaction)
                .await?;
                if collision.is_some() {
                    return Err(invalid("相同 DOI 的论文已存在，无法作为新论文添加"));
                }
            }
            None
        } else {
            find_existing_paper_id(&mut transaction, &doi_key, &title_key).await?
        };
        let mut overwrite_existing_extra = false;
        let (paper_id, created) = if let Some(existing_id) = existing_id {
            let row = sqlx::query(
                "SELECT id, title, journal, published, abstract, data_code, links_json, tags_json, doi \
                 FROM papers WHERE id = ? LIMIT 1",
            )
            .bind(&existing_id)
            .fetch_optional(&mut *transaction)
            .await?
            .ok_or_else(|| invalid("匹配的论文不存在"))?;
            let paper_id: String = row.try_get("id")?;
            let existing_title: String = row.try_get("title")?;
            let existing_journal: String = row.try_get("journal")?;
            let existing_published: String = row.try_get("published")?;
            let existing_abstract: Option<String> = row.try_get("abstract")?;
            let existing_data_code: String = row.try_get("data_code")?;
            let existing_links: String = row.try_get("links_json")?;
            let existing_tags: String = row.try_get("tags_json")?;
            let existing_doi: String = row.try_get("doi")?;
            let existing_preprint = is_preprint_identifier(&existing_doi, &existing_journal);
            let incoming_preprint = is_preprint_identifier(&input_doi, &journal_input);
            let is_downgrade = !existing_preprint && incoming_preprint;
            let replace_content = existing_data_code == LIBRARY_DATA_CODE && !is_downgrade;
            let journal_override = existing_preprint && !incoming_preprint && !input_doi.is_empty();
            let overwrite = replace_content || journal_override;
            overwrite_existing_extra = overwrite;

            let mut next_doi = existing_doi.clone();
            if overwrite && !input_doi.is_empty() && !input_doi.eq_ignore_ascii_case(&existing_doi)
            {
                let collision: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM papers WHERE doi = ? COLLATE NOCASE AND id <> ? LIMIT 1",
                )
                .bind(&input_doi)
                .bind(&paper_id)
                .fetch_optional(&mut *transaction)
                .await?;
                if collision.is_none() {
                    next_doi = input_doi.clone();
                }
            }
            let next_title = if overwrite || existing_title.trim().is_empty() {
                title.clone()
            } else {
                existing_title.clone()
            };
            let next_journal = if !journal_input.is_empty()
                && (overwrite
                    || existing_journal == LIBRARY_UNKNOWN_JOURNAL
                    || existing_journal.trim().is_empty())
            {
                journal_input.clone()
            } else {
                existing_journal.clone()
            };
            let next_published = if !published_input.is_empty()
                && (overwrite || existing_published.trim().is_empty())
            {
                published_input.clone()
            } else {
                existing_published.clone()
            };
            let next_abstract = if abstract_text.is_some()
                && (overwrite
                    || existing_abstract
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty())
            {
                abstract_text.clone()
            } else {
                existing_abstract.clone()
            };
            let mut links = parse_links(&existing_links);
            if let Some(url) = &url
                && !links.iter().any(|link| link.url == *url)
            {
                links.push(PaperLinkRecord {
                    label: "原文".to_owned(),
                    url: url.clone(),
                });
            }
            let existing_tags_vec = parse_string_list(&existing_tags);
            let next_tags = if overwrite && !keywords.is_empty() {
                keywords.clone()
            } else {
                existing_tags_vec.clone()
            };
            ensure_journal(&mut transaction, &next_journal).await?;
            let links_json = serde_json::to_string(&links)?;
            let tags_json = serde_json::to_string(&next_tags)?;
            sqlx::query(
                "UPDATE papers SET title = ?, journal = ?, published = ?, abstract = ?, \
                 doi = ?, links_json = ?, tags_json = ? WHERE id = ?",
            )
            .bind(&next_title)
            .bind(&next_journal)
            .bind(&next_published)
            .bind(&next_abstract)
            .bind(&next_doi)
            .bind(&links_json)
            .bind(&tags_json)
            .bind(&paper_id)
            .execute(&mut *transaction)
            .await?;
            if next_tags != existing_tags_vec {
                sync_paper_keywords(&mut transaction, &paper_id, &next_tags).await?;
            }
            record_non_primary_aliases(
                &mut transaction,
                &paper_id,
                &next_doi,
                &next_title,
                &existing_doi,
                &existing_title,
                &now,
            )
            .await?;
            record_non_primary_aliases(
                &mut transaction,
                &paper_id,
                &next_doi,
                &next_title,
                &input_doi,
                &title,
                &now,
            )
            .await?;
            (paper_id, false)
        } else {
            let mut doi = input_doi.clone();
            let paper_id = next_paper_id(&mut transaction, &doi).await?;
            if doi.is_empty() {
                doi = format!("local:{paper_id}");
            }
            let date = ensure_run(&mut transaction, &now).await?;
            let journal = if journal_input.is_empty() {
                LIBRARY_UNKNOWN_JOURNAL.to_owned()
            } else {
                journal_input.clone()
            };
            ensure_journal(&mut transaction, &journal).await?;
            let published = if published_input.is_empty() {
                date.clone()
            } else {
                published_input.clone()
            };
            let position: i64 =
                sqlx::query_scalar("SELECT COALESCE(MAX(position), -1) + 1 FROM papers")
                    .fetch_one(&mut *transaction)
                    .await?;
            let links = url
                .as_ref()
                .map(|url| {
                    vec![PaperLinkRecord {
                        label: "原文".to_owned(),
                        url: url.clone(),
                    }]
                })
                .unwrap_or_default();
            let links_json = serde_json::to_string(&links)?;
            let tags_json = serde_json::to_string(&keywords)?;
            sqlx::query(
                "INSERT INTO papers \
                 (id, run_date, position, published, journal, journal_group, title, short_title, \
                  doi, method, contribution, data_code, availability, links_json, tags_json, \
                  abstract, pool_only, pdf_url, oa_url, pdf_checked_at, pool_added_at) \
                 VALUES (?, ?, ?, ?, ?, 'extended', ?, NULL, ?, '', '', ?, 'unverified', ?, ?, ?, 1, NULL, NULL, NULL, ?)",
            )
            .bind(&paper_id)
            .bind(&date)
            .bind(position)
            .bind(&published)
            .bind(&journal)
            .bind(&title)
            .bind(&doi)
            .bind(LIBRARY_DATA_CODE)
            .bind(&links_json)
            .bind(&tags_json)
            .bind(&abstract_text)
            .bind(&now)
            .execute(&mut *transaction)
            .await?;
            sync_paper_keywords(&mut transaction, &paper_id, &keywords).await?;
            (paper_id, true)
        };
        ensure_library_member(&mut transaction, &paper_id, &now).await?;
        upsert_source(
            &mut transaction,
            &paper_id,
            &input,
            &metadata,
            &now,
            overwrite_existing_extra,
        )
        .await?;
        transaction.commit().await?;

        let paper = self
            .list_papers()
            .await?
            .into_iter()
            .find(|paper| paper.id == paper_id)
            .ok_or_else(|| invalid("论文写入后无法读取"))?;
        Ok(LibraryPaperUpsert { paper, created })
    }

    /// Update an existing paper's metadata from a user-confirmed replacement
    /// PDF. Non-empty incoming fields win; old DOI/title remain as aliases.
    pub async fn update_library_paper_metadata(
        &self,
        paper_id: &str,
        input: LibraryPaperInput,
    ) -> Result<LibraryPaperUpsert, StorageError> {
        let mut metadata = input.metadata.clone();
        metadata.authors = clean_list(&metadata.authors, 200, 160);
        metadata.keywords = clean_list(&metadata.keywords, 80, 80);
        let title_input = clean_text(&metadata.title, 500);
        let journal_input = clean_text(&metadata.journal, 200);
        let published_input = metadata
            .published
            .trim()
            .chars()
            .take(32)
            .collect::<String>();
        let abstract_input = metadata
            .abstract_text
            .as_deref()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let url = metadata
            .url
            .as_deref()
            .map(str::trim)
            .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
            .map(ToOwned::to_owned);
        let doi_input = if metadata.doi.trim().is_empty() {
            String::new()
        } else {
            normalize_library_doi(&metadata.doi)?
        };
        let keywords = metadata.keywords.clone();

        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let row = sqlx::query(
            "SELECT id, title, journal, published, abstract, links_json, tags_json, doi \
             FROM papers WHERE id = ? LIMIT 1",
        )
        .bind(paper_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or_else(|| invalid("论文不存在"))?;
        let existing_title: String = row.try_get("title")?;
        let existing_journal: String = row.try_get("journal")?;
        let existing_published: String = row.try_get("published")?;
        let existing_abstract: Option<String> = row.try_get("abstract")?;
        let existing_links: String = row.try_get("links_json")?;
        let existing_tags: String = row.try_get("tags_json")?;
        let existing_doi: String = row.try_get("doi")?;

        let mut next_doi = existing_doi.clone();
        if !doi_input.is_empty() && !doi_input.eq_ignore_ascii_case(&existing_doi) {
            let collision: Option<String> = sqlx::query_scalar(
                "SELECT id FROM papers WHERE doi = ? COLLATE NOCASE AND id <> ? LIMIT 1",
            )
            .bind(&doi_input)
            .bind(paper_id)
            .fetch_optional(&mut *transaction)
            .await?;
            if collision.is_none() {
                next_doi = doi_input.clone();
            }
        }
        let next_title = if title_input.is_empty() {
            existing_title.clone()
        } else {
            title_input.clone()
        };
        let next_journal = if journal_input.is_empty() {
            existing_journal.clone()
        } else {
            journal_input.clone()
        };
        let next_published = if published_input.is_empty() {
            existing_published.clone()
        } else {
            published_input.clone()
        };
        let next_abstract = abstract_input.clone().or_else(|| existing_abstract.clone());
        let mut links = parse_links(&existing_links);
        if let Some(url) = &url
            && !links.iter().any(|link| link.url == *url)
        {
            links.push(PaperLinkRecord {
                label: "原文".to_owned(),
                url: url.clone(),
            });
        }
        let existing_tags_vec = parse_string_list(&existing_tags);
        let next_tags = if keywords.is_empty() {
            existing_tags_vec.clone()
        } else {
            keywords.clone()
        };
        ensure_journal(&mut transaction, &next_journal).await?;
        let links_json = serde_json::to_string(&links)?;
        let tags_json = serde_json::to_string(&next_tags)?;
        sqlx::query(
            "UPDATE papers SET title = ?, journal = ?, published = ?, abstract = ?, \
             doi = ?, links_json = ?, tags_json = ? WHERE id = ?",
        )
        .bind(&next_title)
        .bind(&next_journal)
        .bind(&next_published)
        .bind(&next_abstract)
        .bind(&next_doi)
        .bind(&links_json)
        .bind(&tags_json)
        .bind(paper_id)
        .execute(&mut *transaction)
        .await?;
        if next_tags != existing_tags_vec {
            sync_paper_keywords(&mut transaction, paper_id, &next_tags).await?;
        }
        ensure_library_member(&mut transaction, paper_id, &now).await?;
        record_non_primary_aliases(
            &mut transaction,
            paper_id,
            &next_doi,
            &next_title,
            &existing_doi,
            &existing_title,
            &now,
        )
        .await?;
        record_non_primary_aliases(
            &mut transaction,
            paper_id,
            &next_doi,
            &next_title,
            &doi_input,
            &title_input,
            &now,
        )
        .await?;
        upsert_source(&mut transaction, paper_id, &input, &metadata, &now, true).await?;
        transaction.commit().await?;

        let paper = self
            .list_papers()
            .await?
            .into_iter()
            .find(|paper| paper.id == paper_id)
            .ok_or_else(|| invalid("论文写入后无法读取"))?;
        Ok(LibraryPaperUpsert {
            paper,
            created: false,
        })
    }

    pub async fn find_library_duplicates(
        &self,
        metadata: &LibraryPaperMetadata,
    ) -> Result<Vec<LibraryDuplicateCandidate>, StorageError> {
        let incoming_doi = normalize_dedup_doi(&metadata.doi);
        let incoming_title = normalize_title_key(&metadata.title);
        if incoming_doi.is_empty() && incoming_title.is_empty() {
            return Ok(Vec::new());
        }
        let pool = self.pool();
        let membership_rows = sqlx::query("SELECT paper_id, added_at FROM library_papers")
            .fetch_all(&pool)
            .await?;
        let mut membership: HashMap<String, String> = HashMap::new();
        for row in membership_rows {
            membership.insert(row.try_get("paper_id")?, row.try_get("added_at")?);
        }
        if membership.is_empty() {
            return Ok(Vec::new());
        }
        let mut alias_dois: HashMap<String, Vec<String>> = HashMap::new();
        let mut alias_titles: HashMap<String, Vec<String>> = HashMap::new();
        let alias_rows = sqlx::query(
            "SELECT paper_id, alias_type, alias_key FROM paper_aliases ORDER BY created_at ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in alias_rows {
            let paper_id: String = row.try_get("paper_id")?;
            if !membership.contains_key(&paper_id) {
                continue;
            }
            let alias_type: String = row.try_get("alias_type")?;
            let alias_key: String = row.try_get("alias_key")?;
            match alias_type.as_str() {
                "doi" => alias_dois.entry(paper_id).or_default().push(alias_key),
                "title" => alias_titles.entry(paper_id).or_default().push(alias_key),
                _ => {}
            }
        }
        let mut papers = self.list_papers().await?;
        papers.retain(|paper| membership.contains_key(&paper.id));

        type MatchedDuplicate = (
            PaperRecord,
            BTreeSet<String>,
            Option<String>,
            Option<String>,
            bool,
        );
        let mut matched: Vec<MatchedDuplicate> = Vec::new();
        for paper in papers {
            let mut reasons: BTreeSet<String> = BTreeSet::new();
            let mut matched_doi = None;
            let mut matched_title = None;
            let paper_doi = normalize_dedup_doi(&paper.doi);
            let mut dois = vec![paper_doi.clone()];
            if let Some(values) = alias_dois.get(&paper.id) {
                dois.extend(values.iter().cloned());
            }
            if !incoming_doi.is_empty() && dois.iter().any(|value| value == &incoming_doi) {
                reasons.insert("doi".to_owned());
                matched_doi = Some(if paper_doi.is_empty() {
                    incoming_doi.clone()
                } else {
                    paper.doi.clone()
                });
            }
            let paper_title = normalize_title_key(&paper.title);
            let mut titles = vec![paper_title.clone()];
            if let Some(values) = alias_titles.get(&paper.id) {
                titles.extend(values.iter().cloned());
            }
            if !incoming_title.is_empty() {
                let mut best_similarity = 0.0f64;
                for candidate_title in &titles {
                    if candidate_title.is_empty() {
                        continue;
                    }
                    if candidate_title == &incoming_title {
                        reasons.insert("title".to_owned());
                        matched_title = Some(paper.title.clone());
                        break;
                    }
                    if incoming_title.chars().count() >= 16 && candidate_title.chars().count() >= 16
                    {
                        let similarity = title_similarity(candidate_title, &incoming_title);
                        if similarity >= 0.92 && similarity > best_similarity {
                            best_similarity = similarity;
                            matched_title = Some(paper.title.clone());
                        }
                    }
                }
                if best_similarity >= 0.92 && !reasons.contains("title") {
                    reasons.insert("similarTitle".to_owned());
                }
            }
            if reasons.is_empty() {
                continue;
            }
            let strong = reasons.contains("doi") || reasons.contains("title");
            matched.push((paper, reasons, matched_doi, matched_title, strong));
        }
        if matched.is_empty() {
            return Ok(Vec::new());
        }
        let matched_ids: BTreeSet<String> =
            matched.iter().map(|(paper, ..)| paper.id.clone()).collect();
        let mut authors_by_paper: HashMap<String, Vec<String>> = HashMap::new();
        let mut extra_by_paper: HashMap<String, LibrarySourceExtra> = HashMap::new();
        let source_rows = sqlx::query(
            "SELECT paper_id, authors_json, extra_json FROM paper_sources \
             ORDER BY paper_id ASC, source ASC, source_id ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in source_rows {
            let paper_id: String = row.try_get("paper_id")?;
            if !matched_ids.contains(&paper_id) {
                continue;
            }
            let authors = parse_string_list(&row.try_get::<String, _>("authors_json")?);
            if !authors.is_empty() {
                authors_by_paper.entry(paper_id.clone()).or_insert(authors);
            }
            let raw_extra: String = row.try_get("extra_json").unwrap_or_default();
            if let Ok(extra) = serde_json::from_str::<LibrarySourceExtra>(&raw_extra) {
                let entry = extra_by_paper.entry(paper_id).or_default();
                if entry.volume.is_empty() {
                    entry.volume = extra.volume;
                }
                if entry.issue.is_empty() {
                    entry.issue = extra.issue;
                }
                if entry.pages.is_empty() {
                    entry.pages = extra.pages;
                }
            }
        }
        let mut attachments_by_paper: HashMap<String, Vec<LibraryAttachment>> = HashMap::new();
        let attachment_rows = sqlx::query(
            "SELECT id, paper_id, display_name, source_url, kind, size_bytes, page_count, added_at \
             FROM library_attachments ORDER BY added_at ASC, id ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in attachment_rows {
            let attachment = attachment_from_row(&row)?;
            if matched_ids.contains(&attachment.paper_id) {
                attachments_by_paper
                    .entry(attachment.paper_id.clone())
                    .or_default()
                    .push(attachment);
            }
        }
        let all_tags = self.library_tags().await?;
        let tag_by_id: HashMap<String, LibraryTag> = all_tags
            .into_iter()
            .map(|tag| (tag.id.clone(), tag))
            .collect();
        let mut tags_by_paper: HashMap<String, Vec<LibraryTag>> = HashMap::new();
        let tag_rows = sqlx::query(
            "SELECT pt.paper_id, pt.tag_id FROM library_paper_tags pt \
             JOIN library_tags t ON t.id = pt.tag_id \
             ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in tag_rows {
            let paper_id: String = row.try_get("paper_id")?;
            if !matched_ids.contains(&paper_id) {
                continue;
            }
            let tag_id: String = row.try_get("tag_id")?;
            if let Some(tag) = tag_by_id.get(&tag_id) {
                tags_by_paper.entry(paper_id).or_default().push(tag.clone());
            }
        }
        let mut collections_by_paper: HashMap<String, Vec<String>> = HashMap::new();
        let collection_rows = sqlx::query(
            "SELECT cp.paper_id, cp.collection_id FROM library_collection_papers cp \
             JOIN library_collections c ON c.id = cp.collection_id \
             ORDER BY c.created_at ASC, c.name COLLATE NOCASE ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in collection_rows {
            let paper_id: String = row.try_get("paper_id")?;
            if !matched_ids.contains(&paper_id) {
                continue;
            }
            collections_by_paper
                .entry(paper_id)
                .or_default()
                .push(row.try_get("collection_id")?);
        }

        let mut candidates: Vec<(bool, LibraryDuplicateCandidate)> = matched
            .into_iter()
            .map(|(paper, reasons, matched_doi, matched_title, strong)| {
                let extra = extra_by_paper.get(&paper.id).cloned().unwrap_or_default();
                let item = LibraryPaperItem {
                    authors: authors_by_paper.get(&paper.id).cloned().unwrap_or_default(),
                    attachments: attachments_by_paper
                        .get(&paper.id)
                        .cloned()
                        .unwrap_or_default(),
                    user_tags: tags_by_paper.get(&paper.id).cloned().unwrap_or_default(),
                    collection_ids: collections_by_paper
                        .get(&paper.id)
                        .cloned()
                        .unwrap_or_default(),
                    volume: extra.volume,
                    issue: extra.issue,
                    pages: extra.pages,
                    paper,
                };
                (
                    strong,
                    LibraryDuplicateCandidate {
                        paper: item,
                        match_reasons: reasons.into_iter().collect(),
                        matched_doi,
                        matched_title,
                    },
                )
            })
            .collect();
        candidates.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| {
                    left.1
                        .paper
                        .paper
                        .title
                        .to_lowercase()
                        .cmp(&right.1.paper.paper.title.to_lowercase())
                })
                .then_with(|| {
                    membership
                        .get(&right.1.paper.paper.id)
                        .cmp(&membership.get(&left.1.paper.paper.id))
                })
        });
        Ok(candidates
            .into_iter()
            .map(|(_, candidate)| candidate)
            .collect())
    }

    pub async fn library_page(
        &self,
        query: &str,
        collection_id: Option<&str>,
        tag_id: Option<&str>,
        sort: &str,
        page: usize,
        page_size: usize,
    ) -> Result<LibraryPage, StorageError> {
        if page == 0 {
            return Err(invalid("page 必须是正整数"));
        }
        if !(1..=LIBRARY_MAX_PAGE_SIZE).contains(&page_size) {
            return Err(invalid(format!(
                "pageSize 必须是 1–{LIBRARY_MAX_PAGE_SIZE} 的整数"
            )));
        }
        let pool = self.pool();
        let library_membership_rows = sqlx::query("SELECT paper_id, added_at FROM library_papers")
            .fetch_all(&pool)
            .await?;
        let mut library_added_by_paper: HashMap<String, String> = HashMap::new();
        for row in library_membership_rows {
            let paper_id: String = row.try_get("paper_id")?;
            let added_at: String = row.try_get("added_at")?;
            library_added_by_paper.insert(paper_id, added_at);
        }
        let mut papers = self.list_papers().await?;
        papers.retain(|paper| library_added_by_paper.contains_key(&paper.id));
        let ratings_all = self.load_ratings().await?;
        let favorites = self.list_favorites().await?;
        let collections = self.library_collections().await?;
        let all_tags = self.library_tags().await?;
        let tag_by_id: HashMap<String, LibraryTag> = all_tags
            .iter()
            .cloned()
            .map(|tag| (tag.id.clone(), tag))
            .collect();

        let mut authors_by_paper: HashMap<String, Vec<String>> = HashMap::new();
        let mut extra_by_paper: HashMap<String, LibrarySourceExtra> = HashMap::new();
        let author_rows =
            sqlx::query("SELECT paper_id, authors_json, extra_json FROM paper_sources ORDER BY paper_id ASC, source ASC, source_id ASC")
                .fetch_all(&pool)
                .await?;
        for row in author_rows {
            let paper_id: String = row.try_get("paper_id")?;
            let raw: String = row.try_get("authors_json")?;
            let authors = parse_string_list(&raw);
            if !authors.is_empty() {
                authors_by_paper.entry(paper_id.clone()).or_insert(authors);
            }
            let extra_raw: String = row.try_get("extra_json").unwrap_or_default();
            if let Ok(extra) = serde_json::from_str::<LibrarySourceExtra>(&extra_raw) {
                let entry = extra_by_paper.entry(paper_id).or_default();
                if entry.volume.is_empty() {
                    entry.volume = extra.volume;
                }
                if entry.issue.is_empty() {
                    entry.issue = extra.issue;
                }
                if entry.pages.is_empty() {
                    entry.pages = extra.pages;
                }
            }
        }

        let mut attachments_by_paper: HashMap<String, Vec<LibraryAttachment>> = HashMap::new();
        let attachment_rows = sqlx::query(
            "SELECT id, paper_id, display_name, source_url, kind, size_bytes, page_count, added_at \
             FROM library_attachments ORDER BY added_at ASC, id ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in attachment_rows {
            let attachment = attachment_from_row(&row)?;
            attachments_by_paper
                .entry(attachment.paper_id.clone())
                .or_default()
                .push(attachment);
        }

        let mut tags_by_paper: HashMap<String, Vec<LibraryTag>> = HashMap::new();
        let paper_tag_rows = sqlx::query(
            "SELECT pt.paper_id, pt.tag_id FROM library_paper_tags pt \
             JOIN library_tags t ON t.id = pt.tag_id \
             ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in paper_tag_rows {
            let paper_id: String = row.try_get("paper_id")?;
            let tag_id: String = row.try_get("tag_id")?;
            if let Some(tag) = tag_by_id.get(&tag_id) {
                tags_by_paper.entry(paper_id).or_default().push(tag.clone());
            }
        }

        let mut collections_by_paper: HashMap<String, Vec<String>> = HashMap::new();
        let collection_rows = sqlx::query(
            "SELECT cp.paper_id, cp.collection_id FROM library_collection_papers cp \
             JOIN library_collections c ON c.id = cp.collection_id \
             ORDER BY c.created_at ASC, c.name COLLATE NOCASE ASC",
        )
        .fetch_all(&pool)
        .await?;
        for row in collection_rows {
            let paper_id: String = row.try_get("paper_id")?;
            let collection_id: String = row.try_get("collection_id")?;
            collections_by_paper
                .entry(paper_id)
                .or_default()
                .push(collection_id);
        }

        let (collection_paper_ids, tag_paper_ids): (
            Option<BTreeSet<String>>,
            Option<BTreeSet<String>>,
        ) = {
            let collection_set =
                if let Some(id) = collection_id.filter(|value| !value.trim().is_empty()) {
                    let rows = sqlx::query(
                        "SELECT paper_id FROM library_collection_papers WHERE collection_id = ?",
                    )
                    .bind(id)
                    .fetch_all(&pool)
                    .await?;
                    Some(
                        rows.into_iter()
                            .filter_map(|row| row.try_get::<String, _>("paper_id").ok())
                            .collect(),
                    )
                } else {
                    None
                };
            let tag_set = if let Some(id) = tag_id.filter(|value| !value.trim().is_empty()) {
                let rows = sqlx::query("SELECT paper_id FROM library_paper_tags WHERE tag_id = ?")
                    .bind(id)
                    .fetch_all(&pool)
                    .await?;
                Some(
                    rows.into_iter()
                        .filter_map(|row| row.try_get::<String, _>("paper_id").ok())
                        .collect(),
                )
            } else {
                None
            };
            (collection_set, tag_set)
        };

        let query_text = query.trim().to_lowercase();
        let tokens: Vec<&str> = query_text
            .split_whitespace()
            .filter(|token| !token.is_empty())
            .collect();
        let mut matched: Vec<&PaperRecord> = papers
            .iter()
            .filter(|paper| {
                if let Some(ids) = &collection_paper_ids
                    && !ids.contains(&paper.id)
                {
                    return false;
                }
                if let Some(ids) = &tag_paper_ids
                    && !ids.contains(&paper.id)
                {
                    return false;
                }
                if tokens.is_empty() {
                    return true;
                }
                let mut haystack = String::new();
                haystack.push_str(&paper.title);
                haystack.push(' ');
                haystack.push_str(&paper.doi);
                haystack.push(' ');
                haystack.push_str(&paper.journal);
                haystack.push(' ');
                haystack.push_str(paper.abstract_text.as_deref().unwrap_or(""));
                for author in authors_by_paper.get(&paper.id).into_iter().flatten() {
                    haystack.push(' ');
                    haystack.push_str(author);
                }
                for tag in tags_by_paper.get(&paper.id).into_iter().flatten() {
                    haystack.push(' ');
                    haystack.push_str(&tag.name);
                }
                for tag in &paper.tags {
                    haystack.push(' ');
                    haystack.push_str(tag);
                }
                let haystack = haystack.to_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .collect();

        let (sort_value, sort_desc) = match sort.trim() {
            "published" | "published_desc" => ("published", true),
            "published_asc" => ("published_asc", false),
            "title" | "title_asc" => ("title", false),
            "title_desc" => ("title_desc", true),
            "rating" | "rating_desc" => ("rating", true),
            "rating_asc" => ("rating_asc", false),
            "authors" | "authors_asc" => ("authors", false),
            "authors_desc" => ("authors_desc", true),
            "journal" | "journal_asc" => ("journal", false),
            "journal_desc" => ("journal_desc", true),
            "added_asc" => ("added_asc", false),
            _ => ("added", true),
        };
        let sort_field = sort_value.split('_').next().unwrap_or(sort_value);
        let added_key = |paper: &PaperRecord| {
            library_added_by_paper
                .get(&paper.id)
                .cloned()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| paper.pool_added_at.clone())
                .unwrap_or_else(|| paper.collected_date.clone())
        };
        let authors_key = |paper: &PaperRecord| {
            authors_by_paper
                .get(&paper.id)
                .and_then(|authors| authors.first())
                .map(|author| author.trim().to_lowercase())
                .unwrap_or_default()
        };
        let journal_key = |paper: &PaperRecord| {
            let journal = paper.journal.trim();
            if journal.eq_ignore_ascii_case("library") {
                String::new()
            } else {
                journal.to_lowercase()
            }
        };
        matched.sort_by(|left, right| {
            let ordering = match sort_field {
                "published" => left.published.cmp(&right.published),
                "title" => left.title.to_lowercase().cmp(&right.title.to_lowercase()),
                "rating" => ratings_all
                    .get(&left.id)
                    .copied()
                    .unwrap_or(0)
                    .cmp(&ratings_all.get(&right.id).copied().unwrap_or(0)),
                "authors" => authors_key(left).cmp(&authors_key(right)),
                "journal" => journal_key(left).cmp(&journal_key(right)),
                _ => added_key(left).cmp(&added_key(right)),
            };
            let ordering = if sort_desc {
                ordering.reverse()
            } else {
                ordering
            };
            ordering
                .then_with(|| added_key(right).cmp(&added_key(left)))
                .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });

        let all_count = papers.len();
        let total = matched.len();
        let total_pages = if total == 0 {
            1
        } else {
            total.div_ceil(page_size)
        };
        let start = (page - 1).saturating_mul(page_size);
        let page_slice: Vec<&PaperRecord> =
            matched.into_iter().skip(start).take(page_size).collect();
        let page_ids: Vec<String> = page_slice.iter().map(|paper| paper.id.clone()).collect();
        let id_set: BTreeSet<&str> = page_ids.iter().map(String::as_str).collect();
        let items: Vec<LibraryPaperItem> = page_slice
            .into_iter()
            .map(|paper| LibraryPaperItem {
                paper: paper.clone(),
                authors: authors_by_paper.get(&paper.id).cloned().unwrap_or_default(),
                attachments: attachments_by_paper
                    .get(&paper.id)
                    .cloned()
                    .unwrap_or_default(),
                user_tags: tags_by_paper.get(&paper.id).cloned().unwrap_or_default(),
                collection_ids: collections_by_paper
                    .get(&paper.id)
                    .cloned()
                    .unwrap_or_default(),
                volume: extra_by_paper
                    .get(&paper.id)
                    .map(|extra| extra.volume.clone())
                    .unwrap_or_default(),
                issue: extra_by_paper
                    .get(&paper.id)
                    .map(|extra| extra.issue.clone())
                    .unwrap_or_default(),
                pages: extra_by_paper
                    .get(&paper.id)
                    .map(|extra| extra.pages.clone())
                    .unwrap_or_default(),
            })
            .collect();
        let ratings = page_ids
            .iter()
            .filter_map(|id| ratings_all.get(id).map(|rating| (id.clone(), *rating)))
            .collect();
        let page_favorites = favorites
            .into_iter()
            .filter(|favorite| id_set.contains(favorite.paper_id.as_str()))
            .collect();
        Ok(LibraryPage {
            items,
            collections,
            tags: all_tags,
            page,
            page_size,
            total,
            total_pages,
            all_count,
            query: query.trim().to_owned(),
            collection_id: collection_id
                .filter(|value| !value.trim().is_empty())
                .map(ToOwned::to_owned),
            tag_id: tag_id
                .filter(|value| !value.trim().is_empty())
                .map(ToOwned::to_owned),
            sort: sort_value.to_owned(),
            ratings,
            ratings_labels: rating_labels(),
            favorites: page_favorites,
        })
    }
}
