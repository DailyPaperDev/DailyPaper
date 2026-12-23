use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::{
    config::CollectorConfig,
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    normalize::normalize_doi,
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, build_preprint_candidate, extra_object, is_known_paper,
    },
    text::{clean_text, html_to_text},
};

const PAGE_SIZE: u64 = 30;
const MAX_PAGES: u64 = 80;
const JOURNAL_NAME: &str = "bioRxiv";
const JOURNAL_GROUP: &str = "extended";

#[derive(Clone)]
pub struct BioRxivProvider {
    config: CollectorConfig,
    fetcher: HttpFetcher,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl BioRxivProvider {
    pub fn new(config: CollectorConfig, fetcher: HttpFetcher) -> Self {
        Self {
            config,
            fetcher,
            progress: SourceProgressReporter::new("biorxiv"),
            known_keys: Arc::new(BTreeSet::new()),
        }
    }

    pub fn with_progress(mut self, progress: Arc<CollectionProgress>) -> Self {
        self.progress = self.progress.with_progress(progress);
        self
    }

    pub fn with_known_keys(mut self, known_keys: Arc<BTreeSet<String>>) -> Self {
        self.known_keys = known_keys;
        self
    }

    fn report_progress(&self, percent: i32, message: String, raw_hits: u32, candidates: u32) {
        self.progress.report(percent, message, raw_hits, candidates);
    }

    fn details_url(
        &self,
        since: &str,
        until: &str,
        cursor: u64,
    ) -> Result<String, CollectorHttpError> {
        let base = self.config.biorxiv_base_url();
        let mut url = Url::parse(base)
            .map_err(|_| CollectorHttpError::Message("bioRxiv Base URL 无效".to_owned()))?;
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|_| CollectorHttpError::Message("bioRxiv Base URL 无效".to_owned()))?;
            segments.push(since).push(until).push(&cursor.to_string());
        }
        Ok(url.to_string())
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: "biorxiv".to_owned(),
            ..Default::default()
        };
        if let Err(error) = self.collect_into(&mut report, request).await {
            report.error = Some(error.to_string());
        }
        report
    }

    async fn collect_into(
        &self,
        report: &mut ProviderReport,
        request: &CollectRequest,
    ) -> Result<(), CollectorHttpError> {
        let limit = request.limit.max(1);
        self.report_progress(10, "bioRxiv 正在检索预印本…".to_owned(), 0, 0);
        let first = self.fetch_page(&request.since, &request.until, 0).await?;
        report.requests += 1;
        let first_received = first.received as u64;
        let total = first.total.unwrap_or(first_received).max(first_received);
        if total == 0 {
            self.report_progress(95, "bioRxiv 未命中预印本".to_owned(), 0, 0);
            return Ok(());
        }
        let total_pages = total.div_ceil(PAGE_SIZE).max(1);
        let selected_pages = total_pages.min(MAX_PAGES);
        let start_page = total_pages - selected_pages;
        let end_page = total_pages;
        let include_first = start_page == 0;

        let mut pages: BTreeMap<u64, BioRxivPage> = BTreeMap::new();
        if include_first {
            pages.insert(0, first);
        }
        let completed_initial = u64::from(include_first);
        if completed_initial > 0 {
            self.report_progress(
                15 + (70 * completed_initial / selected_pages) as i32,
                format!("bioRxiv 获取中：{completed_initial}/{selected_pages} 页完成"),
                0,
                0,
            );
        }

        let mut tasks = JoinSet::new();
        let semaphore = Arc::new(Semaphore::new(
            self.config.concurrency.min(selected_pages as usize),
        ));
        for page_index in start_page..end_page {
            if include_first && page_index == 0 {
                continue;
            }
            let provider = self.clone();
            let semaphore = semaphore.clone();
            let since = request.since.clone();
            let until = request.until.clone();
            tasks.spawn(async move {
                let _permit = semaphore.acquire_owned().await;
                let result = provider
                    .fetch_page(&since, &until, page_index * PAGE_SIZE)
                    .await;
                (page_index, result)
            });
        }

        let mut completed_pages = completed_initial;
        let mut first_error = None;
        while let Some(joined) = tasks.join_next().await {
            completed_pages += 1;
            match joined {
                Ok((page_index, Ok(page))) => {
                    report.requests += 1;
                    pages.insert(page_index, page);
                }
                Ok((_, Err(error))) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
                Err(_) => {
                    if first_error.is_none() {
                        first_error = Some(CollectorHttpError::Message(
                            "bioRxiv 分页任务异常".to_owned(),
                        ));
                    }
                }
            }
            let percent = 15 + (70 * completed_pages / selected_pages.max(1)) as i32;
            self.report_progress(
                percent.min(85),
                format!("bioRxiv 获取中：{completed_pages}/{selected_pages} 页完成"),
                0,
                0,
            );
        }
        if let Some(error) = first_error {
            return Err(error);
        }

        let records = pages
            .into_values()
            .flat_map(|page| page.records)
            .collect::<Vec<_>>();
        let (candidates, raw_hits, skipped_known) =
            self.build_candidates(records, &request.collected_date, limit);
        report.raw_hits = raw_hits;
        report.skipped_known = skipped_known;
        report.candidates = candidates;
        self.report_progress(
            90,
            format!("bioRxiv 筛选完成：候选 {} 篇", report.candidates.len()),
            report.raw_hits,
            report.candidates.len() as u32,
        );
        Ok(())
    }

    async fn fetch_page(
        &self,
        since: &str,
        until: &str,
        cursor: u64,
    ) -> Result<BioRxivPage, CollectorHttpError> {
        let url = self.details_url(since, until, cursor)?;
        let payload = self.fetcher.get_json(&url).await?;
        parse_page(&payload)
    }

    fn build_candidates(
        &self,
        records: Vec<BioRxivRecord>,
        collected_date: &str,
        limit: usize,
    ) -> (Vec<CollectedPaper>, u32, u32) {
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        let mut latest: BTreeMap<String, BioRxivRecord> = BTreeMap::new();
        for record in records {
            if !matches_keywords(&self.config, &record) {
                continue;
            }
            raw_hits = raw_hits.saturating_add(1);
            match latest.get(&record.doi) {
                Some(existing) if !is_newer_version(&record, existing) => {}
                _ => {
                    latest.insert(record.doi.clone(), record);
                }
            }
        }
        let mut ordered = latest.into_values().collect::<Vec<_>>();
        ordered.sort_by(|left, right| {
            right
                .date
                .cmp(&left.date)
                .then_with(|| left.doi.cmp(&right.doi))
        });
        let mut candidates = Vec::new();
        for record in ordered {
            if let Some(paper) = self.build_candidate(record, collected_date) {
                if is_known_paper(&self.known_keys, &paper.doi, &paper.title) {
                    skipped_known = skipped_known.saturating_add(1);
                    continue;
                }
                candidates.push(paper);
                if candidates.len() >= limit {
                    break;
                }
            }
        }
        (candidates, raw_hits, skipped_known)
    }

    fn build_candidate(
        &self,
        record: BioRxivRecord,
        collected_date: &str,
    ) -> Option<CollectedPaper> {
        let source_url = if record.version.is_empty() {
            format!("https://www.biorxiv.org/content/{}", record.doi)
        } else {
            format!(
                "https://www.biorxiv.org/content/{}v{}",
                record.doi, record.version
            )
        };
        let extra = extra_object(&[
            ("doi", Value::String(record.doi.clone())),
            ("journal", Value::String(JOURNAL_NAME.to_owned())),
            ("category", Value::String(record.category)),
            ("version", Value::String(record.version)),
            ("type", Value::String(record.kind)),
            ("license", Value::String(record.license)),
            ("publishedDoi", Value::String(record.published)),
            ("server", Value::String(record.server)),
            ("jatsxml", Value::String(record.jatsxml)),
        ]);
        build_preprint_candidate(
            &self.config,
            "biorxiv",
            CandidateInput {
                title: record.title,
                doi: record.doi.clone(),
                journal: JOURNAL_NAME.to_owned(),
                published: record.date,
                abstract_text: record.abstract_text,
                source_id: record.doi,
                source_url,
                authors: record.authors,
                issn: String::new(),
                keywords: Vec::new(),
                extra,
            },
            collected_date,
            JOURNAL_GROUP,
        )
    }
}

