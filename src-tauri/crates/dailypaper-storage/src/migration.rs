//! Explicit, verifiable migration of the private database, PDFs and local
//! configuration to a new data directory.

use std::{
    collections::BTreeMap,
    fmt, fs as std_fs,
    path::{Path, PathBuf},
};

use dailypaper_paths::{PathConfig, write_path_config};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tokio::io::AsyncWriteExt;

use crate::fs_util::vacuum_into;

const DATABASE_FILE: &str = "radar.db";
const PDF_DIRECTORY: &str = "pdfs";
const AGENT_DIRECTORY: &str = "agent";
const PATHS_CONFIG_FILE: &str = "paths.json";
const OPTIONAL_CONFIG_FILES: [&str; 2] = ["collector-journals.json", "collector-state.json"];
const COLLECTOR_CONFIG_FILE: &str = "config/collector.json";
const APP_CONFIG_FILE: &str = "config/app.json";

const KEY_TABLES: [(&str, &str); 11] = [
    ("meta", "SELECT COUNT(*) FROM meta"),
    ("journals", "SELECT COUNT(*) FROM journals"),
    ("runs", "SELECT COUNT(*) FROM runs"),
    ("papers", "SELECT COUNT(*) FROM papers"),
    ("feedback", "SELECT COUNT(*) FROM feedback"),
    (
        "daily_recommendations",
        "SELECT COUNT(*) FROM daily_recommendations",
    ),
    ("favorites", "SELECT COUNT(*) FROM favorites"),
    ("app_settings", "SELECT COUNT(*) FROM app_settings"),
    ("local_pdfs", "SELECT COUNT(*) FROM local_pdfs"),
    ("rating_archives", "SELECT COUNT(*) FROM rating_archives"),
    (
        "recommendation_profile",
        "SELECT COUNT(*) FROM recommendation_profile",
    ),
];

#[derive(Debug)]
pub struct MigrationError(pub String);

impl MigrationError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for MigrationError {}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationDatabaseReport {
    pub from: String,
    pub to: String,
    pub tables: usize,
    pub counts: BTreeMap<String, i64>,
    pub verified: bool,
    pub backup_kept: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPdfReport {
    pub from: String,
    pub to: String,
    pub files: i64,
    pub bytes: u64,
    pub verified: bool,
    pub backup_kept: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DataMigrationReport {
    pub ok: bool,
    pub changed: bool,
    pub from_data_dir: String,
    pub data_dir: String,
    pub db_path: String,
    pub pdf_dir: String,
    pub config_path: String,
    pub db: MigrationDatabaseReport,
    pub pdfs: MigrationPdfReport,
    pub copied: Vec<String>,
    pub verified: bool,
    pub rollback: String,
}

fn resolve_path(value: &Path) -> Result<PathBuf, MigrationError> {
    let absolute = if value.is_absolute() {
        value.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| MigrationError::new(format!("无法解析绝对路径：{error}")))?
            .join(value)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        use std::path::Component;
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(std_fs::canonicalize(&normalized).unwrap_or(normalized))
}

fn has_env_override() -> bool {
    ["DAILYPAPER_DB_PATH", "DAILYPAPER_PDF_DIR"]
        .iter()
        .any(|name| {
            std::env::var(name)
                .ok()
                .is_some_and(|value| !value.trim().is_empty())
        })
}

fn validate_target(raw: &str, source_dir: &Path) -> Result<PathBuf, MigrationError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(MigrationError::new("请输入新的数据目录"));
    }
    let candidate = Path::new(text);
    if !candidate.is_absolute() {
        return Err(MigrationError::new("请填写绝对路径"));
    }
    let target = resolve_path(candidate)?;
    let source = resolve_path(source_dir)?;
    if target == source {
        return Err(MigrationError::new("新数据目录与当前数据目录相同"));
    }
    // A missing target cannot be canonicalized. Its nearest existing parent
    // resolves aliases and uses the same Windows path prefix as the source.
    let nested_in_source = target.starts_with(&source)
        || (!target.exists()
            && target
                .ancestors()
                .skip(1)
                .find_map(|parent| std_fs::canonicalize(parent).ok())
                .is_some_and(|parent| parent.starts_with(&source)));
    if nested_in_source || source.starts_with(&target) {
        return Err(MigrationError::new(
            "新数据目录不能位于当前数据目录内，也不能包含当前数据目录",
        ));
    }
    if target.exists() {
        if !target.is_dir() {
            return Err(MigrationError::new("目标路径不是文件夹"));
        }
        let mut entries = std_fs::read_dir(&target)
            .map_err(|error| MigrationError::new(format!("无法读取目标目录：{error}")))?;
        if entries.next().is_some() {
            return Err(MigrationError::new("目标目录不是空目录，请选择空文件夹"));
        }
    }
    Ok(target)
}

