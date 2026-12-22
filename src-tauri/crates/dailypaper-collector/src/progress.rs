//! Thread-safe collection progress snapshots exposed by the collector API.

use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};

use crate::{models::ProviderReport, time::utc_now};

/// Tauri event emitted whenever collection progress changes.
pub const COLLECTOR_PROGRESS_EVENT: &str = "collector-progress";

pub type ProgressListener = Arc<dyn Fn(ProgressSnapshot) + Send + Sync>;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceProgress {
    pub source: String,
    pub status: String,
    pub percent: i32,
    pub message: String,
    pub raw_hits: u32,
    pub candidates: u32,
    pub error: Option<String>,
}

impl SourceProgress {
    fn new(source: String) -> Self {
        Self {
            source,
            status: "pending".to_owned(),
            percent: 0,
            message: "等待检索".to_owned(),
            raw_hits: 0,
            candidates: 0,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProgressSnapshot {
    pub active: bool,
    pub stage: String,
    pub message: String,
    pub percent: i32,
    pub started_at: String,
    pub sources: Vec<SourceProgress>,
}

struct ProgressInner {
    active: bool,
    stage: String,
    message: String,
    percent: i32,
    started_at: String,
    order: Vec<String>,
    sources: Vec<SourceProgress>,
}

impl ProgressInner {
    fn entry_mut(&mut self, source: &str) -> &mut SourceProgress {
        if let Some(index) = self.order.iter().position(|name| name == source) {
            return &mut self.sources[index];
        }
        self.order.push(source.to_owned());
        self.sources.push(SourceProgress::new(source.to_owned()));
        self.sources.last_mut().expect("source was just inserted")
    }

    fn recompute(&mut self) {
        if matches!(
            self.stage.as_str(),
            "deduplicating" | "saving" | "done" | "failed"
        ) {
            return;
        }
        if self.order.is_empty() {
            self.percent = self.percent.max(2);
            return;
        }
        let mut total = 0.0;
        for entry in &self.sources {
            if matches!(entry.status.as_str(), "done" | "failed") {
                total += 1.0;
            } else {
                total += f64::from(entry.percent.clamp(0, 100)) / 100.0;
            }
        }
        let average = total / self.sources.len() as f64;
        self.stage = "collecting".to_owned();
        self.percent = (5.0 + 80.0 * average) as i32;
    }
}

/// Optional per-source progress reporter shared by collector providers.
#[derive(Clone, Default)]
pub(crate) struct SourceProgressReporter {
    source: &'static str,
    progress: Option<Arc<CollectionProgress>>,
}

impl SourceProgressReporter {
    pub(crate) fn new(source: &'static str) -> Self {
        Self {
            source,
            progress: None,
        }
    }

    pub(crate) fn with_progress(mut self, progress: Arc<CollectionProgress>) -> Self {
        self.progress = Some(progress);
        self
    }

    pub(crate) fn report(&self, percent: i32, message: String, raw_hits: u32, candidates: u32) {
        if let Some(progress) = &self.progress {
            progress.update_source(
                self.source,
                Some(percent),
                Some(&message),
                Some(raw_hits),
                Some(candidates),
            );
        }
    }
}

pub struct CollectionProgress {
    inner: Mutex<ProgressInner>,
    listener: RwLock<Option<ProgressListener>>,
}

impl Default for CollectionProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl CollectionProgress {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(ProgressInner {
                active: true,
                stage: "starting".to_owned(),
                message: "准备采集公开来源…".to_owned(),
                percent: 2,
                started_at: utc_now(),
                order: Vec::new(),
                sources: Vec::new(),
            }),
            listener: RwLock::new(None),
        }
    }

    pub fn set_listener(&self, listener: ProgressListener) {
        *self
            .listener
            .write()
            .expect("progress listener lock should not be poisoned") = Some(listener);
        self.notify();
    }

    fn snapshot_inner(inner: &ProgressInner) -> ProgressSnapshot {
        ProgressSnapshot {
            active: inner.active,
            stage: inner.stage.clone(),
            message: inner.message.clone(),
            percent: inner.percent,
            started_at: inner.started_at.clone(),
            sources: inner.sources.clone(),
        }
    }

    /// Notify the listener (if any) with a fresh snapshot after releasing locks.
    pub fn notify(&self) {
        let listener = self
            .listener
            .read()
            .expect("progress listener lock should not be poisoned")
            .clone();
        let Some(listener) = listener else {
            return;
        };
        let snapshot = {
            let inner = self
                .inner
                .lock()
                .expect("progress lock should not be poisoned");
            Self::snapshot_inner(&inner)
        };
        listener(snapshot);
    }

    pub fn with_sources(sources: impl IntoIterator<Item = String>) -> Self {
        let progress = Self::new();
        progress.set_sources(sources);
        progress
    }

    pub fn set_sources(&self, sources: impl IntoIterator<Item = String>) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        for source in sources {
            inner.entry_mut(&source);
        }
        inner.recompute();
        drop(inner);
        self.notify();
    }

