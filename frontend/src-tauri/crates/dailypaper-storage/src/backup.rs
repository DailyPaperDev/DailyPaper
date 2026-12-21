//! Verified local backup, inspection and restore for the private database and PDFs.

use std::{
    collections::HashSet,
    fmt, fs as std_fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::{Builder as TempBuilder, TempDir};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const BACKUP_VERSION: u32 = 1;
const SCHEMA_VERSION: u32 = 1;
const DATABASE_ENTRY: &str = "database.sqlite";
const MANIFEST_ENTRY: &str = "manifest.json";
const MANIFEST_MAX_BYTES: u64 = 1024 * 1024;
const REQUIRED_TABLES: [&str; 16] = [
    "meta",
    "journals",
    "runs",
    "papers",
    "keywords",
    "paper_keywords",
    "feedback",
    "rating_archives",
    "recommendation_profile",
    "daily_recommendations",
    "favorites",
    "app_settings",
    "local_pdfs",
    "pdf_annotations",
    "ai_providers",
    "paper_insights",
];

#[derive(Debug)]
pub struct BackupError(pub String);

impl BackupError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for BackupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for BackupError {}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub version: u32,
    pub schema_version: u32,
    pub database: String,
    pub pdf_count: usize,
    pub files: Vec<BackupFileEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub archive: String,
    pub database: String,
    pub pdf_files: usize,
    pub bytes: u64,
    pub contains_secrets: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupInspectResult {
    pub ok: bool,
    pub version: u32,
    pub files: usize,
    pub pdf_files: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreResult {
    pub ok: bool,
    pub dry_run: bool,
    pub database: String,
    pub pdf_dir: String,
    pub pdf_files: usize,
    pub rollback: Option<String>,
}

fn error_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(raw)
}

fn normalize_absolute(path: &Path, base: &Path) -> PathBuf {
    let combined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in combined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn resolve_argument(raw: &Path) -> Result<PathBuf, BackupError> {
    let text = raw.to_string_lossy();
    let current = std::env::current_dir()
        .map_err(|error| BackupError::new(format!("无法解析路径：{error}")))?;
    let normalized = normalize_absolute(&expand_tilde(&text), &current);
    Ok(std_fs::canonicalize(&normalized).unwrap_or(normalized))
}

fn validate_archive_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\\') {
        return false;
    }
    name.split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

async fn snapshot_database(source: &Path, destination: &Path) -> Result<(), BackupError> {
    if !source.is_file() {
        return Err(BackupError::new(format!(
            "源数据库不存在：{}",
            error_path(source)
        )));
    }
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    }
    let has_wal_sidecars = std_fs::symlink_metadata(sidecar_path(source, "-wal")).is_ok()
        || std_fs::symlink_metadata(sidecar_path(source, "-shm")).is_ok();
    let options = SqliteConnectOptions::new()
        .filename(source)
        .create_if_missing(false)
        .read_only(true)
        .immutable(!has_wal_sidecars);
    let mut connection = SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let destination_text = destination.to_string_lossy().into_owned();
    let escaped = destination_text.replace('\'', "''");
    let result = sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{escaped}'")))
        .execute(&mut connection)
        .await
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")));
    let _ = connection.close().await;
    result.map(|_| ())
}

async fn collect_pdf_files(
    root: &Path,
    current: &Path,
    output: &mut Vec<(String, PathBuf)>,
) -> Result<(), BackupError> {
    let mut entries = match tokio::fs::read_dir(current).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(BackupError::new(format!("备份失败，原数据未改动：{error}")));
        }
    };
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?
    {
        let file_type = entry
            .file_type()
            .await
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            Box::pin(collect_pdf_files(root, &path, output)).await?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| BackupError::new(format!("PDF 文件路径不安全：{error}")))?;
            let relative_text = relative
                .to_str()
                .ok_or_else(|| BackupError::new("PDF 文件路径不安全：文件名不是有效的 UTF-8"))?;
            let archive_name = format!("pdfs/{}", relative_text.replace('\\', "/"));
            if !validate_archive_name(&archive_name) || relative_text.contains('\\') {
                return Err(BackupError::new(format!(
                    "PDF 文件路径不安全：{relative_text}"
                )));
            }
            output.push((archive_name, path));
        }
    }
    Ok(())
}