pub fn validate_data_dir_migration(
    source_db: &Path,
    source_pdf_dir: &Path,
    source_data_dir: &Path,
    data_to: &str,
) -> Result<PathBuf, MigrationError> {
    if has_env_override() {
        return Err(MigrationError::new(
            "检测到环境变量覆盖数据库/PDF 路径，请先移除 DAILYPAPER_DB_PATH / DAILYPAPER_PDF_DIR",
        ));
    }
    let source_db_path = resolve_path(source_db)?;
    let _ = resolve_path(source_pdf_dir)?;
    let source_dir = resolve_path(source_data_dir)?;
    if !source_db_path.is_file() {
        return Err(MigrationError::new(format!(
            "当前数据库不存在：{}",
            source_db_path.display()
        )));
    }
    validate_target(data_to, &source_dir)
}

fn sibling_with_suffix(target: &Path, suffix: &str) -> Result<PathBuf, MigrationError> {
    let name = target
        .file_name()
        .ok_or_else(|| MigrationError::new("目标路径无效"))?;
    let mut new_name = name.to_os_string();
    new_name.push(suffix);
    Ok(target.with_file_name(new_name))
}

async fn sqlite_connection_read_only(
    path: &Path,
    immutable: bool,
) -> Result<SqliteConnection, MigrationError> {
    let mut options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .read_only(true);
    if immutable {
        options = options.immutable(true);
    }
    SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| MigrationError::new(format!("无法读取数据库：{error}")))
}

async fn snapshot_database(source: &Path, destination: &Path) -> Result<(), MigrationError> {
    if !source.is_file() {
        return Err(MigrationError::new(format!(
            "源数据库不存在：{}",
            source.display()
        )));
    }
    if let Some(parent) = destination.parent() {
        std_fs::create_dir_all(parent)
            .map_err(|error| MigrationError::new(format!("无法创建数据库目录：{error}")))?;
    }
    let destination_text = destination.to_string_lossy();
    vacuum_into(source, &destination_text)
        .await
        .map_err(|error| MigrationError::new(format!("数据库迁移失败，原数据未改动：{error}")))
}

async fn table_counts(path: &Path) -> Result<BTreeMap<String, i64>, MigrationError> {
    let mut connection = sqlite_connection_read_only(path, false).await?;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&mut connection)
    .await
    .map_err(|error| MigrationError::new(format!("无法校验数据库：{error}")))?;
    let missing = KEY_TABLES
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !names.iter().any(|existing| existing == name))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        let _ = connection.close().await;
        return Err(MigrationError::new(format!(
            "目标数据库缺少表：{}",
            missing.join(", ")
        )));
    }
    let mut counts = BTreeMap::new();
    for (name, sql) in KEY_TABLES {
        let count: i64 = sqlx::query_scalar(sql)
            .fetch_one(&mut connection)
            .await
            .map_err(|error| MigrationError::new(format!("无法校验数据库：{error}")))?;
        counts.insert(name.to_owned(), count);
    }
    let _ = connection.close().await;
    Ok(counts)
}

async fn copy_file_verified(source: &Path, destination: &Path) -> Result<u64, MigrationError> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| MigrationError::new(format!("复制校验失败：{error}")))?;
    }
    let data = tokio::fs::read(source)
        .await
        .map_err(|error| MigrationError::new(format!("读取文件失败：{error}")))?;
    let mut file = tokio::fs::File::create(destination)
        .await
        .map_err(|error| MigrationError::new(format!("写入文件失败：{error}")))?;
    file.write_all(&data)
        .await
        .map_err(|error| MigrationError::new(format!("写入文件失败：{error}")))?;
    file.sync_all()
        .await
        .map_err(|error| MigrationError::new(format!("写入文件失败：{error}")))?;
    drop(file);
    let copied = tokio::fs::read(destination)
        .await
        .map_err(|error| MigrationError::new(format!("复制校验失败：{error}")))?;
    if Sha1::digest(&copied) != Sha1::digest(&data) {
        return Err(MigrationError::new(format!(
            "复制校验失败：{}",
            destination
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        )));
    }
    Ok(data.len() as u64)
}

