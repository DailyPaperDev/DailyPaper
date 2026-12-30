//! Schedule calculations and the background collector manager.
//!
//! Collection is network-bound and runs in a spawned async task. A single
//! in-process flag guarantees only one collection (manual or scheduled) runs at
//! a time. Pure schedule helpers take an explicit Unix timestamp so they can
//! be tested deterministically without touching the wall clock.

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, Ordering},
};

use dailypaper_storage::{Storage, StorageError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    arxiv_selection::{
        ArxivCategorySelectionError, CollectorArxivCategories, get_arxiv_categories,
        save_arxiv_categories as save_arxiv_category_selection,
    },
    biorxiv_selection::{
        BiorxivCategorySelectionError, CollectorBiorxivCategories, get_biorxiv_categories,
        save_biorxiv_categories as save_biorxiv_category_selection,
    },
    browser::BrowserPageFetcher,
    config::{CollectorConfig, ConfigError, SourceConfig},
    config_store,
    journal_selection::{CollectorJournals, JournalSelectionError, get_journals, save_journals},
    progress::{CollectionProgress, ProgressListener, ProgressSnapshot},
    service::{
        CollectOptions, CollectRange, ResolvedCollectRange, collect_with_progress_and_browser,
    },
    state, time,
};

const POLL_INTERVAL_SECONDS: u64 = 30;
const SHANGHAI_OFFSET_SECONDS: i64 = 8 * 3_600;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorScheduleStatus {
    pub enabled: bool,
    pub times: Vec<String>,
    pub scheduled_hour: u32,
    pub next_run_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorScheduleResponse {
    pub ok: bool,
    #[serde(flatten)]
    pub schedule: CollectorScheduleStatus,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorStatus {
    pub ok: bool,
    pub enabled: bool,
    pub running: bool,
    pub has_papers: bool,
    pub paper_count: i64,
    pub scheduled_hour: u32,
    pub schedule: CollectorScheduleStatus,
    pub last_run_at: Option<String>,
    pub next_run_at: String,
    pub last_report: Option<Value>,
    pub last_error: Option<String>,
    pub progress: Option<ProgressSnapshot>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TriggerResult {
    pub ok: bool,
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SchedulerError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

fn schedule_minutes(times: &[String]) -> Vec<u32> {
    times
        .iter()
        .filter_map(|value| time::parse_schedule_minutes(value.trim()))
        .collect()
}

pub fn latest_due_slot(times: &[String], now_seconds: i64) -> Option<u32> {
    let current = time::shanghai_minute_of_day(now_seconds);
    schedule_minutes(times)
        .into_iter()
        .filter(|slot| *slot <= current)
        .max()
}

pub fn next_run_at(times: &[String], now_seconds: i64) -> String {
    let local_seconds = now_seconds + SHANGHAI_OFFSET_SECONDS;
    let local_day = local_seconds.div_euclid(86_400);
    let next = schedule_minutes(times)
        .into_iter()
        .map(|slot| {
            let mut candidate = local_day * 86_400 + i64::from(slot) * 60 - SHANGHAI_OFFSET_SECONDS;
            if candidate <= now_seconds {
                candidate += 86_400;
            }
            candidate
        })
        .min();
    next.map(time::shanghai_iso).unwrap_or_default()
}

pub fn is_due(
    times: &[String],
    enabled: bool,
    last_run_at: Option<&str>,
    last_scheduled_slot: Option<(&str, u32)>,
    now_seconds: i64,
) -> bool {
    if !enabled {
        return false;
    }
    let Some(latest_slot) = latest_due_slot(times, now_seconds) else {
        return false;
    };
    let today = time::shanghai_date(now_seconds);
    if let Some((slot_date, slot)) = last_scheduled_slot
        && slot_date == today
        && slot >= latest_slot
    {
        return false;
    }
    if let Some(last_run_at) = last_run_at
        && let Some(last_seconds) = time::parse_timestamp_seconds(last_run_at)
        && time::shanghai_date(last_seconds) == today
        && time::shanghai_minute_of_day(last_seconds) >= latest_slot
    {
        return false;
    }
    true
}

pub fn schedule_state(config: &CollectorConfig, now_seconds: i64) -> CollectorScheduleStatus {
    let times = config.schedule_times();
    CollectorScheduleStatus {
        enabled: config.schedule_enabled(),
        scheduled_hour: config.scheduled_hour(),
        next_run_at: next_run_at(&times, now_seconds),
        times,
    }
}

pub struct CollectorManager {
    storage: Arc<Storage>,
    config: RwLock<CollectorConfig>,
    running: AtomicBool,
    last_report: RwLock<Option<Value>>,
    last_error: RwLock<Option<String>>,
    progress: RwLock<Option<Arc<CollectionProgress>>>,
    progress_listener: RwLock<Option<ProgressListener>>,
    browser_fetcher: RwLock<Option<Arc<dyn BrowserPageFetcher>>>,
    last_scheduled_slot: Mutex<Option<(String, u32)>>,
}

impl CollectorManager {
    pub fn new(storage: Arc<Storage>, config: CollectorConfig) -> Self {
        Self {
            storage,
            config: RwLock::new(config),
            running: AtomicBool::new(false),
            last_report: RwLock::new(None),
            last_error: RwLock::new(None),
            progress: RwLock::new(None),
            progress_listener: RwLock::new(None),
            browser_fetcher: RwLock::new(None),
            last_scheduled_slot: Mutex::new(None),
        }
    }

    pub fn config(&self) -> CollectorConfig {
        self.config
            .read()
            .expect("collector config lock should not be poisoned")
            .clone()
    }

    pub fn replace_config(&self, config: CollectorConfig) {
        *self
            .config
            .write()
            .expect("collector config lock should not be poisoned") = config;
    }

    /// Register the callback that receives real-time progress snapshots for
    /// every collection run (manual or scheduled).
    pub fn set_progress_listener(&self, listener: ProgressListener) {
        *self
            .progress_listener
            .write()
            .expect("progress listener lock should not be poisoned") = Some(listener.clone());
        let active_progress = self
            .progress
            .read()
            .expect("progress lock should not be poisoned")
            .clone();
        if let Some(progress) = active_progress.filter(|progress| progress.is_active()) {
            progress.set_listener(listener);
        }
    }

    /// Register the browser-backed page fetcher used by publisher providers.
    pub fn set_browser_fetcher(&self, fetcher: Arc<dyn BrowserPageFetcher>) {
        *self
            .browser_fetcher
            .write()
            .expect("browser fetcher lock should not be poisoned") = Some(fetcher);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn schedule_status(&self) -> CollectorScheduleStatus {
        schedule_state(&self.config(), time::now_seconds())
    }

    pub async fn journals(&self) -> CollectorJournals {
        get_journals(&self.storage, &self.config()).await
    }

    pub async fn save_journals(
        &self,
        journals: &[String],
    ) -> Result<CollectorJournals, JournalSelectionError> {
        save_journals(&self.storage, &self.config(), journals).await
    }

    pub async fn arxiv_categories(&self) -> CollectorArxivCategories {
        get_arxiv_categories(&self.storage, &self.config()).await
    }

    pub async fn save_arxiv_categories(
        &self,
        categories: &[String],
    ) -> Result<CollectorArxivCategories, ArxivCategorySelectionError> {
        save_arxiv_category_selection(&self.storage, categories).await
    }

    pub async fn biorxiv_categories(&self) -> CollectorBiorxivCategories {
        get_biorxiv_categories(&self.storage, &self.config()).await
    }

    pub async fn save_biorxiv_categories(
        &self,
        categories: &[String],
    ) -> Result<CollectorBiorxivCategories, BiorxivCategorySelectionError> {
        save_biorxiv_category_selection(&self.storage, categories).await
    }

    pub async fn status(&self) -> Result<CollectorStatus, StorageError> {
        // Read the completion flag first: the worker stores `running = false`
        // only after persisting the latest state, so a false snapshot followed
        // by loading state cannot observe stale run metadata.
        let running = self.running.load(Ordering::SeqCst);
        let saved = state::load_state(&self.storage).await;
        let health = self.storage.health().await?;
        let config = self.config();
        let schedule = schedule_state(&config, time::now_seconds());
        let history = saved.runs.first().cloned();
        let last_report = self
            .last_report
            .read()
            .expect("last report lock should not be poisoned")
            .clone()
            .or(history);
        let last_error = self
            .last_error
            .read()
            .expect("last error lock should not be poisoned")
            .clone()
            .or(saved.last_error);
        let progress = self
            .progress
            .read()
            .expect("progress lock should not be poisoned")
            .as_ref()
            .map(|progress| progress.snapshot());
        Ok(CollectorStatus {
            ok: true,
            enabled: schedule.enabled,
            running,
            has_papers: health.paper_count > 0,
            paper_count: health.paper_count,
            scheduled_hour: schedule.scheduled_hour,
            next_run_at: schedule.next_run_at.clone(),
            schedule,
            last_run_at: saved.last_run_at,
            last_report,
            last_error,
            progress,
        })
    }

    pub async fn update_schedule(
        &self,
        times: &[String],
        enabled: Option<bool>,
    ) -> Result<CollectorScheduleStatus, SchedulerError> {
        let saved = config_store::save_schedule_config(&self.storage, times, enabled).await?;
        let mut config = self.config();
        config.schedule = saved;
        *self
            .config
            .write()
            .expect("collector config lock should not be poisoned") = config;
        Ok(self.schedule_status())
    }

    /// Apply configuration-center collector preferences to both the live
    /// manager config and the persisted collector config file.
    pub async fn apply_preferences(
        &self,
        concurrency: usize,
        max_per_source: usize,
        enabled_sources: &BTreeMap<String, bool>,
    ) -> Result<(), SchedulerError> {
        let mut config = self.config();
        for source in config.sources.values_mut() {
            source.enabled = false;
        }
        for (name, enabled) in enabled_sources {
            config
                .sources
                .entry(name.clone())
                .and_modify(|source: &mut SourceConfig| source.enabled = *enabled)
                .or_insert_with(|| {
                    let mut source = config_store::default_source_config(name).unwrap_or_default();
                    source.enabled = *enabled;
                    source
                });
        }
        config.concurrency = concurrency;
        config.max_per_source = max_per_source;
        config_store::save_collector_preferences_config(
            &self.storage,
            concurrency,
            max_per_source,
            enabled_sources,
        )
        .await?;
        *self
            .config
            .write()
            .expect("collector config lock should not be poisoned") = config;
        Ok(())
    }

    pub async fn trigger(
        self: &Arc<Self>,
        apply: bool,
        source: Option<String>,
        journals: Option<Vec<String>>,
    ) -> TriggerResult {
        self.trigger_with_range(apply, source, journals, None).await
    }

    pub async fn trigger_with_range(
        self: &Arc<Self>,
        apply: bool,
        source: Option<String>,
        journals: Option<Vec<String>>,
        range: Option<CollectRange>,
    ) -> TriggerResult {
        let resolved = match range
            .as_ref()
            .map(|range| range.resolve(&time::shanghai_today()))
            .transpose()
        {
            Ok(resolved) => resolved.flatten(),
            Err(error) => {
                return TriggerResult {
                    ok: false,
                    running: self.running.load(Ordering::SeqCst),
                    error: Some(error.to_string()),
                    message: None,
                };
            }
        };
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return TriggerResult {
                ok: false,
                running: true,
                error: Some("已有采集任务正在运行".to_owned()),
                message: None,
            };
        }
        *self
            .last_error
            .write()
            .expect("last error lock should not be poisoned") = None;
        let progress = Arc::new(CollectionProgress::new());
        let listener = self
            .progress_listener
            .read()
            .expect("progress listener lock should not be poisoned")
            .clone();
        *self
            .progress
            .write()
            .expect("progress lock should not be poisoned") = Some(progress.clone());
        if let Some(listener) = listener {
            progress.set_listener(listener);
        }
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            let result = run_trigger(
                &manager,
                apply,
                source,
                journals,
                resolved,
                progress.clone(),
            )
            .await;
            if let Err(message) = result {
                *manager
                    .last_error
                    .write()
                    .expect("last error lock should not be poisoned") = Some(message.clone());
                progress.fail(&message);
                let mut saved = state::load_state(&manager.storage).await;
                saved.last_error = Some(message);
                let _ = state::save_state(&manager.storage, &saved).await;
            }
            manager.running.store(false, Ordering::SeqCst);
            // Emit one final snapshot after the running flag and persisted
            // report/state are consistent so listeners can refresh immediately.
            progress.notify();
        });
        TriggerResult {
            ok: true,
            running: true,
            error: None,
            message: Some("采集任务已启动".to_owned()),
        }
    }

    pub async fn tick(self: &Arc<Self>, now_seconds: i64) -> Option<TriggerResult> {
        let config = self.config();
        let times = config.schedule_times();
        let enabled = config.schedule_enabled();
        if !enabled {
            return None;
        }
        let marker = self
            .last_scheduled_slot
            .lock()
            .expect("schedule marker lock should not be poisoned")
            .clone();
        let marker_ref = marker.as_ref().map(|(date, slot)| (date.as_str(), *slot));
        let saved = state::load_state(&self.storage).await;
        if !is_due(
            &times,
            enabled,
            saved.last_run_at.as_deref(),
            marker_ref,
            now_seconds,
        ) {
            return None;
        }
        let slot = latest_due_slot(&times, now_seconds)?;
        let result = self.trigger(true, None, None).await;
        if !result.ok {
            return None;
        }
        *self
            .last_scheduled_slot
            .lock()
            .expect("schedule marker lock should not be poisoned") =
            Some((time::shanghai_date(now_seconds), slot));
        Some(result)
    }

    pub fn spawn_scheduler(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(std::time::Duration::from_secs(POLL_INTERVAL_SECONDS));
            interval.tick().await;
            loop {
                interval.tick().await;
                let _ = manager.tick(time::now_seconds()).await;
            }
        })
    }
}

