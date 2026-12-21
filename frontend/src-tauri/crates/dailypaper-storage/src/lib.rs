use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sqlx::{
    Row, SqliteConnection, SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

mod collection;
mod legacy_import;
mod paper_sources;

pub use collection::{
    CheckedJournalRecord, CollectionApplyReport, CollectionBatch, CollectionCandidate,
    CollectionSourceStatus, PaperKeyRecord, PaperLinkRecord,
};
pub use legacy_import::{
    ImportError, LegacyDataSummary, LegacyImportProgress, LegacyImportReport, LegacyImportRequest,
    LegacyImportStage, import_legacy_data, import_legacy_data_with_progress, inspect_legacy_data,
};
pub use paper_sources::PaperSourceRecord;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("database path is invalid")]
    InvalidPath,
    #[error("database integrity check failed")]
    IntegrityCheck,
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("filesystem operation failed")]
    Filesystem(#[from] std::io::Error),
    #[error("database contains invalid structured data")]
    InvalidStoredData(#[from] serde_json::Error),
    #[error("record contains invalid fields")]
    InvalidRecord,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiFeatures {
    pub translation: bool,
    pub insights: bool,
    pub recommendation: bool,
}

impl Default for AiFeatures {
    fn default() -> Self {
        Self {
            translation: true,
            insights: true,
            recommendation: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JournalGroups {
    pub core: Vec<String>,
    pub extended: Vec<String>,
    pub flagship: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunWindow {
    pub start: String,
    pub end: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub date: String,
    pub label: String,
    pub run_at: String,
    pub window: RunWindow,
    pub summary: String,
    pub conclusion: String,
    pub sources_note: String,
    pub checked_journals: Vec<CheckedJournal>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckedJournal {
    pub name: String,
    pub group: String,
    pub records: i64,
    pub new: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapSummary {
    pub paper_count: i64,
    pub daily_count: i64,
    pub pool_only_count: i64,
    pub favorite_count: i64,
    pub rating_count: i64,
    pub run_count: i64,
    pub latest_run: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub path: String,
    pub engine: &'static str,
    pub papers: i64,
    pub daily_papers: i64,
    pub pool_only: i64,
    pub runs: i64,
    pub feedback: i64,
    pub favorites: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapData {
    pub meta: BTreeMap<String, String>,
    pub journals: JournalGroups,
    pub runs: Vec<RunSummary>,
    pub ai_configured: bool,
    pub ai_features: AiFeatures,
    pub summary: BootstrapSummary,
    pub db: DatabaseInfo,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageHealth {
    pub paper_count: i64,
    pub run_count: i64,
}

#[derive(Clone)]
pub struct Storage {
    pool: SqlitePool,
    path: PathBuf,
}

impl Storage {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if path.as_os_str().is_empty() {
            return Err(StorageError::InvalidPath);
        }
        let absolute_path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        if let Some(parent) = absolute_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let existed = absolute_path.is_file();
        let options = SqliteConnectOptions::new()
            .filename(&absolute_path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(15));
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        if existed {
            let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
                .fetch_one(&pool)
                .await?;
            if integrity != "ok" {
                pool.close().await;
                return Err(StorageError::IntegrityCheck);
            }
        }

        MIGRATOR.run(&pool).await?;
        set_private_file_permissions(&absolute_path)?;
        Ok(Self {
            pool,
            path: absolute_path,
        })
    }

    pub async fn health(&self) -> Result<StorageHealth, StorageError> {
        let paper_count = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
            .fetch_one(&self.pool)
            .await?;
        let run_count = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
            .fetch_one(&self.pool)
            .await?;
        Ok(StorageHealth {
            paper_count,
            run_count,
        })
    }

    pub async fn bootstrap(&self) -> Result<BootstrapData, StorageError> {
        let mut transaction = self.pool.begin().await?;
        let mut meta = BTreeMap::new();
        for row in sqlx::query("SELECT key, value FROM meta")
            .fetch_all(&mut *transaction)
            .await?
        {
            meta.insert(row.try_get("key")?, row.try_get("value")?);
        }

        let mut journals = JournalGroups::default();
        for row in sqlx::query("SELECT name, tier FROM journals ORDER BY position ASC")
            .fetch_all(&mut *transaction)
            .await?
        {
            let name: String = row.try_get("name")?;
            let tier: String = row.try_get("tier")?;
            match tier.as_str() {
                "core" => journals.core.push(name),
                "extended" => journals.extended.push(name),
                "flagship" => journals.flagship.push(name),
                _ => return Err(StorageError::IntegrityCheck),
            }
        }

        let mut runs = Vec::new();
        for row in sqlx::query(
            "SELECT date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json \
             FROM runs ORDER BY date DESC",
        )
        .fetch_all(&mut *transaction)
        .await?
        {
            let checked_journals: String = row.try_get("checked_journals_json")?;
            runs.push(RunSummary {
                date: row.try_get("date")?,
                label: row.try_get("label")?,
                run_at: row.try_get("run_at")?,
                window: RunWindow {
                    start: row.try_get("window_start")?,
                    end: row.try_get("window_end")?,
                    label: row.try_get("window_label")?,
                },
                summary: row.try_get("summary")?,
                conclusion: row.try_get("conclusion")?,
                sources_note: row.try_get("sources_note")?,
                checked_journals: serde_json::from_str(&checked_journals)?,
            });
        }
        if let Some(latest) = runs.first() {
            meta.insert("latestRun".to_owned(), latest.date.clone());
        }

        let paper_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
            .fetch_one(&mut *transaction)
            .await?;
        let pool_only_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM papers WHERE pool_only = 1")
                .fetch_one(&mut *transaction)
                .await?;
        let rating_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM feedback")
            .fetch_one(&mut *transaction)
            .await?;
        let favorite_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM favorites")
            .fetch_one(&mut *transaction)
            .await?;
        let run_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
            .fetch_one(&mut *transaction)
            .await?;
        let latest_run = runs.first().map(|run| run.date.clone());
        let ai_configured = sqlx::query_scalar::<_, String>(
            "SELECT value FROM app_settings WHERE key = 'opencode_go_api_key'",
        )
        .fetch_optional(&mut *transaction)
        .await?
        .is_some_and(|value| !value.is_empty());
        let ai_features_value: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'ai_features'")
                .fetch_optional(&mut *transaction)
                .await?;
        let ai_features = parse_ai_features(ai_features_value.as_deref());
        let signature =
            Self::bootstrap_signature(&mut transaction, &meta, ai_configured, &ai_features).await?;
        let daily_count = paper_count - pool_only_count;
        let path = self.path.to_string_lossy().into_owned();

        transaction.commit().await?;
        Ok(BootstrapData {
            meta,
            journals,
            runs,
            ai_configured,
            ai_features,
            summary: BootstrapSummary {
                paper_count,
                daily_count,
                pool_only_count,
                favorite_count,
                rating_count,
                run_count,
                latest_run,
            },
            db: DatabaseInfo {
                path,
                engine: "sqlite",
                papers: paper_count,
                daily_papers: daily_count,
                pool_only: pool_only_count,
                runs: run_count,
                feedback: rating_count,
                favorites: favorite_count,
            },
            signature,
        })
    }

    async fn bootstrap_signature(
        connection: &mut SqliteConnection,
        meta: &BTreeMap<String, String>,
        ai_configured: bool,
        ai_features: &AiFeatures,
    ) -> Result<String, StorageError> {
        let runs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
            .fetch_one(&mut *connection)
            .await?;
        let papers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
            .fetch_one(&mut *connection)
            .await?;
        let latest_paper: String =
            sqlx::query_scalar("SELECT COALESCE(MAX(run_date), '') FROM papers")
                .fetch_one(&mut *connection)
                .await?;
        let feedback: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM feedback")
            .fetch_one(&mut *connection)
            .await?;
        let feedback_updated: String =
            sqlx::query_scalar("SELECT COALESCE(MAX(updated_at), '') FROM feedback")
                .fetch_one(&mut *connection)
                .await?;
        let favorites: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM favorites")
            .fetch_one(&mut *connection)
            .await?;
        let favorites_updated: String =
            sqlx::query_scalar("SELECT COALESCE(MAX(updated_at), '') FROM favorites")
                .fetch_one(&mut *connection)
                .await?;
        let archives: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rating_archives")
            .fetch_one(&mut *connection)
            .await?;
        let archives_updated: String =
            sqlx::query_scalar("SELECT COALESCE(MAX(created_at), '') FROM rating_archives")
                .fetch_one(&mut *connection)
                .await?;
        let profile_updated: String = sqlx::query_scalar(
            "SELECT COALESCE((SELECT updated_at FROM recommendation_profile WHERE id = 'default'), '')",
        )
        .fetch_one(&mut *connection)
        .await?;
        let daily_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM daily_recommendations")
            .fetch_one(&mut *connection)
            .await?;
        let daily_updated: String =
            sqlx::query_scalar("SELECT COALESCE(MAX(created_at), '') FROM daily_recommendations")
                .fetch_one(&mut *connection)
                .await?;
        let raw = serde_json::to_vec(&serde_json::json!([
            meta.get("latestRun").unwrap_or(&latest_paper),
            meta.get("updatedAt").map(String::as_str).unwrap_or(""),
            runs,
            papers,
            feedback,
            feedback_updated,
            favorites,
            favorites_updated,
            archives,
            archives_updated,
            profile_updated,
            daily_count,
            daily_updated,
            ai_configured,
            ai_features.translation,
            ai_features.insights,
            ai_features.recommendation
        ]))?;
        Ok(format!("{:x}", Sha1::digest(raw)))
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

fn parse_ai_features(raw: Option<&str>) -> AiFeatures {
    let Some(raw) = raw else {
        return AiFeatures::default();
    };
    let Ok(values) = serde_json::from_str::<serde_json::Value>(raw) else {
        return AiFeatures::default();
    };
    let mut features = AiFeatures::default();
    if let Some(object) = values.as_object() {
        if let Some(value) = object
            .get("translation")
            .and_then(serde_json::Value::as_bool)
        {
            features.translation = value;
        }
        if let Some(value) = object.get("insights").and_then(serde_json::Value::as_bool) {
            features.insights = value;
        }
        if let Some(value) = object
            .get("recommendation")
            .and_then(serde_json::Value::as_bool)
        {
            features.recommendation = value;
        }
    }
    features
}

#[cfg(unix)]
pub(crate) fn set_private_file_permissions(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn set_private_file_permissions(_path: &Path) -> Result<(), StorageError> {
    Ok(())
}

#[cfg(unix)]
pub(crate) fn set_private_directory_permissions(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn set_private_directory_permissions(_path: &Path) -> Result<(), StorageError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::SqlitePool;
    use tempfile::tempdir;

    use super::{Storage, StorageError, StorageHealth};

    #[tokio::test]
    async fn opens_new_database_with_compatible_schema_and_default_metadata() {
        let temp = tempdir().expect("temporary directory should be available");
        let database = temp.path().join("nested/radar.db");

        let storage = Storage::open(&database)
            .await
            .expect("new database should initialize");

        assert_eq!(
            storage.health().await.expect("health query should work"),
            StorageHealth {
                paper_count: 0,
                run_count: 0
            }
        );
        let title: String = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'title'")
            .fetch_one(&storage.pool)
            .await
            .expect("default title should exist");
        assert_eq!(title, "DailyPaper");
        let bootstrap = storage.bootstrap().await.expect("bootstrap should succeed");
        assert_eq!(bootstrap.summary.paper_count, 0);
        assert_eq!(bootstrap.summary.latest_run, None);
        assert!(bootstrap.ai_features.translation);
        assert!(bootstrap.ai_features.insights);
        assert!(bootstrap.ai_features.recommendation);
        assert_eq!(bootstrap.signature.len(), 40);
        let payload = serde_json::to_value(bootstrap).expect("bootstrap should serialize");
        assert!(payload["meta"].is_object());
        assert!(payload["journals"]["core"].is_array());
        assert!(payload["runs"].is_array());
        assert_eq!(payload["db"]["engine"], "sqlite");
        assert!(
            payload["aiFeatures"]["translation"]
                .as_bool()
                .expect("AI feature should serialize as a boolean")
        );
        assert!(payload.get("papers").is_none());
        assert_eq!(payload["summary"]["paperCount"], 0);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(database)
                    .expect("database should exist")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }

    #[tokio::test]
    async fn reopens_database_without_dropping_existing_data() {
        let temp = tempdir().expect("temporary directory should be available");
        let database = temp.path().join("radar.db");
        let seed = Storage::open(&database)
            .await
            .expect("seed database should initialize");
        let initial_signature = seed
            .bootstrap()
            .await
            .expect("initial bootstrap should work")
            .signature;
        sqlx::query(
            "INSERT INTO journals (name, tier, position) VALUES ('Test Journal', 'core', 1)",
        )
        .execute(&seed.pool)
        .await
        .expect("fixture journal should insert");
        sqlx::query(
            "INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) \
             VALUES ('2026-12-21', 'Today', '2026-12-21T00:00:00Z', '', '', '', '', '', '', '[]')",
        )
        .execute(&seed.pool)
        .await
        .expect("fixture run should insert");
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, pool_only) \
             VALUES ('paper-1', '2026-12-21', 1, '', 'Test Journal', 'core', 'Test', '10.1234/test', '', '', '', 'verified', '[]', '[]', 0)",
        )
        .execute(&seed.pool)
        .await
        .expect("fixture paper should insert");
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES ('opencode_go_api_key', 'test-secret-placeholder')",
        )
        .execute(&seed.pool)
        .await
        .expect("fixture setting should insert");
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES ('ai_features', '{\"translation\":false}')",
        )
        .execute(&seed.pool)
        .await
        .expect("fixture feature setting should insert");
        seed.close().await;

        let reopened = Storage::open(&database)
            .await
            .expect("existing database should reopen");
        assert_eq!(
            reopened.health().await.expect("health query should work"),
            StorageHealth {
                paper_count: 1,
                run_count: 1
            }
        );
        let bootstrap = reopened.bootstrap().await.expect("bootstrap should load");
        assert_eq!(bootstrap.runs[0].date, "2026-12-21");
        assert_eq!(bootstrap.summary.paper_count, 1);
        assert_eq!(bootstrap.db.engine, "sqlite");
        assert_ne!(bootstrap.signature, initial_signature);
        assert!(bootstrap.ai_configured);
        assert!(!bootstrap.ai_features.translation);
        assert!(bootstrap.ai_features.insights);
        let payload = serde_json::to_string(&bootstrap).expect("bootstrap should serialize");
        assert!(!payload.contains("test-secret-placeholder"));
    }

    #[cfg(test)]
    mod feature_tests {
        use crate::{AiFeatures, parse_ai_features};

        #[test]
        fn ai_features_default_and_merge_only_boolean_values() {
            assert_eq!(
                parse_ai_features(Some(r#"{"translation":false,"insights":"no"}"#)),
                AiFeatures {
                    translation: false,
                    insights: true,
                    recommendation: true
                }
            );
            assert_eq!(parse_ai_features(Some("invalid")), AiFeatures::default());
        }
    }

    #[tokio::test]
    async fn refuses_to_migrate_a_corrupt_existing_database() {
        let temp = tempdir().expect("temporary directory should be available");
        let database = temp.path().join("corrupt.db");
        std::fs::write(&database, b"not a sqlite database")
            .expect("corrupt fixture should be written");

        let result = Storage::open(&database).await;

        assert!(matches!(result, Err(StorageError::Database(_))));
        let check = SqlitePool::connect(&format!("sqlite://{}", database.display()))
            .await
            .expect("SQLite pool connects lazily");
        assert!(
            sqlx::query("PRAGMA integrity_check")
                .fetch_one(&check)
                .await
                .is_err()
        );
    }
}
