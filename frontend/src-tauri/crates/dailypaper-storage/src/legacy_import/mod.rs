//! Explicit, verified import of an existing DailyPaper data directory.
//!
//! The import never overwrites a non-empty target, never mutates the source,
//! stages every database/PDF/config file first, verifies the staged copy and
//! only then installs it atomically. Failures clean up the staging directory
//! and leave the target in its previous (empty or absent) state.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs as std_fs,
    io::{self, SeekFrom},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
};

use crate::{
    Storage, StorageError, set_private_directory_permissions, set_private_file_permissions,
};

const DATABASE_FILE: &str = "radar.db";
const PDF_DIRECTORY: &str = "pdfs";
const PATHS_CONFIG_FILE: &str = "paths.json";
const OPTIONAL_CONFIG_FILES: [&str; 3] = [
    "config/collector.json",
    "collector-journals.json",
    "collector-state.json",
];
const SKIPPED_SOURCE_ENTRIES: [&str; 2] = ["fulltext-cache", "logs"];
const COPY_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("data directory paths must be absolute UTF-8 paths")]
    InvalidPath,
    #[error("source data directory does not exist or is not a directory")]
    SourceMissing,
    #[error("source database radar.db does not exist")]
    SourceDatabaseMissing,
    #[error("target directory must not be the source or overlap with it")]
    OverlappingPaths,
    #[error("target path exists and is not a directory")]
    TargetNotDirectory,
    #[error("target directory must be empty")]
    TargetNotEmpty,
    #[error("a previous import staging directory is still present; remove it manually")]
    StagingExists,
    #[error("source database failed integrity or schema validation")]
    InvalidDatabase,
    #[error("source contains an invalid PDF file")]
    InvalidPdf,
    #[error("source PDF directory contains unsupported entries")]
    UnsupportedPdfEntry,
    #[error("source local configuration is not valid JSON")]
    InvalidConfig,
    #[error("staged copy verification failed")]
    VerificationFailed,
    #[error("filesystem operation failed")]
    Filesystem(#[from] io::Error),
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("storage validation failed: {0}")]
    Storage(#[from] StorageError),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportRequest {
    pub source_dir: PathBuf,
    pub target_dir: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDataSummary {
    pub tables: BTreeMap<String, i64>,
    pub paper_count: i64,
    pub rating_count: i64,
    pub favorite_count: i64,
    pub annotation_count: i64,
    pub pdf_file_count: i64,
    pub pdf_bytes: u64,
    pub config_files: Vec<String>,
    pub skipped_entries: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LegacyImportStage {
    Validate,
    Database,
    Pdfs,
    Config,
    Finalize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportProgress {
    pub stage: LegacyImportStage,
    pub percent: u8,
    pub completed: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportReport {
    pub source_dir: String,
    pub target_dir: String,
    pub tables: BTreeMap<String, i64>,
    pub paper_count: i64,
    pub added_tables: Vec<String>,
    pub pdf_file_count: i64,
    pub pdf_bytes: u64,
    pub copied_config_files: Vec<String>,
    pub skipped_entries: Vec<String>,
    pub verified: bool,
    pub source_preserved: bool,
}

struct PdfEntry {
    path: PathBuf,
    name: OsString,
    size: u64,
}

/// Inspect a legacy data directory without modifying it.
pub async fn inspect_legacy_data(
    source_dir: impl AsRef<Path>,
) -> Result<LegacyDataSummary, ImportError> {
    let source = validate_source(source_dir.as_ref())?;
    let temp = tempfile::tempdir()?;
    let snapshot = temp.path().join(DATABASE_FILE);
    snapshot_database(&source.join(DATABASE_FILE), &snapshot).await?;
    set_private_file_permissions(&snapshot)?;
    let tables = read_table_counts(&snapshot).await?;
    if !tables.contains_key("meta") || !tables.contains_key("papers") {
        return Err(ImportError::InvalidDatabase);
    }

    let pdfs = collect_pdf_files(&source).await?;
    let pdf_bytes = pdfs.iter().map(|entry| entry.size).sum();
    for entry in &pdfs {
        verify_pdf_header(&entry.path).await?;
    }

    Ok(LegacyDataSummary {
        paper_count: table_count(&tables, "papers"),
        rating_count: table_count(&tables, "feedback"),
        favorite_count: table_count(&tables, "favorites"),
        annotation_count: table_count(&tables, "pdf_annotations"),
        tables,
        pdf_file_count: pdfs.len() as i64,
        pdf_bytes,
        config_files: existing_config_files(&source),
        skipped_entries: skipped_source_entries(&source),
    })
}

/// Import a legacy data directory into a new or empty target directory.
pub async fn import_legacy_data(
    request: LegacyImportRequest,
) -> Result<LegacyImportReport, ImportError> {
    import_legacy_data_with_progress(request, |_| {}).await
}

/// Import a legacy data directory and report progress through `on_progress`.
pub async fn import_legacy_data_with_progress(
    request: LegacyImportRequest,
    mut on_progress: impl FnMut(&LegacyImportProgress),
) -> Result<LegacyImportReport, ImportError> {
    let mut report_progress =
        |stage: LegacyImportStage, percent: u8, completed: u64, total: u64| {
            on_progress(&LegacyImportProgress {
                stage,
                percent,
                completed,
                total,
            });
        };
    report_progress(LegacyImportStage::Validate, 2, 0, 0);

    let source = validate_source(&request.source_dir)?;
    let target = validate_target(&request.target_dir, &source)?;
    let staging = staging_path(&target)?;
    if std_fs::symlink_metadata(&staging).is_ok() {
        return Err(ImportError::StagingExists);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).await?;
    }
    report_progress(LegacyImportStage::Validate, 5, 0, 0);

    let result = run_import(&source, &target, &staging, &mut report_progress).await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging).await;
    }
    result
}

async fn run_import(
    source: &Path,
    target: &Path,
    staging: &Path,
    report_progress: &mut impl FnMut(LegacyImportStage, u8, u64, u64),
) -> Result<LegacyImportReport, ImportError> {
    fs::create_dir(staging).await?;
    set_private_directory_permissions(staging)?;

    report_progress(LegacyImportStage::Database, 10, 0, 0);
    let staged_database = staging.join(DATABASE_FILE);
    snapshot_database(&source.join(DATABASE_FILE), &staged_database).await?;
    set_private_file_permissions(&staged_database)?;
    let pre_counts = read_table_counts(&staged_database).await?;
    if !pre_counts.contains_key("meta") || !pre_counts.contains_key("papers") {
        return Err(ImportError::InvalidDatabase);
    }
    report_progress(LegacyImportStage::Database, 25, 0, 0);

    let storage = Storage::open(&staged_database).await?;
    let bootstrap_result = storage.bootstrap().await;
    storage.close().await;
    bootstrap_result.map_err(|_| ImportError::InvalidDatabase)?;
    let post_counts = read_table_counts(&staged_database).await?;
    for (table, before) in &pre_counts {
        let after = post_counts.get(table).copied().unwrap_or(0);
        if after < *before {
            return Err(ImportError::VerificationFailed);
        }
    }
    let added_tables = post_counts
        .keys()
        .filter(|table| !pre_counts.contains_key(*table))
        .cloned()
        .collect::<Vec<_>>();
    report_progress(LegacyImportStage::Database, 40, 0, 0);

    let pdfs = collect_pdf_files(source).await?;
    let total_pdfs = pdfs.len() as u64;
    let staged_pdfs = staging.join(PDF_DIRECTORY);
    fs::create_dir(&staged_pdfs).await?;
    set_private_directory_permissions(&staged_pdfs)?;
    let mut pdf_bytes = 0u64;
    for (index, entry) in pdfs.iter().enumerate() {
        let copied = copy_validated_pdf(&entry.path, &staged_pdfs.join(&entry.name)).await?;
        if copied != entry.size {
            return Err(ImportError::VerificationFailed);
        }
        pdf_bytes += copied;
        let completed = index as u64 + 1;
        let percent = 45 + (35 * completed / total_pdfs.max(1)) as u8;
        report_progress(
            LegacyImportStage::Pdfs,
            percent.min(80),
            completed,
            total_pdfs,
        );
    }
    report_progress(LegacyImportStage::Pdfs, 80, total_pdfs, total_pdfs);

    let copied_config_files = copy_config_files(source, staging).await?;
    write_paths_config(staging, target).await?;
    report_progress(LegacyImportStage::Config, 90, 0, 0);

    report_progress(LegacyImportStage::Finalize, 95, 0, 0);
    install_staging(staging, target).await?;
    report_progress(LegacyImportStage::Finalize, 100, 0, 0);

    Ok(LegacyImportReport {
        source_dir: source.to_string_lossy().into_owned(),
        target_dir: target.to_string_lossy().into_owned(),
        paper_count: table_count(&post_counts, "papers"),
        tables: post_counts,
        added_tables,
        pdf_file_count: total_pdfs as i64,
        pdf_bytes,
        copied_config_files,
        skipped_entries: skipped_source_entries(source),
        verified: true,
        source_preserved: true,
    })
}

fn validate_source(source_dir: &Path) -> Result<PathBuf, ImportError> {
    if !source_dir.is_absolute() || source_dir.to_str().is_none() {
        return Err(ImportError::InvalidPath);
    }
    let source = std_fs::canonicalize(source_dir).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            ImportError::SourceMissing
        } else {
            ImportError::Filesystem(error)
        }
    })?;
    if !source.is_dir() {
        return Err(ImportError::SourceMissing);
    }
    if source.to_str().is_none() {
        return Err(ImportError::InvalidPath);
    }
    match std_fs::symlink_metadata(source.join(DATABASE_FILE)) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(source),
        _ => Err(ImportError::SourceDatabaseMissing),
    }
}