async fn sha256_file(path: &Path) -> Result<(u64, String), BackupError> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = tokio::io::AsyncReadExt::read(&mut file, &mut buffer)
            .await
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok((total, sha256))
}

fn write_zip_archive(
    archive_path: &Path,
    snapshot_path: &Path,
    pdf_files: &[(String, PathBuf)],
    manifest: &BackupManifest,
) -> Result<(), BackupError> {
    let parent = archive_path
        .parent()
        .ok_or_else(|| BackupError::new("备份目标路径无效"))?;
    let temp = TempBuilder::new()
        .prefix(".dailypaper-backup-")
        .tempdir_in(parent)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let staged = temp.path().join("backup.zip");
    let mut writer = ZipWriter::new(
        std_fs::File::create(&staged)
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?,
    );
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let write_entry = |writer: &mut ZipWriter<std_fs::File>,
                       name: &str,
                       source: &Path|
     -> Result<(), BackupError> {
        writer
            .start_file(name, options)
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
        let mut file = std_fs::File::open(source)
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
        io::copy(&mut file, writer)
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
        Ok(())
    };
    write_entry(&mut writer, DATABASE_ENTRY, snapshot_path)?;
    for (archive_name, source) in pdf_files {
        write_entry(&mut writer, archive_name, source)?;
    }
    writer
        .start_file(MANIFEST_ENTRY, options)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let manifest_bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    writer
        .write_all(&manifest_bytes)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    writer
        .finish()
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std_fs::set_permissions(&staged, std_fs::Permissions::from_mode(0o600))
            .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    }
    let handle = std_fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&staged)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    handle
        .sync_all()
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    drop(handle);
    match std_fs::hard_link(&staged, archive_path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(BackupError::new(
            format!("备份目标已存在，不覆盖：{}", error_path(archive_path)),
        )),
        Err(error) => Err(BackupError::new(format!("备份失败，原数据未改动：{error}"))),
    }
}

pub async fn create_backup(
    archive_path: impl AsRef<Path>,
    db_path: impl AsRef<Path>,
    pdf_dir: impl AsRef<Path>,
) -> Result<BackupResult, BackupError> {
    let archive = resolve_argument(archive_path.as_ref())?;
    let database = resolve_argument(db_path.as_ref())?;
    let pdf_root = resolve_argument(pdf_dir.as_ref())?;
    if archive.exists() {
        return Err(BackupError::new(format!(
            "备份目标已存在，不覆盖：{}",
            error_path(&archive)
        )));
    }
    let parent = archive
        .parent()
        .ok_or_else(|| BackupError::new("备份目标路径无效"))?;
    std_fs::create_dir_all(parent)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let temp = TempBuilder::new()
        .prefix(".dailypaper-backup-")
        .tempdir_in(parent)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?;
    let snapshot = temp.path().join(DATABASE_ENTRY);
    snapshot_database(&database, &snapshot).await?;
    let mut pdf_files = Vec::new();
    if pdf_root.is_dir() {
        collect_pdf_files(&pdf_root, &pdf_root, &mut pdf_files).await?;
    }
    pdf_files.sort_by(|left, right| left.0.cmp(&right.0));

    let (snapshot_size, snapshot_sha) = sha256_file(&snapshot).await?;
    let mut entries = vec![BackupFileEntry {
        path: DATABASE_ENTRY.to_owned(),
        size: snapshot_size,
        sha256: snapshot_sha,
    }];
    for (archive_name, source) in &pdf_files {
        let (size, sha256) = sha256_file(source).await?;
        entries.push(BackupFileEntry {
            path: archive_name.clone(),
            size,
            sha256,
        });
    }
    let manifest = BackupManifest {
        version: BACKUP_VERSION,
        schema_version: SCHEMA_VERSION,
        database: error_path(&database),
        pdf_count: pdf_files.len(),
        files: entries,
    };
    let pdf_count = pdf_files.len();
    let archive_for_zip = archive.clone();
    let snapshot_for_zip = snapshot.clone();
    tokio::task::spawn_blocking(move || {
        write_zip_archive(&archive_for_zip, &snapshot_for_zip, &pdf_files, &manifest)
    })
    .await
    .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))??;
    drop(temp);
    let bytes = std_fs::metadata(&archive)
        .map_err(|error| BackupError::new(format!("备份失败，原数据未改动：{error}")))?
        .len();
    Ok(BackupResult {
        archive: error_path(&archive),
        database: error_path(&database),
        pdf_files: pdf_count,
        bytes,
        contains_secrets: true,
    })
}

