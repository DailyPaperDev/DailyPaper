use std::sync::Arc;

use dailypaper_collector::{
    CollectRange, CollectorArxivCategories, CollectorBiorxivCategories, CollectorJournals,
    CollectorManager, CollectorScheduleResponse, CollectorStatus, TriggerResult,
};
use tauri::State;

use crate::paths::DataMigrationState;

#[tauri::command]
pub async fn get_collector_status(
    manager: State<'_, Arc<CollectorManager>>,
) -> Result<CollectorStatus, String> {
    manager.status().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn update_collector_schedule(
    manager: State<'_, Arc<CollectorManager>>,
    times: Vec<String>,
    enabled: Option<bool>,
) -> Result<CollectorScheduleResponse, String> {
    let schedule = manager
        .update_schedule(&times, enabled)
        .await
        .map_err(|error| error.to_string())?;
    Ok(CollectorScheduleResponse { ok: true, schedule })
}

#[tauri::command]
pub async fn trigger_collect(
    manager: State<'_, Arc<CollectorManager>>,
    migration: State<'_, DataMigrationState>,
    apply: Option<bool>,
    source: Option<String>,
    range: Option<CollectRange>,
) -> Result<TriggerResult, String> {
    if migration.is_running() {
        return Err("数据目录迁移中，请稍后再采集".to_owned());
    }
    let source = source
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if let Some(source) = &source
        && !matches!(
            source.as_str(),
            "europepmc" | "pubmed" | "biorxiv" | "arxiv"
        )
    {
        return Err("source 只能是 europepmc、pubmed、biorxiv 或 arxiv".to_owned());
    }
    let result = manager
        .trigger_with_range(apply.unwrap_or(true), source, None, range)
        .await;
    if result.ok {
        Ok(result)
    } else {
        Err(result
            .error
            .unwrap_or_else(|| "已有采集任务正在运行".to_owned()))
    }
}

#[tauri::command]
pub async fn get_collector_journals(
    manager: State<'_, Arc<CollectorManager>>,
) -> Result<CollectorJournals, String> {
    Ok(manager.journals().await)
}

#[tauri::command]
pub async fn save_collector_journals(
    manager: State<'_, Arc<CollectorManager>>,
    journals: Vec<String>,
) -> Result<CollectorJournals, String> {
    manager
        .save_journals(&journals)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_collector_arxiv_categories(
    manager: State<'_, Arc<CollectorManager>>,
) -> Result<CollectorArxivCategories, String> {
    Ok(manager.arxiv_categories().await)
}

#[tauri::command]
pub async fn save_collector_arxiv_categories(
    manager: State<'_, Arc<CollectorManager>>,
    categories: Vec<String>,
) -> Result<CollectorArxivCategories, String> {
    manager
        .save_arxiv_categories(&categories)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_collector_biorxiv_categories(
    manager: State<'_, Arc<CollectorManager>>,
) -> Result<CollectorBiorxivCategories, String> {
    Ok(manager.biorxiv_categories().await)
}

#[tauri::command]
pub async fn save_collector_biorxiv_categories(
    manager: State<'_, Arc<CollectorManager>>,
    categories: Vec<String>,
) -> Result<CollectorBiorxivCategories, String> {
    manager
        .save_biorxiv_categories(&categories)
        .await
        .map_err(|error| error.to_string())
}