fn validate_target(target_dir: &Path, source: &Path) -> Result<PathBuf, ImportError> {
    if !target_dir.is_absolute() || target_dir.to_str().is_none() {
        return Err(ImportError::InvalidPath);
    }
    let target = resolve_target_path(target_dir)?;
    if target.to_str().is_none() || target.file_name().is_none() {
        return Err(ImportError::InvalidPath);
    }
    if target == source || target.starts_with(source) || source.starts_with(&target) {
        return Err(ImportError::OverlappingPaths);
    }
    match std_fs::symlink_metadata(&target) {
        Ok(metadata) => {
            if !metadata.file_type().is_dir() {
                return Err(ImportError::TargetNotDirectory);
            }
            if std_fs::read_dir(&target)?.next().is_some() {
                return Err(ImportError::TargetNotEmpty);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(ImportError::Filesystem(error)),
    }
    Ok(target)
}

fn resolve_target_path(target_dir: &Path) -> Result<PathBuf, ImportError> {
    let mut probe = target_dir.to_path_buf();
    let mut suffix: Vec<OsString> = Vec::new();
    loop {
        match std_fs::symlink_metadata(&probe) {
            Ok(_) => {
                let mut resolved = std_fs::canonicalize(&probe)?;
                for part in suffix.iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = probe
                    .file_name()
                    .ok_or(ImportError::InvalidPath)?
                    .to_os_string();
                suffix.push(name);
                probe = probe
                    .parent()
                    .ok_or(ImportError::InvalidPath)?
                    .to_path_buf();
                if probe.as_os_str().is_empty() {
                    return Err(ImportError::InvalidPath);
                }
            }
            Err(error) => return Err(ImportError::Filesystem(error)),
        }
    }
}

fn staging_path(target: &Path) -> Result<PathBuf, ImportError> {
    let name = target.file_name().ok_or(ImportError::InvalidPath)?;
    let mut staging_name = name.to_os_string();
    staging_name.push(".importing");
    Ok(target.with_file_name(staging_name))
}

async fn snapshot_database(source: &Path, destination: &Path) -> Result<(), ImportError> {
    let destination_text = destination.to_str().ok_or(ImportError::InvalidPath)?;
    let sidecar = |suffix: &str| {
        let mut name = source.as_os_str().to_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    let has_wal_sidecars = std_fs::symlink_metadata(sidecar("-wal")).is_ok()
        || std_fs::symlink_metadata(sidecar("-shm")).is_ok();
    let mut options = SqliteConnectOptions::new()
        .filename(source)
        .create_if_missing(false);
    options = if has_wal_sidecars {
        options.read_only(true)
    } else {
        options.read_only(true).immutable(true)
    };
    let mut connection = SqliteConnection::connect_with(&options).await?;
    let escaped = destination_text.replace('\'', "''");
    sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{escaped}'")))
        .execute(&mut connection)
        .await?;
    connection.close().await?;
    Ok(())
}

async fn read_table_counts(database: &Path) -> Result<BTreeMap<String, i64>, ImportError> {
    let options = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .read_only(true);
    let mut connection = SqliteConnection::connect_with(&options).await?;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&mut connection)
    .await?;
    let mut counts = BTreeMap::new();
    for name in names {
        let quoted = name.replace('"', "\"\"");
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM \"{quoted}\"",
        )))
        .fetch_one(&mut connection)
        .await?;
        counts.insert(name, count);
    }
    connection.close().await?;
    Ok(counts)
}