fn parse_manifest(raw: &[u8], names: &HashSet<String>) -> Result<BackupManifest, BackupError> {
    let value: serde_json::Value = serde_json::from_slice(raw)
        .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
    if !value.is_object() {
        return Err(BackupError::new("备份清单格式无效"));
    }
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .filter(|version| *version == BACKUP_VERSION as u64)
        .ok_or_else(|| {
            let raw_version = value
                .get("version")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            BackupError::new(format!("不支持的备份版本：{raw_version}"))
        })? as u32;
    let schema_version = value
        .get("schemaVersion")
        .and_then(serde_json::Value::as_u64)
        .filter(|version| *version == SCHEMA_VERSION as u64)
        .ok_or_else(|| {
            let raw_version = value
                .get("schemaVersion")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            BackupError::new(format!("不支持的数据库 schema 版本：{raw_version}"))
        })? as u32;
    let files_value = value
        .get("files")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| BackupError::new("备份清单格式无效"))?;
    let mut entries = Vec::with_capacity(files_value.len());
    for entry in files_value {
        let object = entry
            .as_object()
            .ok_or_else(|| BackupError::new("备份清单格式无效"))?;
        let path = object
            .get("path")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| BackupError::new("备份清单中的文件信息无效"))?;
        let size = object
            .get("size")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| BackupError::new("备份清单中的文件信息无效"))?;
        let sha256 = object
            .get("sha256")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| BackupError::new("备份清单中的文件信息无效"))?;
        entries.push(BackupFileEntry {
            path: path.to_owned(),
            size,
            sha256: sha256.to_owned(),
        });
    }
    let expected: HashSet<String> = entries.iter().map(|entry| entry.path.clone()).collect();
    if expected.len() != entries.len() {
        return Err(BackupError::new("备份文件列表与清单不一致"));
    }
    let actual: HashSet<String> = names
        .iter()
        .filter(|name| name.as_str() != MANIFEST_ENTRY)
        .cloned()
        .collect();
    if expected != actual || !expected.contains(DATABASE_ENTRY) {
        return Err(BackupError::new("备份文件列表与清单不一致"));
    }
    if expected
        .iter()
        .any(|name| name != DATABASE_ENTRY && !name.starts_with("pdfs/"))
    {
        return Err(BackupError::new("备份包含不支持的文件路径"));
    }
    let pdf_count = expected
        .iter()
        .filter(|name| name.starts_with("pdfs/"))
        .count();
    let manifest_pdf_count = value
        .get("pdfCount")
        .and_then(serde_json::Value::as_u64)
        .map(|count| count as usize);
    if manifest_pdf_count != Some(pdf_count) {
        return Err(BackupError::new("备份中的 PDF 数量与清单不一致"));
    }
    let database = value
        .get("database")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    Ok(BackupManifest {
        version,
        schema_version,
        database,
        pdf_count,
        files: entries,
    })
}

