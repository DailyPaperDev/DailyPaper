use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, SqliteConnection};
use unicode_normalization::UnicodeNormalization;

use crate::{Storage, StorageError};

const PROFILE_ID: &str = "default";
pub const MAX_PROFILE_KEYWORDS: usize = 20;
pub const MAX_KEYWORD_LENGTH: usize = 40;
pub const MAX_DESCRIPTION_LENGTH: usize = 1000;
const MAX_AI_SUMMARY_LENGTH: usize = 300;
const MAX_AI_MODEL_LENGTH: usize = 200;
const MAX_AI_ERROR_LENGTH: usize = 300;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationProfile {
    pub keywords: Vec<String>,
    pub description: String,
    pub ai_enabled: bool,
    pub ai_keywords: Vec<String>,
    pub ai_summary: String,
    pub ai_model: Option<String>,
    pub ai_updated_at: Option<String>,
    pub ai_error: Option<String>,
    pub has_intent: bool,
    pub mode: String,
    pub updated_at: Option<String>,
}

impl Default for RecommendationProfile {
    fn default() -> Self {
        Self {
            keywords: Vec::new(),
            description: String::new(),
            ai_enabled: false,
            ai_keywords: Vec::new(),
            ai_summary: String::new(),
            ai_model: None,
            ai_updated_at: None,
            ai_error: None,
            has_intent: false,
            mode: "off".to_owned(),
            updated_at: None,
        }
    }
}