fn table_count(tables: &BTreeMap<String, i64>, name: &str) -> i64 {
    tables.get(name).copied().unwrap_or(0)
}

async fn collect_pdf_files(source: &Path) -> Result<Vec<PdfEntry>, ImportError> {
    let pdf_dir = source.join(PDF_DIRECTORY);
    let metadata = match std_fs::symlink_metadata(&pdf_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(ImportError::Filesystem(error)),
    };
    if !metadata.file_type().is_dir() {
        return Err(ImportError::UnsupportedPdfEntry);
    }
    let mut entries = Vec::new();
    let mut reader = fs::read_dir(&pdf_dir).await?;
    while let Some(entry) = reader.next_entry().await? {
        let file_type = entry.file_type().await?;
        if !file_type.is_file() {
            return Err(ImportError::UnsupportedPdfEntry);
        }
        let path = entry.path();
        let size = entry.metadata().await?.len();
        entries.push(PdfEntry {
            path,
            name: entry.file_name(),
            size,
        });
    }
    entries.sort_by_key(|entry| entry.name.clone());
    Ok(entries)
}

async fn verify_pdf_header(path: &Path) -> Result<(), ImportError> {
    let mut file = fs::File::open(path).await?;
    let mut header = [0u8; 5];
    file.read_exact(&mut header)
        .await
        .map_err(|_| ImportError::InvalidPdf)?;
    if &header != b"%PDF-" {
        return Err(ImportError::InvalidPdf);
    }
    Ok(())
}