async fn copy_directory_verified(source: &Path, target: &Path) -> Result<u64, MigrationError> {
    let metadata = tokio::fs::symlink_metadata(source)
        .await
        .map_err(|error| MigrationError::new(format!("无法读取 Agent 数据目录：{error}")))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(MigrationError::new("Agent 数据路径不是有效目录"));
    }
    let mut pending = vec![(source.to_path_buf(), target.to_path_buf())];
    let mut files = 0u64;
    while let Some((source_dir, target_dir)) = pending.pop() {
        tokio::fs::create_dir_all(&target_dir)
            .await
            .map_err(|error| MigrationError::new(format!("无法创建 Agent 目录：{error}")))?;
        let mut entries = tokio::fs::read_dir(&source_dir)
            .await
            .map_err(|error| MigrationError::new(format!("无法读取 Agent 数据目录：{error}")))?;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| MigrationError::new(format!("无法读取 Agent 数据目录：{error}")))?
        {
            let file_type = entry.file_type().await.map_err(|error| {
                MigrationError::new(format!("无法读取 Agent 数据目录：{error}"))
            })?;
            let from = entry.path();
            let to = target_dir.join(entry.file_name());
            if file_type.is_symlink() {
                return Err(MigrationError::new("Agent 数据目录中不支持符号链接"));
            }
            if file_type.is_dir() {
                pending.push((from, to));
            } else if file_type.is_file() {
                copy_file_verified(&from, &to).await?;
                files += 1;
            }
        }
    }
    Ok(files)
}

async fn migrate_database(
    source: &Path,
    target: &Path,
) -> Result<MigrationDatabaseReport, MigrationError> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| MigrationError::new(format!("无法创建目标目录：{error}")))?;
    }
    let before = table_counts(source).await?;
    snapshot_database(source, target).await?;
    let after = table_counts(target).await?;
    if before != after {
        let _ = tokio::fs::remove_file(target).await;
        return Err(MigrationError::new("目标数据库校验不通过，原数据未改动"));
    }
    Ok(MigrationDatabaseReport {
        from: source.to_string_lossy().into_owned(),
        to: target.to_string_lossy().into_owned(),
        tables: before.len(),
        counts: before,
        verified: true,
        backup_kept: true,
    })
}

