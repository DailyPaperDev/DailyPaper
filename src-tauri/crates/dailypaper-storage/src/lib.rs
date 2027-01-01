use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};

use dailypaper_paths::{set_private_directory_permissions, set_private_file_permissions};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sqlx::{
    Row, SqliteConnection, SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

mod agent;
mod agent_memory;
mod ai;
mod annotations;
mod collection;
mod daily;
mod favorites;
mod favorites_page;
mod feedback;
mod fs_util;
mod library;
mod migration;
mod onboarding;
mod paper_aliases;
mod paper_sources;
mod papers;
mod pdf_records;
mod private_files;
mod recommendation_profile;
mod sql;

pub use agent::{AgentConversationIndexRow, AgentMessageIndexEntry, AgentSearchHit};
pub use agent_memory::{
    AgentConversationMemoryCleanup, AgentMemoryCandidate, AgentMemoryInput, AgentMemoryKind,
    AgentMemoryListQuery, AgentMemoryRecord, AgentMemoryScope, AgentMemoryScoreComponents,
    AgentMemorySearchHit, AgentMemorySearchQuery, AgentMemorySource, AgentMemorySourceInput,
    AgentMemorySourceKind, AgentMemoryStatus,
};
pub use ai::{
    AiFeaturesUpdateError, AiProviderModelSpec, AiProviderPatch, AiProviderPublic,
    AiProviderSecret, AiProvidersState, DEFAULT_AI_BASE_URL, DEFAULT_AI_MODEL,
    GeneratedInsightRecord, LEGACY_AI_PROVIDER_NAME, LegacyAiSettings, PaperAbstractSource,
    PaperInsightSource, PaperTitleSource, PaperTitleTranslationRecord, PaperTranslationRecord,
};
pub use annotations::{AgentAnnotationInput, AnnotationError, AnnotationPage, PdfAnnotation};
pub use collection::normalize_keyword;
pub use collection::{
    CheckedJournalRecord, CollectionApplyReport, CollectionBatch, CollectionCandidate,
    CollectionSourceStatus, PaperKeyRecord,
};
pub use daily::DailyRecommendationRecord;
pub use favorites::{FavoriteNoteResult, FavoriteRecord, FavoriteToggleResult};
pub use favorites_page::FAVORITES_MAX_PAGE_SIZE;
pub use favorites_page::FavoritesPage;
pub use feedback::{
    FeedbackArchiveDeleteResult, FeedbackArchiveResult, FeedbackRestoreResult, FeedbackSaveResult,
    RatingArchive, RatingArchiveStats,
};
pub use library::{
    LIBRARY_COLLECTION_ICONS, LIBRARY_DATA_CODE, LIBRARY_DEFAULT_COLLECTION_ICON,
    LIBRARY_MAX_COLLECTION_NAME_CHARS, LIBRARY_MAX_PAGE_SIZE, LIBRARY_MAX_TAG_CHARS,
    LIBRARY_MAX_TAGS_PER_PAPER, LIBRARY_UNKNOWN_JOURNAL, LibraryAttachment, LibraryAttachmentFile,
    LibraryAttachmentInput, LibraryAuthorLink, LibraryCollection, LibraryDuplicateCandidate,
    LibraryPage, LibraryPaperInput, LibraryPaperItem, LibraryPaperMetadata, LibraryPaperUpsert,
    LibraryReference, LibraryRefreshTarget, LibraryTag, LibraryTrashItem, is_preprint_identifier,
    normalize_dedup_doi, normalize_library_doi, normalize_title_key,
};
pub use migration::{
    DataMigrationReport, MigrationDatabaseReport, MigrationError, MigrationPdfReport,
    migrate_data_dir, migrate_data_dir_with_progress, validate_data_dir_migration,
};
pub use onboarding::OnboardingMeta;
pub use paper_sources::PaperSourceRecord;
pub use papers::{KeywordLookup, PaperLink, PaperRecord};

#[doc(hidden)]
pub fn favorites_markdown_for_test(
    papers: &[PaperRecord],
    ratings: &std::collections::BTreeMap<String, i64>,
    favorites: &[FavoriteRecord],
    local_now: &str,
) -> String {
    favorites::build_favorites_markdown(papers, ratings, favorites, local_now)
}
pub use pdf_records::{
    FAVORITE_PDF_MAX_AUTO_ATTEMPTS, FavoritePdfAttemptState, LocalPdfRecord, LocalPdfUpdate,
    PaperPdfCache, PaperPdfInfo,
};
pub use recommendation_profile::{
    MAX_DESCRIPTION_LENGTH, MAX_KEYWORD_LENGTH, MAX_PROFILE_KEYWORDS, RecommendationProfile,
    clean_profile_keywords, normalize_profile_text,
};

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
    #[error("{0}")]
    InvalidValue(String),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiFeatures {
    pub translation: bool,
    pub insights: bool,
    pub recommendation: bool,
    pub agent_follow_ups: bool,
    pub agent_memory: bool,
    pub agent_auto_compact: bool,
}

impl Default for AiFeatures {
    fn default() -> Self {
        Self {
            translation: true,
            insights: true,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true,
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
    state: Arc<RwLock<StorageState>>,
}

#[derive(Clone)]
struct StorageState {
    pool: SqlitePool,
    path: PathBuf,
    data_dir: PathBuf,
}

impl Storage {
    fn current_state(&self) -> StorageState {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn pool(&self) -> SqlitePool {
        self.current_state().pool
    }

    fn database_path(&self) -> PathBuf {
        self.current_state().path
    }
}

fn resolve_absolute_path(path: &Path) -> Result<PathBuf, StorageError> {
    if path.as_os_str().is_empty() {
        return Err(StorageError::InvalidPath);
    }
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

impl Storage {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let absolute_path = resolve_absolute_path(path.as_ref())?;
        let data_dir = absolute_path
            .parent()
            .ok_or(StorageError::InvalidPath)?
            .to_path_buf();
        Self::open_with_data_dir(&absolute_path, data_dir).await
    }

    pub async fn open_with_data_dir(
        path: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
    ) -> Result<Self, StorageError> {
        let state = Self::connect(path.as_ref(), data_dir.as_ref()).await?;
        Ok(Self {
            state: Arc::new(RwLock::new(state)),
        })
    }

    async fn connect(path: &Path, data_dir: &Path) -> Result<StorageState, StorageError> {
        let absolute_path = resolve_absolute_path(path)?;
        let data_dir = resolve_absolute_path(data_dir)?;
        tokio::fs::create_dir_all(&data_dir).await?;
        set_private_directory_permissions(&data_dir)?;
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
        agent_memory::ensure_memory_schema(&pool).await?;
        set_private_file_permissions(&absolute_path)?;
        Ok(StorageState {
            pool,
            path: absolute_path,
            data_dir,
        })
    }

    /// Replace the active database pool and data directory after opening and
    /// validating the new database. Existing clones of `Storage` observe the
    /// switch; the previous pool is closed after the swap.
    pub async fn swap_to(
        &self,
        path: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
    ) -> Result<(), StorageError> {
        let new_state = Self::connect(path.as_ref(), data_dir.as_ref()).await?;
        let previous = {
            let mut guard = self
                .state
                .write()
                .unwrap_or_else(|error| error.into_inner());
            std::mem::replace(&mut *guard, new_state)
        };
        previous.pool.close().await;
        Ok(())
    }

    pub async fn health(&self) -> Result<StorageHealth, StorageError> {
        let pool = self.pool();
        let paper_count = sqlx::query_scalar("SELECT COUNT(*) FROM papers")
            .fetch_one(&pool)
            .await?;
        let run_count = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
            .fetch_one(&pool)
            .await?;
        Ok(StorageHealth {
            paper_count,
            run_count,
        })
    }

    pub async fn run_summaries(&self) -> Result<Vec<RunSummary>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        load_run_summaries(&mut connection).await
    }

    pub async fn journal_groups(&self) -> Result<JournalGroups, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        load_journal_groups(&mut connection).await
    }

    pub async fn bootstrap(&self) -> Result<BootstrapData, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let mut meta = load_meta(&mut transaction).await?;
        let journals = load_journal_groups(&mut transaction).await?;
        let runs = load_run_summaries(&mut transaction).await?;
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
        let path = self.database_path().to_string_lossy().into_owned();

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
            ai_features.recommendation,
            ai_features.agent_follow_ups,
            ai_features.agent_memory,
            ai_features.agent_auto_compact
        ]))?;
        Ok(Sha1::digest(raw)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>())
    }

    pub async fn close(&self) {
        let pool = self.pool();
        pool.close().await;
    }
}