async fn copy_validated_pdf(source: &Path, destination: &Path) -> Result<u64, ImportError> {
    verify_pdf_header(source).await?;
    let mut input = fs::File::open(source).await?;
    let expected_size = input.metadata().await?.len();
    input.seek(SeekFrom::Start(0)).await?;
    let mut output = fs::File::create(destination).await?;
    let copied = tokio::io::copy(&mut input, &mut output).await?;
    output.flush().await?;
    output.sync_all().await?;
    drop(output);
    drop(input);
    set_private_file_permissions(destination)?;
    if copied != expected_size || !files_equal(source, destination).await? {
        return Err(ImportError::VerificationFailed);
    }
    Ok(copied)
}

async fn files_equal(first: &Path, second: &Path) -> Result<bool, ImportError> {
    let mut first_file = fs::File::open(first).await?;
    let mut second_file = fs::File::open(second).await?;
    let mut remaining = first_file.metadata().await?.len();
    if remaining != second_file.metadata().await?.len() {
        return Ok(false);
    }
    let mut first_buffer = vec![0u8; COPY_BUFFER_SIZE];
    let mut second_buffer = vec![0u8; COPY_BUFFER_SIZE];
    while remaining > 0 {
        let chunk = remaining.min(COPY_BUFFER_SIZE as u64) as usize;
        first_file.read_exact(&mut first_buffer[..chunk]).await?;
        second_file.read_exact(&mut second_buffer[..chunk]).await?;
        if first_buffer[..chunk] != second_buffer[..chunk] {
            return Ok(false);
        }
        remaining -= chunk as u64;
    }
    Ok(true)
}

