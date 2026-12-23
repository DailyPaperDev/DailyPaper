use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::{
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, MAX_SINGLE_QUERY_URL, build_candidate, extra_object,
        is_known_paper, push_unique_issn, resolve_journal,
    },
    text::clean_text,
};

const PARTITION_SIZE: usize = 20;
const MAX_SEARCH_PAGES: u32 = 50;

#[derive(Clone)]
pub struct EuropePmcProvider {
    config: crate::config::CollectorConfig,
    fetcher: HttpFetcher,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl EuropePmcProvider {
    pub fn new(config: crate::config::CollectorConfig, fetcher: HttpFetcher) -> Self {
        Self {
            config,
            fetcher,
            progress: SourceProgressReporter::new("europepmc"),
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

    pub fn build_query(&self, since: &str, until: &str, issn_expr: &str) -> String {
        let mut parts = vec![format!("FIRST_PDATE:[{since} TO {until}]")];
        if !self.config.keywords.is_empty() {
            let terms = self
                .config
                .keywords
                .iter()
                .map(|keyword| format!("\"{keyword}\""))
                .collect::<Vec<_>>()
                .join(" OR ");
            parts.push(format!("TITLE_ABS:({terms})"));
        }
        if !issn_expr.trim().is_empty() {
            parts.push(format!("({issn_expr})"));
        }
        parts.join(" AND ")
    }

    pub fn search_url(
        &self,
        query: &str,
        page: u32,
        page_size: usize,
    ) -> Result<String, CollectorHttpError> {
        let mut url = Url::parse(self.config.europepmc_base_url())
            .map_err(|_| CollectorHttpError::Message("Europe PMC Base URL 无效".to_owned()))?;
        url.query_pairs_mut()
            .append_pair("query", query)
            .append_pair("format", "json")
            .append_pair("pageSize", &page_size.to_string())
            .append_pair("page", &page.to_string())
            .append_pair("resultType", "core")
            .append_pair("sort", "P_PDATE_D desc");
        Ok(url.to_string())
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: "europepmc".to_owned(),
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
        let issn_expr = self.config.issn_query();
        let query = self.build_query(&request.since, &request.until, &issn_expr);
        let page_size = limit.min(100);
        let first_url = self.search_url(&query, 1, page_size)?;
        if first_url.len() > MAX_SINGLE_QUERY_URL {
            let (candidates, requests, raw_hits, skipped_known, partial_error) = self
                .collect_partitioned(
                    &request.since,
                    &request.until,
                    limit,
                    &request.collected_date,
                )
                .await?;
            report.candidates = candidates;
            report.requests = requests;
            report.raw_hits = raw_hits;
            report.skipped_known = skipped_known;
            report.error = partial_error;
            return Ok(());
        }

        match self
            .fetch_pages(&query, limit, &request.collected_date, true)
            .await
        {
            Ok((candidates, requests, raw_hits, skipped_known)) => {
                report.candidates = candidates;
                report.requests = requests;
                report.raw_hits = raw_hits;
                report.skipped_known = skipped_known;
                Ok(())
            }
            Err(_) => {
                let (candidates, requests, raw_hits, skipped_known, partial_error) = self
                    .collect_partitioned(
                        &request.since,
                        &request.until,
                        limit,
                        &request.collected_date,
                    )
                    .await?;
                report.candidates = candidates;
                report.requests = requests;
                report.raw_hits = raw_hits;
                report.skipped_known = skipped_known;
                report.error = partial_error;
                Ok(())
            }
        }
    }

    async fn fetch_pages(
        &self,
        query: &str,
        limit: usize,
        collected_date: &str,
        report_progress: bool,
    ) -> Result<(Vec<CollectedPaper>, u32, u32, u32), CollectorHttpError> {
        let page_size = limit.min(100);
        let mut candidates = Vec::new();
        let mut requests = 0u32;
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        let mut seen_ids = HashSet::new();
        let mut page = 1u32;
        while candidates.len() < limit && page <= MAX_SEARCH_PAGES {
            if report_progress {
                let percent = 12 + ((candidates.len() * 78 / limit.max(1)) as i32).min(78);
                self.report_progress(
                    percent.min(95),
                    format!("Europe PMC 正在检索第 {page} 页…"),
                    raw_hits,
                    candidates.len() as u32,
                );
            }
            let url = self.search_url(query, page, page_size)?;
            let payload = self.fetcher.get_json(&url).await?;
            requests += 1;
            let payload = payload.as_object().ok_or_else(|| {
                CollectorHttpError::Message("Europe PMC 返回非对象 JSON".to_owned())
            })?;
            let results = match payload.get("resultList") {
                None | Some(Value::Null) => &[][..],
                Some(Value::Object(result_list)) => match result_list.get("result") {
                    None | Some(Value::Null) => &[][..],
                    Some(Value::Array(items)) => items.as_slice(),
                    Some(_) => {
                        return Err(CollectorHttpError::Message(
                            "Europe PMC resultList.result 格式异常".to_owned(),
                        ));
                    }
                },
                Some(_) => {
                    return Err(CollectorHttpError::Message(
                        "Europe PMC resultList 格式异常".to_owned(),
                    ));
                }
            };
            for item in results {
                let Some(item) = item.as_object() else {
                    continue;
                };
                raw_hits += 1;
                let source_id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .map(clean_text)
                    .unwrap_or_default();
                if !source_id.is_empty() && !seen_ids.insert(source_id.clone()) {
                    continue;
                }
                if let Some(paper) = self.parse_item(item, collected_date) {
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
            if report_progress {
                let percent = 15
                    + ((candidates.len() * 78 / limit.max(1)) as i32).min(78)
                    + page.min(2) as i32;
                self.report_progress(
                    percent.min(95),
                    format!(
                        "Europe PMC 第 {page} 页：命中 {raw_hits} 条，候选 {} 篇",
                        candidates.len()
                    ),
                    raw_hits,
                    candidates.len() as u32,
                );
            }
            if results.len() < page_size {
                break;
            }
            page += 1;
        }
        Ok((candidates, requests, raw_hits, skipped_known))
    }

    fn parse_item(
        &self,
        item: &serde_json::Map<String, Value>,
        collected_date: &str,
    ) -> Option<CollectedPaper> {
        let text = |key: &str| {
            item.get(key)
                .and_then(Value::as_str)
                .map(clean_text)
                .unwrap_or_default()
        };
        let source = text("source");
        let source_id = text("id");
        let title = text("title");
        let doi = text("doi");
        let mut issns = Vec::new();
        let journal_info = item.get("journalInfo").and_then(Value::as_object);
        let journal_node = journal_info
            .and_then(|info| info.get("journal"))
            .and_then(Value::as_object);
        let journal_from_node = journal_node
            .and_then(|journal| journal.get("title"))
            .and_then(Value::as_str)
            .map(clean_text)
            .unwrap_or_default();
        {
            let field = "journalIssn";
            if let Some(value) = item.get(field).and_then(Value::as_str) {
                push_unique_issn(&mut issns, value);
            }
        }
        if let Some(journal) = journal_node
            && let Some(value) = journal.get("issn").and_then(Value::as_str)
        {
            push_unique_issn(&mut issns, value);
        }
        if let Some(info) = journal_info
            && let Some(value) = info.get("issn").and_then(Value::as_str)
        {
            push_unique_issn(&mut issns, value);
        }
        let raw_journal = if text("journalTitle").is_empty() {
            journal_from_node
        } else {
            text("journalTitle")
        };
        let journal = resolve_journal(&self.config, &raw_journal, &issns);
        let published = if !text("firstPublicationDate").is_empty() {
            text("firstPublicationDate")
        } else {
            text("pubYear")
        };
        let abstract_text = text("abstractText");
        let keywords = item
            .get("keywordList")
            .and_then(|list| list.get("keyword"))
            .map(parse_keywords)
            .unwrap_or_default();
        let authors = item
            .get("authorList")
            .and_then(|list| list.get("author"))
            .and_then(Value::as_array)
            .map(|authors| {
                authors
                    .iter()
                    .filter_map(Value::as_object)
                    .filter_map(|author| {
                        let full = author
                            .get("fullName")
                            .and_then(Value::as_str)
                            .map(clean_text)
                            .filter(|value| !value.is_empty());
                        let collective = author
                            .get("collectiveName")
                            .and_then(Value::as_str)
                            .map(clean_text)
                            .filter(|value| !value.is_empty());
                        let combined = {
                            let first = author
                                .get("firstName")
                                .and_then(Value::as_str)
                                .map(clean_text)
                                .unwrap_or_default();
                            let last = author
                                .get("lastName")
                                .and_then(Value::as_str)
                                .map(clean_text)
                                .unwrap_or_default();
                            clean_text(&format!("{first} {last}"))
                        };
                        full.or(collective)
                            .filter(|value| !value.is_empty())
                            .or(Some(combined).filter(|value| !value.is_empty()))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let source_url = if source_id.is_empty() {
            String::new()
        } else if source.is_empty() {
            format!("https://europepmc.org/article/{source_id}")
        } else {
            format!("https://europepmc.org/article/{source}/{source_id}")
        };
        let extra = extra_object(&[
            ("source", Value::String(source)),
            ("id", Value::String(source_id.clone())),
            ("pmid", item.get("pmid").cloned().unwrap_or(Value::Null)),
            ("pmcid", item.get("pmcid").cloned().unwrap_or(Value::Null)),
            (
                "authorString",
                item.get("authorString").cloned().unwrap_or(Value::Null),
            ),
            (
                "journalTitle",
                item.get("journalTitle").cloned().unwrap_or(Value::Null),
            ),
            (
                "firstPublicationDate",
                item.get("firstPublicationDate")
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            (
                "pubYear",
                item.get("pubYear").cloned().unwrap_or(Value::Null),
            ),
            (
                "isOpenAccess",
                item.get("isOpenAccess").cloned().unwrap_or(Value::Null),
            ),
            ("inEPMC", item.get("inEPMC").cloned().unwrap_or(Value::Null)),
            ("hasPDF", item.get("hasPDF").cloned().unwrap_or(Value::Null)),
            ("doi", item.get("doi").cloned().unwrap_or(Value::Null)),
        ]);
        let issn = issns.into_iter().next().unwrap_or_default();
        build_candidate(
            &self.config,
            "europepmc",
            CandidateInput {
                title,
                doi,
                journal,
                published,
                abstract_text,
                source_id,
                source_url,
                authors,
                issn,
                keywords,
                extra,
            },
            collected_date,
        )
    }

    fn partitioned_issns(&self) -> Vec<String> {
        let mut issns = Vec::new();
        for journal in self.config.all_journals() {
            if let Some(values) = self.config.journal_issns.get(&journal) {
                for issn in values {
                    let cleaned = clean_text(issn);
                    if !cleaned.is_empty() && !issns.contains(&cleaned) {
                        issns.push(cleaned);
                    }
                }
            }
        }
        issns
    }

    async fn collect_partitioned(
        &self,
        since: &str,
        until: &str,
        limit: usize,
        collected_date: &str,
    ) -> Result<(Vec<CollectedPaper>, u32, u32, u32, Option<String>), CollectorHttpError> {
        let issns = self.partitioned_issns();
        let chunks = issns
            .chunks(PARTITION_SIZE)
            .map(|chunk| chunk.to_vec())
            .collect::<Vec<_>>();
        if chunks.is_empty() {
            return Err(CollectorHttpError::Message(
                "Europe PMC 分批检索没有可用期刊 ISSN".to_owned(),
            ));
        }
        let chunk_count = chunks.len();
        self.report_progress(
            10,
            format!("Europe PMC 分批检索：共 {chunk_count} 批…"),
            0,
            0,
        );
        let semaphore = Arc::new(Semaphore::new(self.config.concurrency.min(chunk_count)));
        let mut tasks = JoinSet::new();
        for (index, chunk) in chunks.into_iter().enumerate() {
            let provider = self.clone();
            let semaphore = semaphore.clone();
            let since = since.to_owned();
            let until = until.to_owned();
            let collected_date = collected_date.to_owned();
            tasks.spawn(async move {
                let _permit = semaphore.acquire_owned().await;
                let issn_expr = chunk
                    .iter()
                    .map(|issn| format!("\"{issn}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                let query = provider.build_query(&since, &until, &issn_expr);
                let result = provider
                    .fetch_pages(&query, limit, &collected_date, false)
                    .await;
                (index, result)
            });
        }
        let mut results: BTreeMap<usize, (Vec<CollectedPaper>, u32, u32, u32)> = BTreeMap::new();
        let mut errors = Vec::new();
        let mut completed_chunks = 0usize;
        let mut completed_raw_hits = 0u32;
        let mut completed_candidates = 0u32;
        while let Some(joined) = tasks.join_next().await {
            completed_chunks += 1;
            match joined {
                Ok((index, Ok(result))) => {
                    completed_raw_hits = completed_raw_hits.saturating_add(result.2);
                    completed_candidates =
                        completed_candidates.saturating_add(result.0.len() as u32);
                    results.insert(index, result);
                }
                Ok((index, Err(error))) => errors.push((index, error)),
                Err(_) => errors.push((
                    usize::MAX,
                    CollectorHttpError::Message("Europe PMC 分批检索任务异常".to_owned()),
                )),
            }
            let percent = 15 + (75 * completed_chunks as i32 / chunk_count.max(1) as i32);
            self.report_progress(
                percent.min(95),
                format!("Europe PMC 分批检索：{completed_chunks}/{chunk_count} 批完成"),
                completed_raw_hits,
                completed_candidates,
            );
        }
        if results.is_empty() {
            errors.sort_by_key(|(index, _)| *index);
            return Err(errors.into_iter().next().map(|(_, error)| error).unwrap_or(
                CollectorHttpError::Message("Europe PMC 分批检索失败".to_owned()),
            ));
        }
        let mut candidates = Vec::new();
        let mut seen_paper_ids = HashSet::new();
        let mut requests = 0u32;
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        for (chunk_candidates, chunk_requests, chunk_raw_hits, chunk_skipped_known) in
            results.into_values()
        {
            requests += chunk_requests;
            raw_hits += chunk_raw_hits;
            skipped_known = skipped_known.saturating_add(chunk_skipped_known);
            for paper in chunk_candidates {
                if !seen_paper_ids.insert(paper.id.clone()) {
                    continue;
                }
                if candidates.len() < limit {
                    candidates.push(paper);
                }
            }
        }
        let partial_error = if errors.is_empty() {
            None
        } else {
            errors.sort_by_key(|(index, _)| *index);
            Some(format!(
                "{}/{} 批查询失败：{}",
                errors.len(),
                chunk_count,
                errors[0].1
            ))
        };
        Ok((candidates, requests, raw_hits, skipped_known, partial_error))
    }
}

fn parse_keywords(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![clean_text(text)],
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(clean_text)
            .collect(),
        _ => Vec::new(),
    }
}
