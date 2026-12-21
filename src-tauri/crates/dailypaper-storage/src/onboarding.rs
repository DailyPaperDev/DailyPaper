use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::{Storage, StorageError};

const ONBOARDING_COMPLETED_KEY: &str = "onboardingCompleted";
const ONBOARDING_COMPLETED_AT_KEY: &str = "onboardingCompletedAt";
const ONBOARDING_SKIPPED_KEY: &str = "onboardingSkipped";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingMeta {
    pub completed: bool,
    pub skipped: bool,
    pub completed_at: Option<String>,
}

async fn meta_value(
    connection: &mut SqliteConnection,
    key: &str,
) -> Result<Option<String>, StorageError> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM meta WHERE key = ?")
        .bind(key)
        .fetch_optional(&mut *connection)
        .await?;
    Ok(value)
}

async fn onboarding_meta_from_connection(
    connection: &mut SqliteConnection,
) -> Result<OnboardingMeta, StorageError> {
    Ok(OnboardingMeta {
        completed: meta_value(connection, ONBOARDING_COMPLETED_KEY)
            .await?
            .as_deref()
            == Some("1"),
        skipped: meta_value(connection, ONBOARDING_SKIPPED_KEY)
            .await?
            .as_deref()
            == Some("1"),
        completed_at: meta_value(connection, ONBOARDING_COMPLETED_AT_KEY).await?,
    })
}

impl Storage {
    pub async fn onboarding_meta(&self) -> Result<OnboardingMeta, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        onboarding_meta_from_connection(&mut connection).await
    }

    pub async fn complete_onboarding(&self, skipped: bool) -> Result<OnboardingMeta, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
            .fetch_one(&mut *transaction)
            .await?;
        for (key, value) in [
            (ONBOARDING_COMPLETED_KEY, "1"),
            (ONBOARDING_COMPLETED_AT_KEY, now.as_str()),
            (ONBOARDING_SKIPPED_KEY, if skipped { "1" } else { "0" }),
        ] {
            sqlx::query(
                "INSERT INTO meta (key, value) VALUES (?, ?) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        self.onboarding_meta().await
    }

    pub async fn has_user_data(&self) -> Result<bool, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        for sql in [
            "SELECT COUNT(*) FROM papers",
            "SELECT COUNT(*) FROM feedback",
            "SELECT COUNT(*) FROM favorites",
            "SELECT COUNT(*) FROM runs",
            "SELECT COUNT(*) FROM daily_recommendations",
            "SELECT COUNT(*) FROM local_pdfs",
            "SELECT COUNT(*) FROM rating_archives",
            "SELECT COUNT(*) FROM recommendation_profile",
        ] {
            let count: i64 = sqlx::query_scalar(sql).fetch_one(&mut *connection).await?;
            if count > 0 {
                return Ok(true);
            }
        }
        let provider_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers")
            .fetch_one(&mut *connection)
            .await?;
        if provider_count > 1 {
            return Ok(true);
        }
        let configured: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers WHERE TRIM(api_key) <> ''")
                .fetch_one(&mut *connection)
                .await?;
        if configured > 0 {
            return Ok(true);
        }
        let legacy_key: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM app_settings \
             WHERE key = 'opencode_go_api_key' AND TRIM(value) <> ''",
        )
        .fetch_one(&mut *connection)
        .await?;
        Ok(legacy_key > 0)
    }
}