fn existing_config_files(source: &Path) -> Vec<String> {
    OPTIONAL_CONFIG_FILES
        .iter()
        .filter(|relative| source.join(relative).is_file())
        .map(|relative| (*relative).to_owned())
        .collect()
}

fn skipped_source_entries(source: &Path) -> Vec<String> {
    SKIPPED_SOURCE_ENTRIES
        .iter()
        .filter(|name| source.join(name).exists())
        .map(|name| (*name).to_owned())
        .collect()
}

async fn copy_config_files(source: &Path, staging: &Path) -> Result<Vec<String>, ImportError> {
    let mut copied = Vec::new();
    for relative in OPTIONAL_CONFIG_FILES {
        let source_file = source.join(relative);
        let metadata = match std_fs::symlink_metadata(&source_file) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(ImportError::Filesystem(error)),
        };
        if !metadata.file_type().is_file() {
            return Err(ImportError::InvalidConfig);
        }
        let bytes = fs::read(&source_file).await?;
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| ImportError::InvalidConfig)?;
        if !value.is_object() {
            return Err(ImportError::InvalidConfig);
        }
        if relative == "collector-journals.json"
            && value
                .get("journals")
                .is_some_and(|journals| !journals.is_array())
        {
            return Err(ImportError::InvalidConfig);
        }
        let destination = staging.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).await?;
            set_private_directory_permissions(parent)?;
        }
        fs::write(&destination, &bytes).await?;
        set_private_file_permissions(&destination)?;
        copied.push(relative.to_owned());
    }
    Ok(copied)
}

async fn write_paths_config(staging: &Path, target: &Path) -> Result<(), ImportError> {
    let target_text = target.to_str().ok_or(ImportError::InvalidPath)?;
    let payload = serde_json::json!({
        "dataDir": target_text,
        "dbPath": target.join(DATABASE_FILE).to_string_lossy(),
        "pdfDir": target.join(PDF_DIRECTORY).to_string_lossy(),
    });
    let mut bytes = serde_json::to_vec_pretty(&payload).map_err(|_| ImportError::InvalidConfig)?;
    bytes.push(b'\n');
    let destination = staging.join(PATHS_CONFIG_FILE);
    fs::write(&destination, bytes).await?;
    set_private_file_permissions(&destination)?;
    Ok(())
}

async fn install_staging(staging: &Path, target: &Path) -> Result<(), ImportError> {
    match fs::symlink_metadata(target).await {
        Ok(metadata) => {
            if !metadata.file_type().is_dir() {
                return Err(ImportError::TargetNotDirectory);
            }
            let mut reader = fs::read_dir(target).await?;
            if reader.next_entry().await?.is_some() {
                return Err(ImportError::TargetNotEmpty);
            }
            fs::remove_dir(target).await?;
            if let Err(error) = fs::rename(staging, target).await {
                let _ = fs::create_dir(target).await;
                return Err(ImportError::Filesystem(error));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::rename(staging, target).await?;
        }
        Err(error) => return Err(ImportError::Filesystem(error)),
    }
    Ok(())
}