async fn migrate_pdfs(
    source: &Path,
    staging_root: &Path,
    target: &Path,
    progress: &mut impl FnMut(&str, u8, &str),
) -> Result<MigrationPdfReport, MigrationError> {
    let staging_pdfs = staging_root.join(PDF_DIRECTORY);
    tokio::fs::create_dir_all(&staging_pdfs)
        .await
        .map_err(|error| MigrationError::new(format!("无法创建目标目录：{error}")))?;
    let mut files = Vec::new();
    if source.is_dir() {
        let mut pending = vec![source.to_path_buf()];
        while let Some(directory) = pending.pop() {
            let mut entries = tokio::fs::read_dir(&directory)
                .await
                .map_err(|error| MigrationError::new(format!("无法读取 PDF 目录：{error}")))?;
            while let Some(entry) = entries
                .next_entry()
                .await
                .map_err(|error| MigrationError::new(format!("无法读取 PDF 目录：{error}")))?
            {
                let file_type = entry
                    .file_type()
                    .await
                    .map_err(|error| MigrationError::new(format!("无法读取 PDF 目录：{error}")))?;
                if file_type.is_symlink() {
                    continue;
                }
                if file_type.is_file() {
                    files.push(entry.path());
                } else if file_type.is_dir() {
                    pending.push(entry.path());
                }
            }
        }
    }
    files.sort_by(|left, right| {
        left.strip_prefix(source)
            .unwrap_or(left.as_path())
            .cmp(right.strip_prefix(source).unwrap_or(right.as_path()))
    });
    let total = files.len();
    let mut total_bytes = 0u64;
    for (index, file) in files.iter().enumerate() {
        let relative = file.strip_prefix(source).unwrap_or(file.as_path());
        let name = relative.to_string_lossy().into_owned();
        let data = tokio::fs::read(file)
            .await
            .map_err(|error| MigrationError::new(format!("读取 PDF 失败：{error}")))?;
        if !data.starts_with(b"%PDF-") {
            return Err(MigrationError::new(format!(
                "源目录中存在非 PDF 文件：{name}"
            )));
        }
        let destination = staging_pdfs.join(relative);
        if let Some(parent) = destination.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| MigrationError::new(format!("无法创建 PDF 子目录：{error}")))?;
        }
        let mut output = tokio::fs::File::create(&destination)
            .await
            .map_err(|error| MigrationError::new(format!("写入 PDF 失败：{error}")))?;
        output
            .write_all(&data)
            .await
            .map_err(|error| MigrationError::new(format!("写入 PDF 失败：{error}")))?;
        output
            .sync_all()
            .await
            .map_err(|error| MigrationError::new(format!("写入 PDF 失败：{error}")))?;
        drop(output);
        let copied = tokio::fs::read(&destination)
            .await
            .map_err(|_| MigrationError::new(format!("复制校验失败：{name}")))?;
        if Sha1::digest(&copied) != Sha1::digest(&data) {
            return Err(MigrationError::new(format!("复制校验失败：{name}")));
        }
        total_bytes += data.len() as u64;
        let done = index + 1;
        let percent = 45 + (35 * done / total.max(1)) as u8;
        progress("pdfs", percent, &format!("正在复制 PDF {done}/{total}…"));
    }
    if total == 0 {
        progress("pdfs", 80, "没有需要复制的 PDF");
    } else {
        progress("pdfs", 80, "PDF 校验完成");
    }
    Ok(MigrationPdfReport {
        from: source.to_string_lossy().into_owned(),
        to: target.to_string_lossy().into_owned(),
        files: total as i64,
        bytes: total_bytes,
        verified: true,
        backup_kept: true,
    })
}

fn remove_path(path: &Path) {
    let _ = match std_fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            std_fs::remove_dir_all(path)
        }
        Ok(_) => std_fs::remove_file(path),
        Err(_) => Ok(()),
    };
}