fn extract_archive(archive_path: &Path, destination: &Path) -> Result<BackupManifest, BackupError> {
    if !archive_path.is_file() {
        return Err(BackupError::new(format!(
            "备份文件不存在：{}",
            error_path(archive_path)
        )));
    }
    let bytes = std_fs::read(archive_path)
        .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
    let mut archive = ZipArchive::new(io::Cursor::new(bytes))
        .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
    let count = archive.len();
    let mut names = Vec::with_capacity(count);
    let mut manifest_size = None;
    for index in 0..count {
        let entry = archive
            .by_index(index)
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        let name = entry
            .name()
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?
            .into_owned();
        if name == MANIFEST_ENTRY {
            manifest_size = Some(entry.size());
        }
        names.push(name);
    }
    let unique: HashSet<&String> = names.iter().collect();
    if unique.len() != names.len()
        || !names.iter().any(|name| name == MANIFEST_ENTRY)
        || manifest_size.is_some_and(|size| size > MANIFEST_MAX_BYTES)
    {
        return Err(BackupError::new("备份清单缺失或归档包含重复文件名"));
    }
    for name in &names {
        if !validate_archive_name(name) {
            return Err(BackupError::new(format!("备份包含不安全路径：{name}")));
        }
    }
    let manifest_raw = {
        let mut entry = archive
            .by_name(MANIFEST_ENTRY)
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        let mut raw = Vec::new();
        entry
            .read_to_end(&mut raw)
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        raw
    };
    let name_set: HashSet<String> = names.into_iter().collect();
    let manifest = parse_manifest(&manifest_raw, &name_set)?;
    for entry in &manifest.files {
        let mut source = archive
            .by_name(&entry.path)
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        if source.size() != entry.size {
            return Err(BackupError::new(format!("校验失败：{}", entry.path)));
        }
        let target = destination.join(&entry.path);
        if let Some(parent) = target.parent() {
            std_fs::create_dir_all(parent)
                .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        }
        let mut output = std_fs::File::create(&target)
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        let mut hasher = Sha256::new();
        let mut size = 0u64;
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            let read = source
                .read(&mut buffer)
                .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
            if read == 0 {
                break;
            }
            size += read as u64;
            hasher.update(&buffer[..read]);
            output
                .write_all(&buffer[..read])
                .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        }
        output
            .flush()
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
        let digest = hasher.finalize();
        let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        if size != entry.size || sha256 != entry.sha256 {
            return Err(BackupError::new(format!("校验失败：{}", entry.path)));
        }
    }
    Ok(manifest)
}

async fn validate_backup_database(database: &Path) -> Result<(), BackupError> {
    let options = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .read_only(true)
        .immutable(true);
    let mut connection = SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| BackupError::new(format!("备份数据库无法读取或校验：{error}")))?;
    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut connection)
        .await
        .map_err(|error| BackupError::new(format!("备份数据库无法读取或校验：{error}")))?;
    if integrity != "ok" {
        let _ = connection.close().await;
        return Err(BackupError::new("备份数据库完整性检查失败"));
    }
    let tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table'")
            .fetch_all(&mut connection)
            .await
            .map_err(|error| BackupError::new(format!("备份数据库无法读取或校验：{error}")))?;
    let _ = connection.close().await;
    let missing = REQUIRED_TABLES
        .iter()
        .filter(|required| !tables.iter().any(|table| table == *required))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(BackupError::new("备份数据库缺少当前版本所需的数据表"));
    }
    Ok(())
}

async fn validated_entries(
    archive_path: &Path,
    destination: &Path,
) -> Result<BackupManifest, BackupError> {
    let archive = archive_path.to_path_buf();
    let destination_owned = destination.to_path_buf();
    let manifest =
        tokio::task::spawn_blocking(move || extract_archive(&archive, &destination_owned))
            .await
            .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))??;
    validate_backup_database(&destination.join(DATABASE_ENTRY)).await?;
    Ok(manifest)
}