async fn load_meta(
    connection: &mut SqliteConnection,
) -> Result<BTreeMap<String, String>, StorageError> {
    let mut meta = BTreeMap::new();
    for row in sqlx::query("SELECT key, value FROM meta")
        .fetch_all(&mut *connection)
        .await?
    {
        meta.insert(row.try_get("key")?, row.try_get("value")?);
    }
    Ok(meta)
}

async fn load_journal_groups(
    connection: &mut SqliteConnection,
) -> Result<JournalGroups, StorageError> {
    let mut journals = JournalGroups::default();
    for row in sqlx::query("SELECT name, tier FROM journals ORDER BY position ASC")
        .fetch_all(&mut *connection)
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
    Ok(journals)
}

async fn load_run_summaries(
    connection: &mut SqliteConnection,
) -> Result<Vec<RunSummary>, StorageError> {
    let mut runs = Vec::new();
    for row in sqlx::query(
        "SELECT date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json \
         FROM runs ORDER BY date DESC",
    )
    .fetch_all(&mut *connection)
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
    Ok(runs)
}

pub fn parse_ai_features(raw: Option<&str>) -> AiFeatures {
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
        if let Some(value) = object
            .get("agentFollowUps")
            .and_then(serde_json::Value::as_bool)
        {
            features.agent_follow_ups = value;
        }
        if let Some(value) = object
            .get("agentMemory")
            .and_then(serde_json::Value::as_bool)
        {
            features.agent_memory = value;
        }
        if let Some(value) = object
            .get("agentAutoCompact")
            .and_then(serde_json::Value::as_bool)
        {
            features.agent_auto_compact = value;
        }
    }
    features
}
