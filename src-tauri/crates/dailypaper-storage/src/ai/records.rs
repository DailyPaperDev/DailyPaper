use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;

use crate::sql::{paper_exists, sqlite_utc_now};
use crate::{AiFeatures, Storage, StorageError, parse_ai_features};

const AI_FEATURES_KEY: &str = "ai_features";

#[derive(Debug, thiserror::Error)]
pub enum AiFeaturesUpdateError {
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl From<sqlx::Error> for AiFeaturesUpdateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error.into())
    }
}

impl From<serde_json::Error> for AiFeaturesUpdateError {
    fn from(error: serde_json::Error) -> Self {
        Self::Storage(error.into())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperAbstractSource {
    pub id: String,
    pub abstract_text: String,
    pub abstract_zh: String,
    pub translation_model: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperTranslationRecord {
    pub paper_id: String,
    pub abstract_zh: String,
    pub translated_at: String,
    pub translation_model: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperTitleSource {
    pub id: String,
    pub title: String,
    pub title_zh: String,
    pub title_translation_model: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperTitleTranslationRecord {
    pub paper_id: String,
    pub title_zh: String,
    pub title_translated_at: String,
    pub title_translation_model: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperInsightSource {
    pub id: String,
    pub title: String,
    pub method: String,
    pub contribution: String,
    pub insight_model: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedInsightRecord {
    pub text: String,
    pub model: String,
    pub generated_at: String,
}

impl Storage {
    pub async fn ai_features(&self) -> Result<AiFeatures, StorageError> {
        let pool = self.pool();
        let raw: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(AI_FEATURES_KEY)
                .fetch_optional(&pool)
                .await?;
        Ok(parse_ai_features(raw.as_deref()))
    }

    pub async fn update_ai_features(
        &self,
        values: &serde_json::Map<String, Value>,
    ) -> Result<AiFeatures, AiFeaturesUpdateError> {
        let pool = self.pool();
        let mut updates = Vec::new();
        for (key, value) in values {
            if !matches!(
                key.as_str(),
                "translation"
                    | "insights"
                    | "recommendation"
                    | "agentFollowUps"
                    | "agentMemory"
                    | "agentAutoCompact"
            ) {
                return Err(AiFeaturesUpdateError::Validation(format!(
                    "不支持的 AI 功能：{key}"
                )));
            }
            let Some(enabled) = value.as_bool() else {
                return Err(AiFeaturesUpdateError::Validation(
                    "AI 功能开关必须是布尔值".to_owned(),
                ));
            };
            updates.push((key.clone(), enabled));
        }
        let mut transaction = pool.begin().await?;
        let raw: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(AI_FEATURES_KEY)
                .fetch_optional(&mut *transaction)
                .await?;
        let mut features = parse_ai_features(raw.as_deref());
        for (key, enabled) in updates {
            match key.as_str() {
                "translation" => features.translation = enabled,
                "insights" => features.insights = enabled,
                "recommendation" => features.recommendation = enabled,
                "agentFollowUps" => features.agent_follow_ups = enabled,
                "agentMemory" => features.agent_memory = enabled,
                "agentAutoCompact" => features.agent_auto_compact = enabled,
                _ => {}
            }
        }
        let serialized = serde_json::to_string(&features)?;
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(AI_FEATURES_KEY)
        .bind(serialized)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(features)
    }

    pub async fn get_paper_abstract_source(
        &self,
        paper_id: &str,
    ) -> Result<Option<PaperAbstractSource>, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT id, abstract, abstract_zh, translation_model FROM papers WHERE id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(PaperAbstractSource {
            id: row.try_get("id")?,
            abstract_text: row
                .try_get::<Option<String>, _>("abstract")?
                .unwrap_or_default(),
            abstract_zh: row
                .try_get::<Option<String>, _>("abstract_zh")?
                .unwrap_or_default(),
            translation_model: row
                .try_get::<Option<String>, _>("translation_model")?
                .unwrap_or_default(),
        }))
    }

    pub async fn set_abstract_translation(
        &self,
        paper_id: &str,
        text: &str,
        model: &str,
    ) -> Result<PaperTranslationRecord, StorageError> {
        let pool = self.pool();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(StorageError::InvalidValue("译文不能为空".to_owned()));
        }
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id}"
            )));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "UPDATE papers SET abstract_zh = ?, translated_at = ?, translation_model = ? \
             WHERE id = ?",
        )
        .bind(trimmed)
        .bind(&now)
        .bind(model)
        .bind(paper_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(PaperTranslationRecord {
            paper_id: paper_id.to_owned(),
            abstract_zh: trimmed.to_owned(),
            translated_at: now,
            translation_model: model.to_owned(),
        })
    }