pub async fn inspect_backup(
    archive_path: impl AsRef<Path>,
) -> Result<BackupInspectResult, BackupError> {
    let archive = resolve_argument(archive_path.as_ref())?;
    let temp = TempBuilder::new()
        .prefix("dailypaper-backup-check-")
        .tempdir()
        .map_err(|error| BackupError::new(format!("备份损坏或无法读取：{error}")))?;
    let manifest = validated_entries(&archive, temp.path()).await?;
    Ok(BackupInspectResult {
        ok: true,
        version: manifest.version,
        files: manifest.files.len(),
        pdf_files: manifest.pdf_count,
    })
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), BackupError> {
    std_fs::create_dir_all(destination)
        .map_err(|error| BackupError::new(format!("无法准备 PDF 恢复文件：{error}")))?;
    let entries = match std_fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(BackupError::new(format!("无法准备 PDF 恢复文件：{error}")));
        }
    };
    for entry in entries {
        let entry =
            entry.map_err(|error| BackupError::new(format!("无法准备 PDF 恢复文件：{error}")))?;
        let file_type = entry
            .file_type()
            .map_err(|error| BackupError::new(format!("无法准备 PDF 恢复文件：{error}")))?;
        if file_type.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std_fs::copy(entry.path(), &target)
                .map_err(|error| BackupError::new(format!("无法准备 PDF 恢复文件：{error}")))?;
        }
    }
    Ok(())
}

fn rename_or_error(source: &Path, destination: &Path) -> Result<(), io::Error> {
    std_fs::rename(source, destination)
}

fn cleanup_path(path: &Path) {
    let _ = match std_fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            std_fs::remove_dir_all(path)
        }
        Ok(_) => std_fs::remove_file(path),
        Err(_) => Ok(()),
    };
}

fn set_database_permissions(path: &Path) -> Result<(), io::Error> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std_fs::set_permissions(path, std_fs::Permissions::from_mode(0o600))?;
    }
    let _ = path;
    Ok(())
}