    pub fn begin_source(&self, source: &str) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        let entry = inner.entry_mut(source);
        entry.status = "running".to_owned();
        entry.percent = entry.percent.max(5);
        entry.message = "开始检索…".to_owned();
        inner.recompute();
        drop(inner);
        self.notify();
    }

    pub fn update_source(
        &self,
        source: &str,
        percent: Option<i32>,
        message: Option<&str>,
        raw_hits: Option<u32>,
        candidates: Option<u32>,
    ) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        let entry = inner.entry_mut(source);
        if entry.status == "pending" {
            entry.status = "running".to_owned();
        }
        if let Some(percent) = percent {
            entry.percent = entry.percent.max(percent.clamp(0, 99));
        }
        if let Some(message) = message {
            entry.message = message.to_owned();
        }
        if let Some(raw_hits) = raw_hits {
            entry.raw_hits = entry.raw_hits.max(raw_hits);
        }
        if let Some(candidates) = candidates {
            entry.candidates = entry.candidates.max(candidates);
        }
        inner.recompute();
        drop(inner);
        self.notify();
    }

    pub fn finish_source(&self, report: &ProviderReport) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        let entry = inner.entry_mut(&report.source);
        entry.status = if report.error.is_none() {
            "done".to_owned()
        } else {
            "failed".to_owned()
        };
        entry.percent = 100;
        entry.raw_hits = report.raw_hits;
        entry.candidates = report.candidates.len() as u32;
        entry.error = report.error.clone();
        entry.message = match &entry.error {
            Some(error) => format!("失败：{error}"),
            None => format!(
                "完成：命中 {} 条，候选 {} 篇",
                entry.raw_hits, entry.candidates
            ),
        };
        inner.recompute();
        drop(inner);
        self.notify();
    }

    pub fn set_stage(&self, stage: &str, message: &str, percent: Option<i32>) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        inner.stage = stage.to_owned();
        inner.message = message.to_owned();
        if let Some(percent) = percent {
            inner.percent = percent.clamp(0, 100);
        }
        drop(inner);
        self.notify();
    }

    pub fn complete(&self, message: &str) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        inner.active = false;
        inner.stage = "done".to_owned();
        inner.message = message.to_owned();
        inner.percent = 100;
        drop(inner);
        self.notify();
    }

    pub fn fail(&self, message: &str) {
        let mut inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        inner.active = false;
        inner.stage = "failed".to_owned();
        inner.message = message.to_owned();
        for entry in &mut inner.sources {
            if matches!(entry.status.as_str(), "pending" | "running") {
                entry.status = "failed".to_owned();
                entry.error = Some(message.to_owned());
                entry.message = format!("失败：{message}");
            }
        }
        drop(inner);
        self.notify();
    }

    pub fn is_active(&self) -> bool {
        self.inner
            .lock()
            .expect("progress lock should not be poisoned")
            .active
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        let inner = self
            .inner
            .lock()
            .expect("progress lock should not be poisoned");
        Self::snapshot_inner(&inner)
    }
}