#[derive(Clone, Debug)]
struct BioRxivRecord {
    doi: String,
    title: String,
    abstract_text: String,
    authors: Vec<String>,
    date: String,
    version: String,
    category: String,
    kind: String,
    license: String,
    published: String,
    jatsxml: String,
    server: String,
}

struct BioRxivPage {
    records: Vec<BioRxivRecord>,
    received: usize,
    total: Option<u64>,
}

fn parse_page(payload: &Value) -> Result<BioRxivPage, CollectorHttpError> {
    let Some(object) = payload.as_object() else {
        return Err(CollectorHttpError::Message(
            "bioRxiv 返回非对象 JSON".to_owned(),
        ));
    };
    let mut total = None;
    if let Some(messages) = object.get("messages").and_then(Value::as_array)
        && let Some(first) = messages.first().and_then(Value::as_object)
    {
        if first
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|status| status.eq_ignore_ascii_case("no posts found"))
        {
            return Ok(BioRxivPage {
                records: Vec::new(),
                received: 0,
                total: Some(0),
            });
        }
        total = first.get("total").and_then(parse_count);
    }
    let collection = match object.get("collection") {
        Some(Value::Array(items)) => items.as_slice(),
        None | Some(Value::Null) => &[][..],
        Some(_) => {
            return Err(CollectorHttpError::Message(
                "bioRxiv collection 格式异常".to_owned(),
            ));
        }
    };
    let received = collection.len();
    let records = collection
        .iter()
        .filter_map(parse_record)
        .collect::<Vec<_>>();
    Ok(BioRxivPage {
        records,
        received,
        total,
    })
}

