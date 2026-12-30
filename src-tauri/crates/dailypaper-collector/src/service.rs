//! Collection orchestration: resolve the date window, run enabled providers
//! concurrently, de-duplicate against local data and optionally persist the
//! validated batch through `dailypaper-storage`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus, Storage,
    StorageError, is_preprint_identifier,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    browser::BrowserPageFetcher,
    config::CollectorConfig,
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    normalize::dedup_keys,
    progress::CollectionProgress,
    providers::{
        ArxivProvider, BioRxivProvider, BrowserProvider, CollectRequest, EuropePmcProvider,
        OpenAlexProvider, PubMedProvider,
    },
    state, time,
};

pub const KNOWN_SOURCE_IDS: [&str; 7] = [
    "europepmc",
    "pubmed",
    "biorxiv",
    "arxiv",
    "openalex",
    "frontiers",
    "mdpi",
];
pub const KNOWN_SOURCES: [&str; 7] = KNOWN_SOURCE_IDS;
pub const MAX_COLLECT_RANGE_DAYS: u32 = 3650;

pub fn is_known_source(source: &str) -> bool {
    KNOWN_SOURCE_IDS.contains(&source)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectOptions {
    pub since: Option<String>,
    pub until: Option<String>,
    pub collected_date: Option<String>,
    pub source: Option<String>,
    pub limit: Option<usize>,
    pub apply: bool,
    pub journals: Option<Vec<String>>,
    pub arxiv_categories: Option<Vec<String>>,
    pub biorxiv_categories: Option<Vec<String>>,
    /// Previously persisted seen dedup keys, merged with database keys.
    pub seen_keys: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectRange {
    pub since: Option<String>,
    pub until: Option<String>,
    pub days: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCollectRange {
    pub since: String,
    pub until: String,
}

impl CollectRange {
    /// Resolve an explicit manual collection range against Asia/Shanghai
    /// `today`. `days` means the inclusive recent-day window ending today.
    pub fn resolve(&self, today: &str) -> Result<Option<ResolvedCollectRange>, CollectError> {
        if !time::is_valid_date(today) {
            return Err(CollectError::InvalidRange("当前日期无效".to_owned()));
        }
        let since = self
            .since
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let until = self
            .until
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        match (self.days, since, until) {
            (Some(days), None, None) => {
                if days == 0 || days > MAX_COLLECT_RANGE_DAYS {
                    return Err(CollectError::InvalidRange(format!(
                        "采集天数需在 1–{MAX_COLLECT_RANGE_DAYS} 之间"
                    )));
                }
                let until = today.to_owned();
                let since = time::shift_date(today, -(i64::from(days) - 1))
                    .unwrap_or_else(|| today.to_owned());
                Ok(Some(ResolvedCollectRange { since, until }))
            }
            (None, Some(since), Some(until)) => {
                if !time::is_valid_date(since) || !time::is_valid_date(until) {
                    return Err(CollectError::InvalidRange(
                        "采集日期需为有效日期（YYYY-MM-DD）".to_owned(),
                    ));
                }
                if since > until {
                    return Err(CollectError::InvalidRange(
                        "采集开始日期不能晚于结束日期".to_owned(),
                    ));
                }
                let span = time::days_between(since, until).unwrap_or(0);
                if span < 0 || span + 1 > i64::from(MAX_COLLECT_RANGE_DAYS) {
                    return Err(CollectError::InvalidRange(format!(
                        "采集时间范围最多 {MAX_COLLECT_RANGE_DAYS} 天"
                    )));
                }
                Ok(Some(ResolvedCollectRange {
                    since: since.to_owned(),
                    until: until.to_owned(),
                }))
            }
            (None, None, None) => Ok(None),
            _ => Err(CollectError::InvalidRange(
                "请选择最近天数或填写完整的开始与结束日期".to_owned(),
            )),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CollectionWindow {
    pub since: String,
    pub until: String,
    pub collected_date: String,
}

#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    #[error(
        "未知采集来源：{0:?}（可选：europepmc、pubmed、biorxiv、arxiv、openalex、frontiers、mdpi）"
    )]
    UnknownSource(String),
    #[error("采集窗口 start 晚于 end")]
    InvalidWindow,
    #[error("{0}")]
    InvalidRange(String),
    #[error("来源未在配置中启用：{0}")]
    SourceNotEnabled(String),
    #[error("没有启用的采集来源，请检查 config/collector.json")]
    NoEnabledSources,
    #[error(transparent)]
    Http(#[from] CollectorHttpError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub dry_run: bool,
    pub since: String,
    pub until: String,
    pub collected_date: String,
    pub journals: Vec<String>,
    pub sources: Vec<ProviderReport>,
    pub raw_hits: u32,
    pub deduplicated: usize,
    pub skipped_late: usize,
    pub new_candidates: Vec<CollectedPaper>,
    pub applied: usize,
    pub staging_path: String,
    pub started_at: String,
}

impl RunReport {
    pub fn as_dict(&self) -> Value {
        json!({
            "dryRun": self.dry_run,
            "since": self.since,
            "until": self.until,
            "collectedDate": self.collected_date,
            "journals": self.journals,
            "startedAt": self.started_at,
            "sources": self.sources.iter().map(ProviderReport::as_dict).collect::<Vec<_>>(),
            "rawHits": self.raw_hits,
            "deduplicated": self.deduplicated,
            "skippedLate": self.skipped_late,
            "newCount": self.new_candidates.len(),
            "applied": self.applied,
            "stagingPath": self.staging_path,
        })
    }

    pub fn staging_payload(&self) -> Value {
        let mut payload = self.as_dict();
        if let Some(object) = payload.as_object_mut() {
            object.insert(
                "candidates".to_owned(),
                Value::Array(self.new_candidates.iter().map(staged_candidate).collect()),
            );
        }
        payload
    }
}

fn staged_candidate(paper: &CollectedPaper) -> Value {
    let mut entry = json!({
        "id": paper.id,
        "published": paper.published,
        "journal": paper.journal,
        "journalGroup": paper.journal_group,
        "title": paper.title,
        "doi": paper.doi,
        "abstract": paper.abstract_text,
        "tags": paper.tags,
    });
    if !paper.short_title.is_empty() {
        entry["shortTitle"] = json!(paper.short_title);
    }
    if !paper.collected_date.is_empty() {
        entry["collectedDate"] = json!(paper.collected_date);
    }
    entry
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub fn resolve_window(
    config: &CollectorConfig,
    since: Option<&str>,
    until: Option<&str>,
    collected_date: Option<&str>,
    latest_run: Option<&str>,
) -> CollectionWindow {
    resolve_window_at(
        config,
        since,
        until,
        collected_date,
        latest_run,
        &time::shanghai_today(),
    )
}

pub fn resolve_window_at(
    config: &CollectorConfig,
    since: Option<&str>,
    until: Option<&str>,
    collected_date: Option<&str>,
    latest_run: Option<&str>,
    today: &str,
) -> CollectionWindow {
    let end_date = non_empty(until)
        .or_else(|| non_empty(latest_run))
        .unwrap_or(today)
        .to_owned();
    let start_date = match non_empty(since) {
        Some(value) => value.to_owned(),
        None => time::shift_date(&end_date, -(config.window_days as i64))
            .unwrap_or_else(|| end_date.clone()),
    };
    let collected_date = non_empty(collected_date).unwrap_or(today).to_owned();
    CollectionWindow {
        since: start_date,
        until: end_date,
        collected_date,
    }
}

fn deduplicate_with_upgrades(
    candidates: Vec<CollectedPaper>,
    existing_keys: BTreeSet<String>,
    upgradeable_keys: BTreeSet<String>,
) -> (Vec<CollectedPaper>, usize) {
    let blocking: BTreeSet<String> = existing_keys
        .difference(&upgradeable_keys)
        .cloned()
        .collect();
    let mut seen = blocking;
    let mut new_candidates = Vec::new();
    let mut duplicates = 0;
    for paper in candidates {
        let keys = dedup_keys(&paper.doi, &paper.title);
        if keys.iter().any(|key| seen.contains(key)) {
            duplicates += 1;
            continue;
        }
        let matches_upgrade = keys.iter().any(|key| upgradeable_keys.contains(key));
        if matches_upgrade && is_preprint_identifier(&paper.doi, &paper.journal) {
            duplicates += 1;
            continue;
        }
        seen.extend(keys);
        new_candidates.push(paper);
    }
    (new_candidates, duplicates)
}

pub async fn collect(
    config: &CollectorConfig,
    storage: &Storage,
    options: &CollectOptions,
) -> Result<RunReport, CollectError> {
    collect_with_progress(config, storage, options, None).await
}

pub async fn collect_with_progress(
    config: &CollectorConfig,
    storage: &Storage,
    options: &CollectOptions,
    progress: Option<Arc<CollectionProgress>>,
) -> Result<RunReport, CollectError> {
    collect_with_progress_and_browser(config, storage, options, progress, None).await
}

pub async fn collect_with_progress_and_browser(
    config: &CollectorConfig,
    storage: &Storage,
    options: &CollectOptions,
    progress: Option<Arc<CollectionProgress>>,
    browser_fetcher: Option<Arc<dyn BrowserPageFetcher>>,
) -> Result<RunReport, CollectError> {
    let started_at = time::utc_now();
    let requested_source = non_empty(options.source.as_deref());
    if let Some(source) = requested_source
        && !is_known_source(source)
    {
        return Err(CollectError::UnknownSource(source.to_owned()));
    }
    let mut selected_config = config.with_journals(options.journals.as_deref());
    if let Some(categories) = &options.arxiv_categories {
        selected_config = selected_config.with_arxiv_categories(categories.clone());
    }
    if let Some(categories) = &options.biorxiv_categories {
        selected_config = selected_config.with_biorxiv_categories(categories.clone());
    }
    let latest_run = storage.meta_value("latestRun").await?;
    let window = resolve_window(
        &selected_config,
        options.since.as_deref(),
        options.until.as_deref(),
        options.collected_date.as_deref(),
        latest_run.as_deref(),
    );
    if window.since > window.until {
        return Err(CollectError::InvalidWindow);
    }

    let limit = options
        .limit
        .filter(|value| *value > 0)
        .unwrap_or_else(|| selected_config.max_per_source.max(1));
    let enabled: Vec<&str> = KNOWN_SOURCE_IDS
        .into_iter()
        .filter(|name| selected_config.source_enabled(name))
        .collect();
    let selected: Vec<&str> = if let Some(source) = requested_source {
        if !enabled.contains(&source) {
            return Err(CollectError::SourceNotEnabled(source.to_owned()));
        }
        vec![source]
    } else {
        if enabled.is_empty() {
            return Err(CollectError::NoEnabledSources);
        }
        enabled
    };
    if let Some(progress) = progress.as_deref() {
        progress.set_sources(selected.iter().map(|name| (*name).to_owned()));
        for name in &selected {
            progress.begin_source(name);
        }
    }
    let mut saved_state = state::load_state(storage).await;
    let mut existing = BTreeSet::new();
    for key in saved_state.seen_keys.iter().chain(options.seen_keys.iter()) {
        if !key.trim().is_empty() {
            existing.insert(key.clone());
        }
    }
    let existing_records = storage.existing_paper_keys().await?;
    let mut non_preprint_keys = BTreeSet::new();
    let mut preprint_keys = BTreeSet::new();
    for paper in &existing_records {
        let keys = dedup_keys(&paper.doi, &paper.title);
        if paper.is_preprint {
            preprint_keys.extend(keys);
        } else {
            non_preprint_keys.extend(keys);
        }
    }
    let alias_keys: BTreeSet<String> = storage.existing_alias_keys().await?.into_iter().collect();
    existing.extend(non_preprint_keys.iter().cloned());
    existing.extend(preprint_keys.iter().cloned());
    existing.extend(alias_keys.iter().cloned());
    let upgradeable_keys: BTreeSet<String> = preprint_keys
        .difference(&non_preprint_keys)
        .filter(|key| !alias_keys.contains(*key))
        .cloned()
        .collect();
    let blocking_keys: BTreeSet<String> = existing.difference(&upgradeable_keys).cloned().collect();
    let known_keys = Arc::new(blocking_keys);
    let request = CollectRequest {
        since: window.since.clone(),
        until: window.until.clone(),
        limit,
        collected_date: window.collected_date.clone(),
    };
    let selected_names = selected
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let mut tasks = tokio::task::JoinSet::new();
    for (index, name) in selected_names.iter().cloned().enumerate() {
        // Give each upstream host its own HTTP client/rate limiter so sources
        // can run in parallel instead of waiting on one another's polite
        // rate-limit interval.
        let fetcher = HttpFetcher::from_config(&selected_config)?;
        let config = selected_config.clone();
        let request = request.clone();
        let progress = progress.clone();
        let known_keys = Arc::clone(&known_keys);
        let browser_fetcher = browser_fetcher.clone();
        tasks.spawn(async move {
            let report = match name.as_str() {
                "europepmc" => {
                    let mut provider =
                        EuropePmcProvider::new(config, fetcher).with_known_keys(known_keys);
                    if let Some(progress) = progress {
                        provider = provider.with_progress(progress);
                    }
                    provider.collect(&request).await
                }
                "pubmed" => {
                    let mut provider =
                        PubMedProvider::new(config, fetcher).with_known_keys(known_keys);
                    if let Some(progress) = progress {
                        provider = provider.with_progress(progress);
                    }
                    provider.collect(&request).await
                }
                "biorxiv" => {
                    let mut provider =
                        BioRxivProvider::new(config, fetcher).with_known_keys(known_keys);
                    if let Some(progress) = progress {
                        provider = provider.with_progress(progress);
                    }
                    provider.collect(&request).await
                }
                "arxiv" => {
                    let mut provider =
                        ArxivProvider::new(config, fetcher).with_known_keys(known_keys);
                    if let Some(progress) = progress {
                        provider = provider.with_progress(progress);
                    }
                    provider.collect(&request).await
                }
                "openalex" => {
                    let mut provider =
                        OpenAlexProvider::new(config, fetcher).with_known_keys(known_keys);
                    if let Some(progress) = progress {
                        provider = provider.with_progress(progress);
                    }
                    provider.collect(&request).await
                }
                "frontiers" => match browser_fetcher {
                    Some(browser_fetcher) => {
                        let mut provider = BrowserProvider::frontiers(config, browser_fetcher)
                            .with_known_keys(known_keys);
                        if let Some(progress) = progress {
                            provider = provider.with_progress(progress);
                        }
                        provider.collect(&request).await
                    }
                    None => ProviderReport {
                        source: name,
                        error: Some("浏览器采集运行时未初始化".to_owned()),
                        ..Default::default()
                    },
                },
                "mdpi" => match browser_fetcher {
                    Some(browser_fetcher) => {
                        let mut provider = BrowserProvider::mdpi(config, browser_fetcher)
                            .with_known_keys(known_keys);
                        if let Some(progress) = progress {
                            provider = provider.with_progress(progress);
                        }
                        provider.collect(&request).await
                    }
                    None => ProviderReport {
                        source: name,
                        error: Some("浏览器采集运行时未初始化".to_owned()),
                        ..Default::default()
                    },
                },
                other => ProviderReport {
                    source: other.to_owned(),
                    error: Some("未知采集来源".to_owned()),
                    ..Default::default()
                },
            };
            (index, report)
        });
    }
    let mut collected: BTreeMap<usize, ProviderReport> = BTreeMap::new();
    while let Some(joined) = tasks.join_next().await {
        if let Ok((index, report)) = joined {
            collected.insert(index, report);
        }
    }
    let mut reports = Vec::with_capacity(selected_names.len());
    for (index, name) in selected_names.into_iter().enumerate() {
        reports.push(collected.remove(&index).unwrap_or_else(|| ProviderReport {
            source: name,
            error: Some("采集任务异常".to_owned()),
            ..Default::default()
        }));
    }

    if let Some(progress) = progress.as_deref() {
        for report in &reports {
            progress.finish_source(report);
        }
        progress.set_stage("deduplicating", "正在去重并核对已有论文…", Some(90));
    }
    let raw_hits = reports
        .iter()
        .fold(0u32, |total, report| total.saturating_add(report.raw_hits));
    let all_candidates = reports
        .iter()
        .flat_map(|report| report.candidates.iter().cloned())
        .collect::<Vec<_>>();
    let (new_candidates, duplicates) =
        deduplicate_with_upgrades(all_candidates, existing, upgradeable_keys);
    let skipped_known = reports
        .iter()
        .map(|report| report.skipped_known as usize)
        .sum::<usize>();
    let deduplicated = skipped_known + duplicates;

    let mut report = RunReport {
        dry_run: !options.apply,
        since: window.since,
        until: window.until,
        collected_date: window.collected_date,
        journals: selected_config.all_journals(),
        sources: reports,
        raw_hits,
        deduplicated,
        skipped_late: 0,
        new_candidates,
        applied: 0,
        staging_path: String::new(),
        started_at,
    };
    let staging = report.staging_payload();
    report.staging_path = state::write_staging(storage, &staging).await?;

    if options.apply {
        if let Some(progress) = progress.as_deref() {
            progress.set_stage("saving", "正在写入本地论文库…", Some(96));
        }
        let checked_journals = checked_journals(&selected_config, &report.new_candidates);
        let candidates = report
            .new_candidates
            .iter()
            .map(to_storage_candidate)
            .collect::<Vec<_>>();
        let sources = report
            .sources
            .iter()
            .map(|source| CollectionSourceStatus {
                source: source.source.clone(),
                raw_hits: i64::from(source.raw_hits),
                error: source.error.clone(),
            })
            .collect();
        let batch = CollectionBatch {
            collected_date: report.collected_date.clone(),
            window_start: report.since.clone(),
            window_end: report.until.clone(),
            raw_hits: i64::from(report.raw_hits),
            sources,
            checked_journals,
            candidates,
            fetched_at: time::utc_now(),
        };
        let outcome = storage.apply_collection_batch(&batch).await?;
        report.applied = outcome.applied;
        let mut applied_keys = Vec::new();
        for paper in &report.new_candidates {
            let mut keys = dedup_keys(&paper.doi, &paper.title);
            keys.sort();
            applied_keys.extend(keys);
        }
        state::merge_seen_keys(&mut saved_state, applied_keys);
    }
    saved_state.last_run_at = Some(time::utc_now());
    saved_state.runs.insert(0, report.as_dict());
    saved_state.runs.truncate(20);
    saved_state.last_error = None;
    state::save_state(storage, &saved_state).await?;
    if let Some(progress) = progress {
        progress.complete(&format!(
            "采集完成：新增 {} 篇候选{}",
            report.new_candidates.len(),
            if options.apply {
                "，已入池"
            } else {
                "（预览）"
            }
        ));
    }
    Ok(report)
}

fn checked_journals(
    config: &CollectorConfig,
    candidates: &[CollectedPaper],
) -> Vec<CheckedJournalRecord> {
    let tracked = config.tracked_journals();
    config
        .all_journals()
        .into_iter()
        .filter_map(|name| {
            let matched = candidates
                .iter()
                .filter(|paper| paper.journal == name)
                .count();
            if matched == 0 {
                return None;
            }
            let group = tracked.get(&name).copied().unwrap_or("core").to_owned();
            Some(CheckedJournalRecord {
                name,
                group,
                records: matched as i64,
                new: matched as i64,
            })
        })
        .collect()
}

fn to_storage_candidate(paper: &CollectedPaper) -> CollectionCandidate {
    let short_title = if paper.short_title.trim().is_empty() {
        None
    } else {
        Some(paper.short_title.clone())
    };
    CollectionCandidate {
        id: paper.id.clone(),
        title: paper.title.clone(),
        short_title,
        doi: paper.doi.clone(),
        journal: paper.journal.clone(),
        journal_group: paper.journal_group.clone(),
        published: paper.published.clone(),
        abstract_text: paper.abstract_text.clone(),
        tags: paper.tags.clone(),
        links: paper.links.clone(),
        source: paper.source.clone(),
        source_id: paper.source_id.clone(),
        source_url: paper.source_url.clone(),
        authors: paper.authors.clone(),
        issn: paper.issn.clone(),
        extra: paper.extra.clone(),
    }
}