async fn run_trigger(
    manager: &Arc<CollectorManager>,
    apply: bool,
    source: Option<String>,
    journals: Option<Vec<String>>,
    range: Option<ResolvedCollectRange>,
    progress: Arc<CollectionProgress>,
) -> Result<(), String> {
    let config = manager.config();
    let selected_journals = match journals {
        Some(journals) => Some(journals),
        None => state::load_journal_selection(&manager.storage).await,
    };
    let selected_arxiv_categories = get_arxiv_categories(&manager.storage, &config)
        .await
        .selected;
    let selected_biorxiv_categories = get_biorxiv_categories(&manager.storage, &config)
        .await
        .selected;
    let options = CollectOptions {
        since: range.as_ref().map(|range| range.since.clone()),
        until: range.as_ref().map(|range| range.until.clone()),
        source,
        journals: selected_journals,
        arxiv_categories: Some(selected_arxiv_categories),
        biorxiv_categories: Some(selected_biorxiv_categories),
        apply,
        ..Default::default()
    };
    let browser_fetcher = manager
        .browser_fetcher
        .read()
        .expect("browser fetcher lock should not be poisoned")
        .as_ref()
        .cloned();
    let report = collect_with_progress_and_browser(
        &config,
        &manager.storage,
        &options,
        Some(progress),
        browser_fetcher,
    )
    .await
    .map_err(|error| error.to_string())?;
    *manager
        .last_report
        .write()
        .expect("last report lock should not be poisoned") = Some(report.as_dict());
    Ok(())
}