    pub async fn get_paper_title_source(
        &self,
        paper_id: &str,
    ) -> Result<Option<PaperTitleSource>, StorageError> {
        let row = sqlx::query(
            "SELECT id, title, title_zh, title_translation_model FROM papers WHERE id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&self.pool())
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(PaperTitleSource {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            title_zh: row
                .try_get::<Option<String>, _>("title_zh")?
                .unwrap_or_default(),
            title_translation_model: row
                .try_get::<Option<String>, _>("title_translation_model")?
                .unwrap_or_default(),
        }))
    }

    pub async fn set_title_translation(
        &self,
        paper_id: &str,
        text: &str,
        model: &str,
    ) -> Result<PaperTitleTranslationRecord, StorageError> {
        let pool = self.pool();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(StorageError::InvalidValue("译文不能为空".to_owned()));
        }
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id}"
            )));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "UPDATE papers SET title_zh = ?, title_translated_at = ?, title_translation_model = ? \
             WHERE id = ?",
        )
        .bind(trimmed)
        .bind(&now)
        .bind(model)
        .bind(paper_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(PaperTitleTranslationRecord {
            paper_id: paper_id.to_owned(),
            title_zh: trimmed.to_owned(),
            title_translated_at: now,
            title_translation_model: model.to_owned(),
        })
    }

    pub async fn get_paper_insight_source(
        &self,
        paper_id: &str,
    ) -> Result<Option<PaperInsightSource>, StorageError> {
        let pool = self.pool();
        let row = sqlx::query(
            "SELECT p.id, p.title, p.method, p.contribution, i.model AS insight_model \
             FROM papers p LEFT JOIN paper_insights i ON i.paper_id = p.id \
             WHERE p.id = ?",
        )
        .bind(paper_id)
        .fetch_optional(&pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(PaperInsightSource {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            method: row.try_get("method")?,
            contribution: row.try_get("contribution")?,
            insight_model: row
                .try_get::<Option<String>, _>("insight_model")?
                .unwrap_or_default(),
        }))
    }

    pub async fn set_generated_insight(
        &self,
        paper_id: &str,
        field: &str,
        text: &str,
        model: &str,
    ) -> Result<GeneratedInsightRecord, StorageError> {
        let pool = self.pool();
        if !matches!(field, "method" | "contribution") {
            return Err(StorageError::InvalidValue("不支持的解读字段".to_owned()));
        }
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(StorageError::InvalidValue("生成内容不能为空".to_owned()));
        }
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id}"
            )));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        let update_sql = if field == "method" {
            "UPDATE papers SET method = ? WHERE id = ?"
        } else {
            "UPDATE papers SET contribution = ? WHERE id = ?"
        };
        sqlx::query(update_sql)
            .bind(trimmed)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        sqlx::query("INSERT OR IGNORE INTO paper_insights (paper_id) VALUES (?)")
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        let insight_sql = if field == "method" {
            "UPDATE paper_insights SET method_generated_at = ?, model = ? WHERE paper_id = ?"
        } else {
            "UPDATE paper_insights SET contribution_generated_at = ?, model = ? WHERE paper_id = ?"
        };
        sqlx::query(insight_sql)
            .bind(&now)
            .bind(model)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(GeneratedInsightRecord {
            text: trimmed.to_owned(),
            model: model.to_owned(),
            generated_at: now,
        })
    }
}
