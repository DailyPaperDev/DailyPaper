use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde_json::Value;
use url::Url;

use crate::{
    config::CollectorConfig,
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    normalize::{dedup_keys, normalize_doi, parse_date},
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, build_supplemental_candidate, extra_object, is_known_paper,
    },
    text::{clean_text, html_to_text},
    time,
};

const MAX_FILTER_ISSN_VALUES: usize = 100;
const MAX_PER_PAGE: usize = 200;
const OPENALEX_SELECT: &str = "id,doi,title,display_name,publication_date,publication_year,abstract_inverted_index,authorships,primary_location,type";

#[derive(Clone, Debug)]
struct ConfiguredJournal {
    name: String,
    issns: Vec<String>,
}

#[derive(Clone)]
pub struct OpenAlexProvider {
    config: CollectorConfig,
    fetcher: HttpFetcher,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl OpenAlexProvider {
    pub fn new(config: CollectorConfig, fetcher: HttpFetcher) -> Self {
        Self {
            config,
            fetcher,
            progress: SourceProgressReporter::new("openalex"),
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

    fn configured_journals(&self) -> Vec<ConfiguredJournal> {
        let mut journals = Vec::new();
        for journal in self.config.openalex_journals() {
            let Some(values) = self.config.journal_issns.get(&journal) else {
                continue;
            };
            let mut seen = BTreeSet::new();
            let mut issns = Vec::new();
            for value in values {
                let normalized = clean_text(value).to_ascii_uppercase();
                if !normalized.is_empty() && seen.insert(normalized.clone()) {
                    issns.push(normalized);
                }
            }
            if !issns.is_empty() {
                journals.push(ConfiguredJournal {
                    name: journal,
                    issns,
                });
            }
        }
        journals
    }

    fn keyword_search(&self) -> Option<String> {
        let terms = self
            .config
            .keywords
            .iter()
            .filter_map(|keyword| {
                let cleaned = clean_text(keyword).replace('"', " ");
                let phrase = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
                (!phrase.is_empty()).then(|| format!("\"{phrase}\""))
            })
            .collect::<Vec<_>>();
        (!terms.is_empty()).then(|| terms.join("|"))
    }

    fn build_filter(
        &self,
        issns: &[String],
        request: &CollectRequest,
    ) -> Result<String, CollectorHttpError> {
        if !time::is_valid_date(&request.since) || !time::is_valid_date(&request.until) {
            return Err(CollectorHttpError::Message(
                "OpenAlex 检索日期无效".to_owned(),
            ));
        }
        let mut filters = vec![
            format!("primary_location.source.issn:{}", issns.join("|")),
            format!("from_publication_date:{}", request.since),
            format!("to_publication_date:{}", request.until),
            "type:article".to_owned(),
        ];
        if let Some(keyword_search) = self.keyword_search() {
            filters.push(format!("title_and_abstract.search:{keyword_search}"));
        }
        Ok(filters.join(","))
    }

    fn search_url(&self, filter: &str, per_page: usize) -> Result<String, CollectorHttpError> {
        let mut url = Url::parse(self.config.openalex_base_url())
            .map_err(|_| CollectorHttpError::Message("OpenAlex Base URL 无效".to_owned()))?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("filter", filter)
                .append_pair("per-page", &per_page.to_string())
                .append_pair("sort", "publication_date:desc")
                .append_pair("select", OPENALEX_SELECT);
            if !self.config.contact_email.is_empty() {
                query.append_pair("mailto", self.config.contact_email.trim());
            }
        }
        Ok(url.to_string())
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: "openalex".to_owned(),
            ..Default::default()
        };
        if let Err(error) = self.collect_into(&mut report, request).await {
            report.error = Some(error.to_string());
        }
        report
    }

    async fn fetch_page(
        &self,
        issns: &[String],
        request: &CollectRequest,
        per_page: usize,
    ) -> Result<PageResult, CollectorHttpError> {
        let filter = self.build_filter(issns, request)?;
        let url = self.search_url(&filter, per_page)?;
        let payload = self.fetcher.get_json(&url).await?;
        parse_results(&payload, &self.config, per_page)
    }

    async fn collect_into(
        &self,
        report: &mut ProviderReport,
        request: &CollectRequest,
    ) -> Result<(), CollectorHttpError> {
        let limit = request.limit.max(1);
        let journals = self.configured_journals();
        if journals.is_empty() {
            self.report_progress(95, "OpenAlex 没有需要补采的期刊".to_owned(), 0, 0);
            return Ok(());
        }
        let batches = journal_batches(journals);
        let batch_count = batches.len();
        let mut records = Vec::new();
        for (index, batch) in batches.into_iter().enumerate() {
            let percent = 15 + ((index * 55) / batch_count.max(1)) as i32;
            self.report_progress(
                percent.min(75),
                format!("OpenAlex 正在补采第 {}/{} 批期刊…", index + 1, batch_count),
                records.len() as u32,
                0,
            );
            let mut batch_records = Vec::new();
            let mut batch_issns = Vec::new();
            let mut seen = BTreeSet::new();
            for journal in &batch {
                for issn in &journal.issns {
                    if seen.insert(issn.clone()) {
                        batch_issns.push(issn.clone());
                    }
                }
            }
            if !batch_issns.is_empty() {
                let page = self.fetch_page(&batch_issns, request, MAX_PER_PAGE).await?;
                report.requests += 1;
                batch_records.extend(page.records);
                if page.truncated {
                    let covered = batch_records
                        .iter()
                        .map(|record| record.journal.as_str())
                        .collect::<BTreeSet<_>>();
                    let missing = batch
                        .iter()
                        .filter(|journal| !covered.contains(journal.name.as_str()))
                        .collect::<Vec<_>>();
                    let missing_count = missing.len();
                    for (missing_index, journal) in missing.into_iter().enumerate() {
                        let follow_up_percent = percent
                            + ((((missing_index + 1) * 10) / missing_count.max(1)) as i32).min(9);
                        self.report_progress(
                            follow_up_percent.min(75),
                            format!("OpenAlex 正在补查低产期刊 {}…", journal.name),
                            (records.len() + batch_records.len()) as u32,
                            0,
                        );
                        let page = self
                            .fetch_page(&journal.issns, request, limit.min(MAX_PER_PAGE))
                            .await?;
                        report.requests += 1;
                        batch_records.extend(page.records);
                    }
                }
            }
            records.extend(batch_records);
        }

        let records = interleave_by_journal(records);
        let mut seen = BTreeSet::new();
        let mut candidates = Vec::new();
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        for record in records {
            let keys = dedup_keys(&record.doi, &record.title);
            if keys.iter().any(|key| seen.contains(key)) {
                continue;
            }
            seen.extend(keys);
            raw_hits = raw_hits.saturating_add(1);
            let Some(paper) = self.build_candidate(record, &request.collected_date) else {
                continue;
            };
            if is_known_paper(&self.known_keys, &paper.doi, &paper.title) {
                skipped_known = skipped_known.saturating_add(1);
                continue;
            }
            candidates.push(paper);
            if candidates.len() >= limit {
                break;
            }
        }
        candidates.sort_by(|left, right| {
            right
                .published
                .cmp(&left.published)
                .then_with(|| left.source_id.cmp(&right.source_id))
        });
        report.raw_hits = raw_hits;
        report.skipped_known = skipped_known;
        report.candidates = candidates;
        self.report_progress(
            95,
            format!("OpenAlex 筛选完成：候选 {} 篇", report.candidates.len()),
            report.raw_hits,
            report.candidates.len() as u32,
        );
        Ok(())
    }

    fn build_candidate(
        &self,
        record: OpenAlexRecord,
        collected_date: &str,
    ) -> Option<CollectedPaper> {
        let issn = record.issns.first().cloned().unwrap_or_default();
        let extra = extra_object(&[
            ("provider", Value::String("openalex".to_owned())),
            ("openalexId", Value::String(record.source_id.clone())),
            ("doi", Value::String(record.doi.clone())),
            ("journal", Value::String(record.journal.clone())),
            (
                "sourceDisplayName",
                Value::String(record.source_display_name),
            ),
            ("issn", Value::String(issn.clone())),
            ("type", Value::String(record.work_type)),
            ("landingPageUrl", Value::String(record.landing_page_url)),
        ]);
        build_supplemental_candidate(
            &self.config,
            "openalex",
            CandidateInput {
                title: record.title,
                doi: record.doi,
                journal: record.journal,
                published: record.published,
                abstract_text: record.abstract_text,
                source_id: record.source_id.clone(),
                source_url: record.source_url,
                authors: record.authors,
                issn,
                keywords: Vec::new(),
                extra,
            },
            collected_date,
        )
    }
}

fn journal_batches(journals: Vec<ConfiguredJournal>) -> Vec<Vec<ConfiguredJournal>> {
    let mut batches = Vec::new();
    let mut batch = Vec::new();
    let mut issn_count = 0usize;
    for journal in journals {
        if !batch.is_empty() && issn_count + journal.issns.len() > MAX_FILTER_ISSN_VALUES {
            batches.push(std::mem::take(&mut batch));
            issn_count = 0;
        }
        issn_count += journal.issns.len();
        batch.push(journal);
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    batches
}

#[derive(Clone, Debug)]
struct OpenAlexRecord {
    source_id: String,
    doi: String,
    title: String,
    journal: String,
    published: String,
    abstract_text: String,
    authors: Vec<String>,
    issns: Vec<String>,
    source_url: String,
    source_display_name: String,
    work_type: String,
    landing_page_url: String,
}

fn interleave_by_journal(records: Vec<OpenAlexRecord>) -> Vec<OpenAlexRecord> {
    let mut groups: BTreeMap<String, Vec<OpenAlexRecord>> = BTreeMap::new();
    for record in records {
        groups
            .entry(record.journal.clone())
            .or_default()
            .push(record);
    }
    let mut groups = groups
        .into_values()
        .map(|mut group| {
            group.sort_by(|left, right| {
                right
                    .published
                    .cmp(&left.published)
                    .then_with(|| left.source_id.cmp(&right.source_id))
            });
            group
        })
        .collect::<Vec<_>>();
    groups.sort_by(|left, right| {
        let left_latest = left.first().map(|record| record.published.as_str());
        let right_latest = right.first().map(|record| record.published.as_str());
        let left_journal = left.first().map(|record| record.journal.as_str());
        let right_journal = right.first().map(|record| record.journal.as_str());
        right_latest
            .cmp(&left_latest)
            .then_with(|| left_journal.cmp(&right_journal))
    });
    let mut interleaved = Vec::new();
    let mut index = 0;
    loop {
        let mut added = false;
        for group in &groups {
            if let Some(record) = group.get(index) {
                interleaved.push(record.clone());
                added = true;
            }
        }
        if !added {
            break;
        }
        index += 1;
    }
    interleaved
}

struct PageResult {
    records: Vec<OpenAlexRecord>,
    truncated: bool,
}

fn parse_results(
    payload: &Value,
    config: &CollectorConfig,
    per_page: usize,
) -> Result<PageResult, CollectorHttpError> {
    let object = payload
        .as_object()
        .ok_or_else(|| CollectorHttpError::Message("OpenAlex 返回非对象 JSON".to_owned()))?;
    let results = object
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| CollectorHttpError::Message("OpenAlex results 格式异常".to_owned()))?;
    let total_count = object
        .get("meta")
        .and_then(|meta| meta.get("count"))
        .and_then(Value::as_u64);
    let truncated = total_count.map_or(results.len() >= per_page, |count| {
        count > results.len() as u64
    });
    let records = results
        .iter()
        .filter_map(|work| parse_work(work, config))
        .collect();
    Ok(PageResult { records, truncated })
}

fn parse_work(work: &Value, config: &CollectorConfig) -> Option<OpenAlexRecord> {
    let work_id = work.get("id").and_then(Value::as_str)?.trim();
    let source_id = work_id
        .rsplit('/')
        .next()
        .filter(|value| !value.is_empty())?;
    if let Some(work_type) = work.get("type").and_then(Value::as_str)
        && !work_type.eq_ignore_ascii_case("article")
    {
        return None;
    }
    let doi = normalize_doi(work.get("doi").and_then(Value::as_str).unwrap_or(""));
    if doi.is_empty() {
        return None;
    }
    let title = work
        .get("title")
        .and_then(Value::as_str)
        .or_else(|| work.get("display_name").and_then(Value::as_str))
        .map(html_to_text)
        .filter(|value| !value.is_empty())?;
    let published = parse_publication_date(work)?;
    let primary_location = work.get("primary_location");
    let source = primary_location.and_then(|value| value.get("source"));
    let source_display_name = source
        .and_then(|value| value.get("display_name"))
        .and_then(Value::as_str)
        .map(clean_text)
        .unwrap_or_default();
    let issns = source.map(parse_source_issns).unwrap_or_default();
    let journal = resolve_journal(config, &source_display_name, &issns)?;
    let landing_page_url = primary_location
        .and_then(|value| value.get("landing_page_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
        .map(str::to_owned)
        .unwrap_or_default();
    let source_url = if !landing_page_url.is_empty() {
        landing_page_url.clone()
    } else {
        format!("https://doi.org/{doi}")
    };
    Some(OpenAlexRecord {
        source_id: source_id.to_owned(),
        doi,
        title,
        journal,
        published,
        abstract_text: decode_abstract(work.get("abstract_inverted_index")),
        authors: parse_authors(work),
        issns,
        source_url,
        source_display_name,
        work_type: work
            .get("type")
            .and_then(Value::as_str)
            .map(clean_text)
            .unwrap_or_default(),
        landing_page_url,
    })
}

fn resolve_journal(
    config: &CollectorConfig,
    source_display_name: &str,
    issns: &[String],
) -> Option<String> {
    let tracked = config.tracked_journals();
    for issn in issns {
        for (name, configured) in &config.journal_issns {
            if tracked.contains_key(name)
                && configured
                    .iter()
                    .any(|value| value.eq_ignore_ascii_case(issn))
            {
                return Some(name.clone());
            }
        }
    }
    let display_name = html_to_text(source_display_name);
    tracked.contains_key(&display_name).then_some(display_name)
}

fn parse_publication_date(work: &Value) -> Option<String> {
    if let Some(value) = work.get("publication_date").and_then(Value::as_str) {
        let parsed = parse_date(value);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    let year = work.get("publication_year").and_then(|value| {
        value
            .as_u64()
            .map(|year| format!("{year:04}"))
            .or_else(|| value.as_str().map(str::to_owned))
    })?;
    let parsed = parse_date(&year);
    (!parsed.is_empty()).then_some(parsed)
}

fn parse_source_issns(source: &Value) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut issns = Vec::new();
    let mut push = |raw: &str| {
        let value = clean_text(raw).to_ascii_uppercase();
        if !value.is_empty() && seen.insert(value.clone()) {
            issns.push(value);
        }
    };
    match source.get("issn") {
        Some(Value::Array(items)) => {
            for item in items.iter().filter_map(Value::as_str) {
                push(item);
            }
        }
        Some(Value::String(value)) => push(value),
        _ => {}
    }
    if let Some(value) = source.get("issn_l").and_then(Value::as_str) {
        push(value);
    }
    issns
}

fn parse_authors(work: &Value) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut authors = Vec::new();
    for authorship in work
        .get("authorships")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = authorship
            .get("author")
            .and_then(|author| author.get("display_name"))
            .and_then(Value::as_str)
            .or_else(|| authorship.get("raw_author_name").and_then(Value::as_str));
        if let Some(name) = name {
            let cleaned = clean_text(name);
            if !cleaned.is_empty() && seen.insert(cleaned.clone()) {
                authors.push(cleaned);
            }
        }
    }
    authors
}

fn decode_abstract(index: Option<&Value>) -> String {
    let Some(index) = index.and_then(Value::as_object) else {
        return String::new();
    };
    let mut words = Vec::new();
    for (word, positions) in index {
        let Some(positions) = positions.as_array() else {
            continue;
        };
        for position in positions.iter().filter_map(Value::as_u64) {
            words.push((position, word.as_str()));
        }
    }
    words.sort_by_key(|(position, _)| *position);
    let text = words
        .into_iter()
        .map(|(_, word)| word)
        .collect::<Vec<_>>()
        .join(" ");
    html_to_text(&text).chars().take(4000).collect()
}