fn normalize(value: &str) -> String {
    value.nfkc().collect::<String>().to_lowercase()
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

fn parse_keyword_values(raw: &str) -> Vec<String> {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| match value {
            Value::String(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn clean_profile_keywords(values: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in values {
        let text = collapse_whitespace(raw);
        if text.is_empty() {
            continue;
        }
        let key = normalize(&text);
        if !seen.insert(key) {
            continue;
        }
        result.push(truncate_chars(&text, MAX_KEYWORD_LENGTH));
        if result.len() >= MAX_PROFILE_KEYWORDS {
            break;
        }
    }
    result
}

fn validate_profile_input(
    keywords: &[String],
    description: &str,
    ai_enabled: bool,
) -> Result<(Vec<String>, String, bool), StorageError> {
    let mut cleaned = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in keywords {
        let text = collapse_whitespace(raw);
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > MAX_KEYWORD_LENGTH {
            return Err(StorageError::InvalidValue(format!(
                "单个关键词不能超过 {MAX_KEYWORD_LENGTH} 个字符"
            )));
        }
        let key = normalize(&text);
        if !seen.insert(key) {
            continue;
        }
        cleaned.push(text);
    }
    if cleaned.len() > MAX_PROFILE_KEYWORDS {
        return Err(StorageError::InvalidValue(format!(
            "关键词最多 {MAX_PROFILE_KEYWORDS} 个"
        )));
    }
    let description = description.trim();
    if description.chars().count() > MAX_DESCRIPTION_LENGTH {
        return Err(StorageError::InvalidValue(format!(
            "描述不能超过 {MAX_DESCRIPTION_LENGTH} 个字符"
        )));
    }
    if ai_enabled && cleaned.is_empty() && description.is_empty() {
        return Err(StorageError::InvalidValue(
            "启用 AI 辅助推荐前请填写关键词或描述".to_owned(),
        ));
    }
    Ok((cleaned, description.to_owned(), ai_enabled))
}

async fn sqlite_utc_now(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

fn profile_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<RecommendationProfile, StorageError> {
    let keywords_raw: String = row.try_get("keywords_json")?;
    let ai_raw: String = row.try_get("ai_keywords_json")?;
    let ai_enabled = row.try_get::<i64, _>("ai_enabled")? != 0;
    let keywords = clean_profile_keywords(&parse_keyword_values(&keywords_raw));
    let ai_keywords = if ai_enabled {
        clean_profile_keywords(&parse_keyword_values(&ai_raw))
    } else {
        Vec::new()
    };
    let description = row
        .try_get::<Option<String>, _>("description")?
        .unwrap_or_default()
        .trim()
        .to_owned();
    let ai_summary = row
        .try_get::<Option<String>, _>("ai_summary")?
        .unwrap_or_default()
        .trim()
        .to_owned();
    let ai_model = row.try_get::<Option<String>, _>("ai_model")?;
    let ai_updated_at = row.try_get::<Option<String>, _>("ai_updated_at")?;
    let ai_error = row.try_get::<Option<String>, _>("ai_error")?;
    let updated_at = row.try_get::<Option<String>, _>("updated_at")?;
    let has_intent = !keywords.is_empty() || !description.is_empty() || !ai_keywords.is_empty();
    let mode = if ai_enabled && !ai_keywords.is_empty() {
        "ai"
    } else if !keywords.is_empty() || !description.is_empty() {
        "keyword"
    } else {
        "off"
    };
    Ok(RecommendationProfile {
        keywords,
        description,
        ai_enabled,
        ai_keywords,
        ai_summary,
        ai_model,
        ai_updated_at,
        ai_error,
        has_intent,
        mode: mode.to_owned(),
        updated_at,
    })
}

impl Storage {
    pub async fn recommendation_profile(&self) -> Result<RecommendationProfile, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT keywords_json, description, ai_enabled, ai_keywords_json, ai_summary, \
             ai_model, ai_updated_at, ai_error, updated_at \
             FROM recommendation_profile WHERE id = ?",
        )
        .bind(PROFILE_ID)
        .fetch_optional(&pool)
        .await?;
        match row {
            Some(row) => profile_from_row(&row),
            None => Ok(RecommendationProfile::default()),
        }
    }

    pub async fn set_recommendation_profile(
        &self,
        keywords: &[String],
        description: &str,
        ai_enabled: bool,
    ) -> Result<RecommendationProfile, StorageError> {
        let pool = self.pool();
        let (cleaned, description, enabled) =
            validate_profile_input(keywords, description, ai_enabled)?;
        let keywords_json = serde_json::to_string(&cleaned)?;
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO recommendation_profile \
             (id, keywords_json, description, ai_enabled, ai_keywords_json, ai_summary, \
              ai_model, ai_updated_at, ai_error, updated_at) \
             VALUES (?, ?, ?, ?, '[]', '', NULL, NULL, NULL, ?) \
             ON CONFLICT(id) DO UPDATE SET \
             keywords_json = excluded.keywords_json, \
             description = excluded.description, \
             ai_enabled = excluded.ai_enabled, \
             ai_keywords_json = '[]', ai_summary = '', ai_model = NULL, \
             ai_updated_at = NULL, ai_error = NULL, updated_at = excluded.updated_at",
        )
        .bind(PROFILE_ID)
        .bind(keywords_json)
        .bind(description)
        .bind(if enabled { 1i64 } else { 0i64 })
        .bind(now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.recommendation_profile().await
    }

    pub async fn set_recommendation_profile_ai(
        &self,
        ai_keywords: &[String],
        summary: &str,
        model: &str,
    ) -> Result<RecommendationProfile, StorageError> {
        let pool = self.pool();
        let keywords = clean_profile_keywords(ai_keywords);
        let keywords_json = serde_json::to_string(&keywords)?;
        let summary = truncate_chars(summary.trim(), MAX_AI_SUMMARY_LENGTH);
        let model = truncate_chars(model.trim(), MAX_AI_MODEL_LENGTH);
        let model = if model.is_empty() { None } else { Some(model) };
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("INSERT OR IGNORE INTO recommendation_profile (id) VALUES (?)")
            .bind(PROFILE_ID)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "UPDATE recommendation_profile SET ai_keywords_json = ?, ai_summary = ?, \
             ai_model = ?, ai_updated_at = ?, ai_error = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(keywords_json)
        .bind(summary)
        .bind(model)
        .bind(&now)
        .bind(&now)
        .bind(PROFILE_ID)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.recommendation_profile().await
    }

    pub async fn set_recommendation_profile_ai_error(
        &self,
        message: &str,
    ) -> Result<RecommendationProfile, StorageError> {
        let pool = self.pool();
        let trimmed = message.trim();
        let safe_message = if trimmed.is_empty() {
            "AI 解析失败"
        } else {
            trimmed
        };
        let safe_message = truncate_chars(safe_message, MAX_AI_ERROR_LENGTH);
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("INSERT OR IGNORE INTO recommendation_profile (id) VALUES (?)")
            .bind(PROFILE_ID)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "UPDATE recommendation_profile SET ai_keywords_json = '[]', ai_summary = '', \
             ai_model = NULL, ai_updated_at = NULL, ai_error = ?, updated_at = ? WHERE id = ?",
        )
        .bind(safe_message)
        .bind(&now)
        .bind(PROFILE_ID)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.recommendation_profile().await
    }
}
