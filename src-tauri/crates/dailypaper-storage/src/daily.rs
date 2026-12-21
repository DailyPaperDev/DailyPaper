//! Daily recommendation snapshots.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};

use crate::{Storage, StorageError};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyRecommendationRecord {
    pub date: String,
    pub created_at: String,
    pub pool_count: usize,
    pub target_size: usize,
    pub recommended_ids: Vec<String>,
}

fn record_from_row(
    row: &sqlx::sqlite::SqliteRow,
) -> Result<DailyRecommendationRecord, StorageError> {
    let raw: String = row.try_get("recommended_json")?;
    let ids: Vec<String> = serde_json::from_str(&raw)?;
    Ok(DailyRecommendationRecord {
        date: row.try_get("recommend_date")?,
        created_at: row.try_get("created_at")?,
        pool_count: usize::try_from(row.try_get::<i64, _>("pool_count")?).unwrap_or(0),
        target_size: usize::try_from(row.try_get::<i64, _>("target_size")?).unwrap_or(0),
        recommended_ids: ids,
    })
}

async fn sqlite_utc_now(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *connection)
        .await?;
    Ok(now)
}

impl Storage {
    pub async fn list_daily_recommendations(
        &self,
    ) -> Result<BTreeMap<String, DailyRecommendationRecord>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT recommend_date, created_at, pool_count, target_size, recommended_json \
             FROM daily_recommendations ORDER BY recommend_date DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let mut result = BTreeMap::new();
        for row in rows {
            let record = record_from_row(&row)?;
            result.insert(record.date.clone(), record);
        }
        Ok(result)
    }

    pub async fn insert_daily_recommendation_if_absent(
        &self,
        date: &str,
        pool_count: usize,
        target_size: usize,
        recommended_ids: &[String],
    ) -> Result<(DailyRecommendationRecord, bool), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let existing = sqlx::query(
            "SELECT recommend_date, created_at, pool_count, target_size, recommended_json \
             FROM daily_recommendations WHERE recommend_date = ?",
        )
        .bind(date)
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some(row) = existing {
            let record = record_from_row(&row)?;
            transaction.commit().await?;
            return Ok((record, false));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        let raw = serde_json::to_string(recommended_ids)?;
        sqlx::query(
            "INSERT INTO daily_recommendations \
             (recommend_date, created_at, pool_count, target_size, recommended_json) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(date)
        .bind(&now)
        .bind(pool_count as i64)
        .bind(target_size as i64)
        .bind(&raw)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok((
            DailyRecommendationRecord {
                date: date.to_owned(),
                created_at: now,
                pool_count,
                target_size,
                recommended_ids: recommended_ids.to_vec(),
            },
            true,
        ))
    }

    pub async fn replace_daily_recommendation(
        &self,
        date: &str,
        pool_count: usize,
        target_size: usize,
        recommended_ids: &[String],
    ) -> Result<DailyRecommendationRecord, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let raw = serde_json::to_string(recommended_ids)?;
        sqlx::query("DELETE FROM daily_recommendations WHERE recommend_date = ?")
            .bind(date)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO daily_recommendations \
             (recommend_date, created_at, pool_count, target_size, recommended_json) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(date)
        .bind(&now)
        .bind(pool_count as i64)
        .bind(target_size as i64)
        .bind(&raw)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(DailyRecommendationRecord {
            date: date.to_owned(),
            created_at: now,
            pool_count,
            target_size,
            recommended_ids: recommended_ids.to_vec(),
        })
    }
}