pub async fn restore_backup(
    archive_path: impl AsRef<Path>,
    db_path: impl AsRef<Path>,
    pdf_dir: impl AsRef<Path>,
    overwrite: bool,
    dry_run: bool,
) -> Result<BackupRestoreResult, BackupError> {
    let archive = resolve_argument(archive_path.as_ref())?;
    let database = resolve_argument(db_path.as_ref())?;
    let pdf_root = resolve_argument(pdf_dir.as_ref())?;
    if database == pdf_root || database.starts_with(&pdf_root) || pdf_root.starts_with(&database) {
        return Err(BackupError::new("数据库文件与 PDF 目录不能互相包含"));
    }
    if database.exists() && !database.is_file() {
        return Err(BackupError::new(format!(
            "数据库目标不是文件：{}",
            error_path(&database)
        )));
    }
    if pdf_root.exists() && !pdf_root.is_dir() {
        return Err(BackupError::new(format!(
            "PDF 目标不是目录：{}",
            error_path(&pdf_root)
        )));
    }
    let pdf_target_exists = pdf_root.exists();
    let pdf_exists = pdf_target_exists
        && std_fs::read_dir(&pdf_root)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
    let database_exists = database.exists();
    if (database_exists || pdf_exists) && !overwrite {
        return Err(BackupError::new(
            "目标位置已有数据；如需替换，请先备份并显式指定 --overwrite",
        ));
    }
    if let Some(parent) = database.parent() {
        std_fs::create_dir_all(parent)
            .map_err(|error| BackupError::new(format!("恢复失败：{error}")))?;
    }
    if let Some(parent) = pdf_root.parent() {
        std_fs::create_dir_all(parent)
            .map_err(|error| BackupError::new(format!("恢复失败：{error}")))?;
    }
    let stage = TempBuilder::new()
        .prefix(".dailypaper-restore-")
        .tempdir_in(database.parent().unwrap_or(Path::new(".")))
        .map_err(|error| BackupError::new(format!("恢复失败：{error}")))?;
    let manifest = validated_entries(&archive, stage.path()).await?;
    let staged_database = stage.path().join(DATABASE_ENTRY);
    let staged_pdf = stage.path().join("pdfs");
    if dry_run {
        return Ok(BackupRestoreResult {
            ok: true,
            dry_run: true,
            database: error_path(&database),
            pdf_dir: error_path(&pdf_root),
            pdf_files: manifest.pdf_count,
            rollback: None,
        });
    }

    let mut rollback: Option<PathBuf> = None;
    if database_exists || pdf_exists {
        if !database_exists {
            return Err(BackupError::new(
                "目标 PDF 目录已有数据但数据库缺失，无法生成完整回滚备份",
            ));
        }
        let database_name = database
            .file_name()
            .ok_or_else(|| BackupError::new("数据库目标路径无效"))?
            .to_string_lossy()
            .into_owned();
        let rollback_path = database.with_file_name(format!("{database_name}.rollback.zip"));
        if rollback_path.exists() {
            return Err(BackupError::new(format!(
                "回滚备份已存在，不覆盖：{}",
                error_path(&rollback_path)
            )));
        }
        create_backup(&rollback_path, &database, &pdf_root).await?;
        rollback = Some(rollback_path);
    }

    let pdf_name = pdf_root
        .file_name()
        .ok_or_else(|| BackupError::new("PDF 目标路径无效"))?
        .to_string_lossy()
        .into_owned();
    let old_pdf = pdf_root.with_file_name(format!(".{pdf_name}.dailypaper-rollback"));
    if old_pdf.exists() {
        return Err(BackupError::new(format!(
            "回滚目录已存在：{}",
            error_path(&old_pdf)
        )));
    }
    let pdf_parent = pdf_root
        .parent()
        .ok_or_else(|| BackupError::new("PDF 目标路径无效"))?;
    let install_root: TempDir = TempBuilder::new()
        .prefix(".dailypaper-restore-")
        .tempdir_in(pdf_parent)
        .map_err(|error| BackupError::new(format!("恢复失败：{error}")))?;
    let install_pdf = install_root.path().join("pdfs");
    copy_directory(&staged_pdf, &install_pdf)?;

    let old_database = stage.path().join("database.previous");
    let db_wal = sidecar_path(&database, "-wal");
    let db_shm = sidecar_path(&database, "-shm");
    let old_wal = stage.path().join("database.previous-wal");
    let old_shm = stage.path().join("database.previous-shm");
    let mut database_installed = false;
    let mut pdf_installed = false;
    let install_result = (|| -> Result<(), io::Error> {
        if database_exists {
            rename_or_error(&database, &old_database)?;
        }
        if db_wal.exists() {
            rename_or_error(&db_wal, &old_wal)?;
        }
        if db_shm.exists() {
            rename_or_error(&db_shm, &old_shm)?;
        }
        if pdf_target_exists {
            rename_or_error(&pdf_root, &old_pdf)?;
        }
        rename_or_error(&staged_database, &database)?;
        database_installed = true;
        rename_or_error(&install_pdf, &pdf_root)?;
        pdf_installed = true;
        set_database_permissions(&database)?;
        if old_pdf.exists() {
            cleanup_path(&old_pdf);
        }
        Ok(())
    })();
    if let Err(error) = install_result {
        if pdf_installed && pdf_root.exists() {
            cleanup_path(&pdf_root);
        }
        if old_pdf.exists() {
            let _ = std_fs::rename(&old_pdf, &pdf_root);
        }
        if database_installed && database.exists() {
            let _ = std_fs::remove_file(&database);
        }
        if old_database.exists() {
            let _ = std_fs::rename(&old_database, &database);
        }
        if old_wal.exists() {
            let _ = std_fs::rename(&old_wal, &db_wal);
        }
        if old_shm.exists() {
            let _ = std_fs::rename(&old_shm, &db_shm);
        }
        let rollback_text = rollback
            .as_deref()
            .map(error_path)
            .unwrap_or_else(|| "无".to_owned());
        return Err(BackupError::new(format!(
            "恢复失败：{error}; 原数据回滚备份：{rollback_text}"
        )));
    }
    drop(install_root);
    Ok(BackupRestoreResult {
        ok: true,
        dry_run: false,
        database: error_path(&database),
        pdf_dir: error_path(&pdf_root),
        pdf_files: manifest.pdf_count,
        rollback: rollback.map(|path| error_path(&path)),
    })
}
