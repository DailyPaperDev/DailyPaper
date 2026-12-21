//! Private ratings (`feedback`) and restorable rating archives.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, SqliteConnection};

use crate::{Storage, StorageError};

const ARCHIVE_SOURCES: [&str; 3] = ["manual", "reset", "auto"];
const MAX_ARCHIVE_LABEL_LENGTH: usize = 80;
const AUTO_ARCHIVE_LABEL: &str = "启用前自动归档";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackSaveResult {
    pub paper_id: String,
    pub rating: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackBulkResult {
    pub updated: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackClearResult {
    pub archive: Option<RatingArchive>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackArchiveResult {
    pub archive: RatingArchive,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RatingArchiveStats {
    pub positive: usize,
    pub negative: usize,
    pub neutral: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RatingArchive {
    pub id: String,
    pub label: String,
    pub source: String,
    pub created_at: String,
    pub count: usize,
    pub stats: RatingArchiveStats,
    pub ratings: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackRestoreResult {
    pub restored_archive: RatingArchive,
    pub archived_current: Option<RatingArchive>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackArchiveDeleteResult {
    pub deleted_id: String,
}

async fn sqlite_utc_now(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

async fn shanghai_local_label(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%d %H:%M', 'now', '+8 hours')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(format!("评分档案 {now}"))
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

async fn load_active_ratings(
    connection: &mut SqliteConnection,
) -> Result<BTreeMap<String, i64>, StorageError> {
    let rows = sqlx::query("SELECT paper_id, rating FROM feedback ORDER BY paper_id ASC")
        .fetch_all(&mut *connection)
        .await?;
    let mut ratings = BTreeMap::new();
    for row in rows {
        let paper_id: String = row.try_get("paper_id")?;
        let rating: i64 = row.try_get("rating")?;
        if (1..=5).contains(&rating) {
            ratings.insert(paper_id, rating);
        }
    }
    Ok(ratings)
}

fn parse_archive_ratings(raw: &str) -> BTreeMap<String, i64> {
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(raw) else {
        return BTreeMap::new();
    };
    let mut ratings = BTreeMap::new();
    for (paper_id, value) in object {
        let Some(rating) = value.as_i64() else {
            continue;
        };
        if (1..=5).contains(&rating) {
            ratings.insert(paper_id, rating);
        }
    }
    ratings
}

fn archive_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<RatingArchive, StorageError> {
    let id: String = row.try_get("id")?;
    let label: String = row.try_get("label")?;
    let source: String = row.try_get("source")?;
    let created_at: String = row.try_get("created_at")?;
    let stored_count: i64 = row.try_get("count")?;
    let ratings_json: String = row.try_get("ratings_json")?;
    let ratings = parse_archive_ratings(&ratings_json);
    let values: Vec<i64> = ratings.values().copied().collect();
    let count = if values.is_empty() {
        stored_count.max(0) as usize
    } else {
        values.len()
    };
    let stats = RatingArchiveStats {
        positive: values.iter().filter(|rating| **rating >= 4).count(),
        negative: values.iter().filter(|rating| **rating <= 2).count(),
        neutral: values.iter().filter(|rating| **rating == 3).count(),
    };
    Ok(RatingArchive {
        id,
        label,
        source,
        created_at,
        count,
        stats,
        ratings,
    })
}

fn clean_archive_label(label: Option<&str>) -> Result<String, StorageError> {
    let text = label
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() > MAX_ARCHIVE_LABEL_LENGTH {
        return Err(StorageError::InvalidValue(format!(
            "档案名称不能超过 {MAX_ARCHIVE_LABEL_LENGTH} 个字符"
        )));
    }
    Ok(text)
}

async fn insert_archive(
    connection: &mut SqliteConnection,
    ratings: &BTreeMap<String, i64>,
    label: Option<&str>,
    source: &str,
) -> Result<RatingArchive, StorageError> {
    if !ARCHIVE_SOURCES.contains(&source) {
        return Err(StorageError::InvalidValue("不支持的归档来源".to_owned()));
    }
    if ratings.is_empty() {
        return Err(StorageError::InvalidValue(
            "当前没有可归档的评分".to_owned(),
        ));
    }
    let cleaned_label = clean_archive_label(label)?;
    let label = if cleaned_label.is_empty() {
        shanghai_local_label(connection).await?
    } else {
        cleaned_label
    };
    let now = sqlite_utc_now(connection).await?;
    let suffix: String = sqlx::query_scalar("SELECT lower(hex(randomblob(6)))")
        .fetch_one(&mut *connection)
        .await?;
    let id = format!("arch-{suffix}");
    let ratings_json = serde_json::to_string(ratings)?;
    sqlx::query(
        "INSERT INTO rating_archives \
         (id, label, source, count, created_at, ratings_json) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&label)
    .bind(source)
    .bind(ratings.len() as i64)
    .bind(&now)
    .bind(&ratings_json)
    .execute(&mut *connection)
    .await?;
    Ok(RatingArchive {
        id,
        label,
        source: source.to_owned(),
        created_at: now,
        count: ratings.len(),
        stats: RatingArchiveStats {
            positive: ratings.values().filter(|rating| **rating >= 4).count(),
            negative: ratings.values().filter(|rating| **rating <= 2).count(),
            neutral: ratings.values().filter(|rating| **rating == 3).count(),
        },
        ratings: ratings.clone(),
    })
}

fn parse_bulk_rating(raw: &Value) -> Option<i64> {
    match raw {
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                return (1..=5).contains(&value).then_some(value);
            }
            let value = number.as_f64()?;
            if value.fract() == 0.0 && (1.0..=5.0).contains(&value) {
                Some(value as i64)
            } else {
                None
            }
        }
        Value::String(text) => {
            let value: i64 = text.parse().ok()?;
            (value.to_string() == *text && (1..=5).contains(&value)).then_some(value)
        }
        _ => None,
    }
}

impl Storage {
    pub async fn load_ratings(&self) -> Result<BTreeMap<String, i64>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT paper_id, rating FROM feedback ORDER BY updated_at ASC, paper_id ASC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let mut ratings = BTreeMap::new();
        for row in rows {
            let paper_id: String = row.try_get("paper_id")?;
            let rating: i64 = row.try_get("rating")?;
            if (1..=5).contains(&rating) {
                ratings.insert(paper_id, rating);
            }
        }
        Ok(ratings)
    }

    pub async fn set_feedback(
        &self,
        paper_id: &str,
        rating: Option<i64>,
    ) -> Result<FeedbackSaveResult, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id:?}"
            )));
        }
        if let Some(value) = rating
            && !(1..=5).contains(&value)
        {
            return Err(StorageError::InvalidValue(
                "rating 必须是 1–5 的整数".to_owned(),
            ));
        }
        match rating {
            None => {
                sqlx::query("DELETE FROM feedback WHERE paper_id = ?")
                    .bind(paper_id)
                    .execute(&mut *transaction)
                    .await?;
            }
            Some(value) => {
                let now = sqlite_utc_now(&mut transaction).await?;
                sqlx::query(
                    "INSERT INTO feedback (paper_id, rating, updated_at) VALUES (?, ?, ?) \
                     ON CONFLICT(paper_id) DO UPDATE SET \
                     rating = excluded.rating, updated_at = excluded.updated_at",
                )
                .bind(paper_id)
                .bind(value)
                .bind(&now)
                .execute(&mut *transaction)
                .await?;
            }
        }
        transaction.commit().await?;
        Ok(FeedbackSaveResult {
            paper_id: paper_id.to_owned(),
            rating,
        })
    }

    pub async fn set_feedback_many(
        &self,
        ratings: &Value,
        replace: bool,
    ) -> Result<FeedbackBulkResult, StorageError> {
        let Some(object) = ratings.as_object() else {
            return Err(StorageError::InvalidValue("ratings 必须是对象".to_owned()));
        };
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let rows = sqlx::query("SELECT id FROM papers")
            .fetch_all(&mut *transaction)
            .await?;
        let known: std::collections::BTreeSet<String> = rows
            .into_iter()
            .map(|row| row.try_get::<String, _>("id"))
            .collect::<Result<_, _>>()?;
        let mut clean = BTreeMap::new();
        for (paper_id, raw) in object {
            if !known.contains(paper_id) {
                continue;
            }
            if let Some(value) = parse_bulk_rating(raw) {
                clean.insert(paper_id.clone(), value);
            }
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        if replace {
            sqlx::query("DELETE FROM feedback")
                .execute(&mut *transaction)
                .await?;
        }
        for (paper_id, value) in &clean {
            sqlx::query(
                "INSERT INTO feedback (paper_id, rating, updated_at) VALUES (?, ?, ?) \
                 ON CONFLICT(paper_id) DO UPDATE SET \
                 rating = excluded.rating, updated_at = excluded.updated_at",
            )
            .bind(paper_id)
            .bind(value)
            .bind(&now)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(FeedbackBulkResult {
            updated: clean.len(),
        })
    }

    pub async fn clear_feedback(&self) -> Result<FeedbackClearResult, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let ratings = load_active_ratings(&mut transaction).await?;
        let archive = if ratings.is_empty() {
            None
        } else {
            Some(insert_archive(&mut transaction, &ratings, None, "reset").await?)
        };
        sqlx::query("DELETE FROM feedback")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(FeedbackClearResult { archive })
    }

    pub async fn archive_feedback(
        &self,
        label: Option<&str>,
        clear: bool,
    ) -> Result<FeedbackArchiveResult, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let ratings = load_active_ratings(&mut transaction).await?;
        if ratings.is_empty() {
            return Err(StorageError::InvalidValue(
                "当前没有可归档的评分".to_owned(),
            ));
        }
        let archive = insert_archive(&mut transaction, &ratings, label, "manual").await?;
        if clear {
            sqlx::query("DELETE FROM feedback")
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(FeedbackArchiveResult { archive })
    }

    pub async fn list_feedback_archives(&self) -> Result<Vec<RatingArchive>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT id, label, source, count, created_at, ratings_json \
             FROM rating_archives ORDER BY created_at DESC, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let mut archives = Vec::with_capacity(rows.len());
        for row in rows {
            archives.push(archive_from_row(&row)?);
        }
        Ok(archives)
    }

    pub async fn restore_feedback_archive(
        &self,
        archive_id: &str,
    ) -> Result<FeedbackRestoreResult, StorageError> {
        let archive_id = archive_id.trim();
        if archive_id.is_empty() {
            return Err(StorageError::InvalidValue("缺少评分档案 id".to_owned()));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let row = sqlx::query(
            "SELECT id, label, source, count, created_at, ratings_json \
             FROM rating_archives WHERE id = ?",
        )
        .bind(archive_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or_else(|| StorageError::InvalidValue("评分档案不存在".to_owned()))?;
        let restored_archive = archive_from_row(&row)?;
        let rows = sqlx::query("SELECT id FROM papers")
            .fetch_all(&mut *transaction)
            .await?;
        let known: std::collections::BTreeSet<String> = rows
            .into_iter()
            .map(|item| item.try_get::<String, _>("id"))
            .collect::<Result<_, _>>()?;
        let clean: BTreeMap<String, i64> = restored_archive
            .ratings
            .iter()
            .filter(|(paper_id, rating)| known.contains(*paper_id) && (1..=5).contains(*rating))
            .map(|(paper_id, rating)| (paper_id.clone(), *rating))
            .collect();
        if clean.is_empty() {
            return Err(StorageError::InvalidValue(
                "该评分档案没有可恢复的有效评分".to_owned(),
            ));
        }
        let current = load_active_ratings(&mut transaction).await?;
        let archived_current = if !current.is_empty() && current != clean {
            Some(
                insert_archive(&mut transaction, &current, Some(AUTO_ARCHIVE_LABEL), "auto")
                    .await?,
            )
        } else {
            None
        };
        if current != clean {
            sqlx::query("DELETE FROM feedback")
                .execute(&mut *transaction)
                .await?;
            let now = sqlite_utc_now(&mut transaction).await?;
            for (paper_id, rating) in &clean {
                sqlx::query("INSERT INTO feedback (paper_id, rating, updated_at) VALUES (?, ?, ?)")
                    .bind(paper_id)
                    .bind(rating)
                    .bind(&now)
                    .execute(&mut *transaction)
                    .await?;
            }
        }
        transaction.commit().await?;
        Ok(FeedbackRestoreResult {
            restored_archive: RatingArchive {
                ratings: clean,
                ..restored_archive
            },
            archived_current,
        })
    }

    pub async fn delete_feedback_archive(
        &self,
        archive_id: &str,
    ) -> Result<FeedbackArchiveDeleteResult, StorageError> {
        let archive_id = archive_id.trim();
        if archive_id.is_empty() {
            return Err(StorageError::InvalidValue("缺少评分档案 id".to_owned()));
        }
        let pool = self.pool();
        let result = sqlx::query("DELETE FROM rating_archives WHERE id = ?")
            .bind(archive_id)
            .execute(&pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(StorageError::InvalidValue("评分档案不存在".to_owned()));
        }
        Ok(FeedbackArchiveDeleteResult {
            deleted_id: archive_id.to_owned(),
        })
    }
}