fn parse_count(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn parse_record(item: &Value) -> Option<BioRxivRecord> {
    let object = item.as_object()?;
    let text = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(clean_text)
            .unwrap_or_default()
    };
    let doi = normalize_doi(&text("doi"));
    if doi.is_empty() {
        return None;
    }
    let authors = text("authors")
        .split(';')
        .map(clean_text)
        .filter(|author| !author.is_empty() && !author.eq_ignore_ascii_case("NA"))
        .collect::<Vec<_>>();
    let field = |key: &str| {
        let value = text(key);
        if value.eq_ignore_ascii_case("NA") {
            String::new()
        } else {
            value
        }
    };
    Some(BioRxivRecord {
        doi,
        title: text("title"),
        abstract_text: text("abstract"),
        authors,
        date: text("date"),
        version: field("version"),
        category: field("category"),
        kind: field("type"),
        license: field("license"),
        published: field("published"),
        jatsxml: field("jatsxml"),
        server: field("server"),
    })
}

fn matches_keywords(config: &CollectorConfig, record: &BioRxivRecord) -> bool {
    let haystack =
        html_to_text(&format!("{} {}", record.title, record.abstract_text)).to_lowercase();
    config.keywords.iter().any(|keyword| {
        let needle = clean_text(keyword).to_lowercase();
        !needle.is_empty() && haystack.contains(&needle)
    })
}

fn version_number(record: &BioRxivRecord) -> u64 {
    record.version.trim().parse().unwrap_or(0)
}

fn is_newer_version(record: &BioRxivRecord, existing: &BioRxivRecord) -> bool {
    let record_version = version_number(record);
    let existing_version = version_number(existing);
    record_version > existing_version
        || (record_version == existing_version && record.date >= existing.date)
}
