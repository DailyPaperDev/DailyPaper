use std::{fs, path::Path};

use dailypaper_collector::{
    BUNDLED_COLLECTOR_CONFIG, CollectorConfig, CollectorJournalGroups, load_config,
    load_journal_selection,
};
use dailypaper_paths::PathConfig;
use dailypaper_storage::Storage;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::paths::{DesktopPathState, reload_collector_config, resolve_user_path, utc_now};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SetupJournals {
    pub available: Vec<String>,
    pub groups: CollectorJournalGroups,
    pub selected: Vec<String>,
    pub configured: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatusResponse {
    pub ok: bool,
    pub first_run: bool,
    pub onboarding_completed: bool,
    pub onboarding_skipped: bool,
    pub has_papers: bool,
    pub paper_count: i64,
    pub data_dir: String,
    pub default_data_dir: String,
    pub db_path: String,
    pub pdf_dir: String,
    pub journals: SetupJournals,
    pub ai_configured: bool,
    pub provider_count: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSetupDataDirResponse {
    #[serde(flatten)]
    pub status: SetupStatusResponse,
    pub changed: bool,
}

fn has_resource_env_override() -> bool {
    ["DAILYPAPER_DB_PATH", "DAILYPAPER_PDF_DIR"]
        .iter()
        .any(|name| {
            std::env::var(name)
                .ok()
                .is_some_and(|value| !value.trim().is_empty())
        })
}

async fn current_config(storage: &Storage) -> CollectorConfig {
    load_config(storage).await.unwrap_or_else(|_| {
        CollectorConfig::from_json_str(BUNDLED_COLLECTOR_CONFIG)
            .expect("bundled collector configuration should be valid")
    })
}

async fn setup_status(
    storage: &Storage,
    paths: &DesktopPathState,
) -> Result<SetupStatusResponse, String> {
    let description = paths
        .runtime_paths
        .describe()
        .map_err(|error| error.to_string())?;
    let meta = storage
        .onboarding_meta()
        .await
        .map_err(|error| error.to_string())?;
    let health = storage.health().await.map_err(|error| error.to_string())?;
    let providers = storage
        .list_ai_providers()
        .await
        .map_err(|error| error.to_string())?;
    let config = current_config(storage).await;
    let selected = load_journal_selection(storage).await;
    let available = config.all_journals();
    let selected_journals = selected.clone().unwrap_or_else(|| available.clone());
    let has_papers = health.paper_count > 0;
    Ok(SetupStatusResponse {
        ok: true,
        first_run: !meta.completed && !has_papers,
        onboarding_completed: meta.completed,
        onboarding_skipped: meta.skipped,
        has_papers,
        paper_count: health.paper_count,
        data_dir: description.data_dir,
        default_data_dir: paths
            .runtime_paths
            .default_data_dir()
            .to_string_lossy()
            .into_owned(),
        db_path: description.db_path,
        pdf_dir: description.pdf_dir,
        journals: SetupJournals {
            available,
            groups: CollectorJournalGroups {
                core: config.journals.core,
                extended: config.journals.extended,
            },
            selected: selected_journals,
            configured: selected.is_some(),
        },
        ai_configured: providers.configured,
        provider_count: providers.providers.len(),
    })
}

fn ensure_private_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| format!("无法使用该数据目录：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("无法使用该数据目录：{error}"))?;
    }
    Ok(())
}

fn write_private_file(path: &Path, contents: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_private_directory(parent)?;
    }
    fs::write(path, contents).map_err(|error| format!("无法使用该数据目录：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("无法使用该数据目录：{error}"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_setup_status(
    storage: State<'_, Storage>,
    paths: State<'_, DesktopPathState>,
) -> Result<SetupStatusResponse, String> {
    setup_status(&storage, &paths).await
}

#[tauri::command]
pub async fn change_setup_data_dir(
    storage: State<'_, Storage>,
    paths: State<'_, DesktopPathState>,
    data_dir: String,
) -> Result<ChangeSetupDataDirResponse, String> {
    let raw = data_dir.trim();
    if raw.is_empty() {
        return Err("请输入数据目录".to_owned());
    }
    if has_resource_env_override() || paths.runtime_paths.has_resource_env_overrides() {
        return Err(
            "检测到环境变量覆盖数据库/PDF 路径，请先移除 DAILYPAPER_DB_PATH / DAILYPAPER_PDF_DIR"
                .to_owned(),
        );
    }
    let target = resolve_user_path(raw)?;
    let current = paths.runtime_paths.current();
    let current_dir = std::fs::canonicalize(&current.data_dir).unwrap_or(current.data_dir);
    if target == current_dir {
        let status = setup_status(&storage, &paths).await?;
        return Ok(ChangeSetupDataDirResponse {
            status,
            changed: false,
        });
    }
    if storage
        .has_user_data()
        .await
        .map_err(|error| error.to_string())?
    {
        return Err(
            "当前数据库已有论文或个人配置，请使用 dailypaper migrate 显式迁移数据目录".to_owned(),
        );
    }
    if target.exists() && !target.is_dir() {
        return Err("目标路径不是文件夹".to_owned());
    }
    let target_db = target.join("radar.db");
    let target_pdfs = target.join("pdfs");
    if target_db.exists() {
        return Err("目标目录已存在数据库文件，请选择空目录".to_owned());
    }
    if target_pdfs.exists()
        && fs::read_dir(&target_pdfs)
            .map_err(|error| format!("无法使用该数据目录：{error}"))?
            .next()
            .is_some()
    {
        return Err("目标目录已存在 PDF 文件，请选择空目录".to_owned());
    }
    ensure_private_directory(&target)?;
    let probe = target.join(".write-test");
    fs::write(&probe, "ok").map_err(|error| format!("无法使用该数据目录：{error}"))?;
    fs::remove_file(&probe).map_err(|error| format!("无法使用该数据目录：{error}"))?;

    let created = Storage::open_with_data_dir(&target_db, &target)
        .await
        .map_err(|error| format!("无法使用该数据目录：{error}"))?;
    created.close().await;

    write_private_file(
        &target.join("config/collector.json"),
        BUNDLED_COLLECTOR_CONFIG.as_bytes(),
    )?;
    if let Some(selected) = load_journal_selection(&storage).await {
        let payload = serde_json::json!({
            "version": 1,
            "updatedAt": utc_now(),
            "journals": selected,
        });
        let mut serialized = serde_json::to_string_pretty(&payload)
            .map_err(|error| format!("无法使用该数据目录：{error}"))?;
        serialized.push('\n');
        write_private_file(
            &target.join("collector-journals.json"),
            serialized.as_bytes(),
        )?;
    }
    let target_config = PathConfig::for_paths(&target, &target_db, &target_pdfs);
    dailypaper_paths::write_path_config(&target.join("paths.json"), &target_config)
        .map_err(|error| format!("无法使用该数据目录：{error}"))?;
    dailypaper_paths::write_path_config(paths.runtime_paths.config_path(), &target_config)
        .map_err(|error| format!("无法使用该数据目录：{error}"))?;
    paths
        .location_store
        .save(&target)
        .map_err(|error| format!("无法保存数据目录位置：{error}"))?;
    storage
        .swap_to(&target_db, &target)
        .await
        .map_err(|error| format!("无法切换数据库：{error}"))?;
    paths.pdf_service.set_pdf_dir(target_pdfs.clone());
    paths
        .runtime_paths
        .update(target.clone(), target_db, target_pdfs);
    reload_collector_config(&storage, &paths).await;
    let status = setup_status(&storage, &paths).await?;
    Ok(ChangeSetupDataDirResponse {
        status,
        changed: true,
    })
}

#[tauri::command]
pub async fn complete_onboarding(
    storage: State<'_, Storage>,
    paths: State<'_, DesktopPathState>,
    skipped: Option<bool>,
) -> Result<SetupStatusResponse, String> {
    storage
        .complete_onboarding(skipped.unwrap_or(false))
        .await
        .map_err(|error| error.to_string())?;
    setup_status(&storage, &paths).await
}