pub async fn migrate_data_dir_with_progress(
    source_db: &Path,
    source_pdf_dir: &Path,
    source_data_dir: &Path,
    data_to: &str,
    default_collector_config: &str,
    active_config_path: &Path,
    progress: &mut impl FnMut(&str, u8, &str),
) -> Result<DataMigrationReport, MigrationError> {
    progress("prepare", 5, "正在校验目标目录…");
    let target = validate_data_dir_migration(source_db, source_pdf_dir, source_data_dir, data_to)?;
    let staging = sibling_with_suffix(&target, ".migrating")?;
    if staging.exists() {
        return Err(MigrationError::new(format!(
            "存在上次中断的迁移暂存目录，请先清理：{}",
            staging.display()
        )));
    }
    let source_db_path = resolve_path(source_db)?;
    let source_pdf_path = resolve_path(source_pdf_dir)?;
    let source_dir = resolve_path(source_data_dir)?;
    let target_existed = target.exists();
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| MigrationError::new(format!("无法访问目标路径：{error}")))?;
    }
    let mut created_staging = false;
    let mut installed = false;
    let result = async {
        progress("prepare", 8, "正在准备迁移暂存目录…");
        tokio::fs::create_dir(&staging)
            .await
            .map_err(|error| MigrationError::new(format!("无法访问目标路径：{error}")))?;
        created_staging = true;

        progress("database", 12, "正在复制并校验数据库…");
        let db_report = migrate_database(&source_db_path, &staging.join(DATABASE_FILE)).await?;
        progress("database", 42, "数据库校验完成");

        progress("pdfs", 45, "正在检查 PDF 文件…");
        let pdf_report = migrate_pdfs(
            &source_pdf_path,
            &staging,
            &target.join(PDF_DIRECTORY),
            progress,
        )
        .await?;

        progress("config", 84, "正在复制本地配置…");
        let mut copied = vec![COLLECTOR_CONFIG_FILE.to_owned()];
        let source_collector_config = source_dir.join(COLLECTOR_CONFIG_FILE);
        let staged_collector_config = staging.join(COLLECTOR_CONFIG_FILE);
        if let Some(parent) = staged_collector_config.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| MigrationError::new(format!("无法复制本地配置：{error}")))?;
        }
        if source_collector_config.is_file() {
            copy_file_verified(&source_collector_config, &staged_collector_config).await?;
        } else {
            tokio::fs::write(&staged_collector_config, default_collector_config)
                .await
                .map_err(|error| MigrationError::new(format!("无法复制本地配置：{error}")))?;
        }
        for name in OPTIONAL_CONFIG_FILES {
            let source_file = source_dir.join(name);
            if source_file.is_file() {
                copy_file_verified(&source_file, &staging.join(name)).await?;
                copied.push(name.to_owned());
            }
        }
        let source_app_config = source_dir.join(APP_CONFIG_FILE);
        if source_app_config.is_file() {
            copy_file_verified(&source_app_config, &staging.join(APP_CONFIG_FILE)).await?;
            copied.push(APP_CONFIG_FILE.to_owned());
        }
        let source_agent_dir = source_dir.join(AGENT_DIRECTORY);
        if source_agent_dir.is_dir() {
            copy_directory_verified(&source_agent_dir, &staging.join(AGENT_DIRECTORY)).await?;
            copied.push(AGENT_DIRECTORY.to_owned());
        }
        let staged_paths = staging.join(PATHS_CONFIG_FILE);
        let target_config = PathConfig::for_paths(
            &target,
            &target.join(DATABASE_FILE),
            &target.join(PDF_DIRECTORY),
        );
        write_path_config(&staged_paths, &target_config)
            .map_err(|error| MigrationError::new(format!("无法写入路径配置：{error}")))?;
        progress("config", 90, "本地配置复制完成");

        progress("switch", 93, "正在切换数据目录…");
        if target.exists() {
            tokio::fs::remove_dir(&target)
                .await
                .map_err(|error| MigrationError::new(format!("无法切换数据目录：{error}")))?;
        }
        tokio::fs::rename(&staging, &target)
            .await
            .map_err(|error| MigrationError::new(format!("无法切换数据目录：{error}")))?;
        created_staging = false;
        installed = true;

        progress("finalize", 96, "正在更新路径配置…");
        write_path_config(active_config_path, &target_config)
            .map_err(|error| MigrationError::new(format!("无法更新路径配置：{error}")))?;
        progress("finalize", 99, "正在切换运行路径…");

        let target_db = target.join(DATABASE_FILE);
        let target_pdfs = target.join(PDF_DIRECTORY);
        let mut db_report = db_report;
        db_report.to = target_db.to_string_lossy().into_owned();
        let mut pdf_report = pdf_report;
        pdf_report.to = target_pdfs.to_string_lossy().into_owned();
        Ok(DataMigrationReport {
            ok: true,
            changed: true,
            from_data_dir: source_dir.to_string_lossy().into_owned(),
            data_dir: target.to_string_lossy().into_owned(),
            db_path: target_db.to_string_lossy().into_owned(),
            pdf_dir: target_pdfs.to_string_lossy().into_owned(),
            config_path: active_config_path.to_string_lossy().into_owned(),
            db: db_report,
            pdfs: pdf_report,
            copied,
            verified: true,
            rollback: format!(
                "旧目录仍保留在 {}；如需回滚，将 {} 中的路径改回旧值并重启应用。",
                source_dir.display(),
                active_config_path.display()
            ),
        })
    }
    .await;
    if result.is_err() {
        if created_staging {
            remove_path(&staging);
        }
        if installed {
            remove_path(&target);
            if target_existed {
                let _ = std_fs::create_dir_all(&target);
            }
        }
    }
    result
}

pub async fn migrate_data_dir(
    source_db: &Path,
    source_pdf_dir: &Path,
    source_data_dir: &Path,
    data_to: &str,
    default_collector_config: &str,
    active_config_path: &Path,
) -> Result<DataMigrationReport, MigrationError> {
    let mut ignore = |_: &str, _: u8, _: &str| {};
    migrate_data_dir_with_progress(
        source_db,
        source_pdf_dir,
        source_data_dir,
        data_to,
        default_collector_config,
        active_config_path,
        &mut ignore,
    )
    .await
}
