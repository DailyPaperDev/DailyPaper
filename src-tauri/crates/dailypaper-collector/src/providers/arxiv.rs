use std::{collections::BTreeSet, sync::Arc};

use roxmltree::Node;
use serde_json::{Value, json};
use url::Url;

use crate::{
    arxiv_categories::normalize_arxiv_categories,
    config::CollectorConfig,
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    normalize::{normalize_doi, parse_date},
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, build_preprint_candidate, extra_object, is_known_paper,
    },
    text::{clean_text, html_to_text},
    time,
};

const PAGE_SIZE: usize = 100;
const MAX_PAGES: usize = 10;
const JOURNAL_NAME: &str = "arXiv";
const JOURNAL_GROUP: &str = "extended";

#[derive(Clone)]
pub struct ArxivProvider {
    config: CollectorConfig,
    fetcher: HttpFetcher,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl ArxivProvider {
    pub fn new(config: CollectorConfig, fetcher: HttpFetcher) -> Self {
        Self {
            config,
            fetcher,
            progress: SourceProgressReporter::new("arxiv"),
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

    fn configured_categories(&self) -> Result<Vec<String>, CollectorHttpError> {
        let categories = normalize_arxiv_categories(self.config.arxiv_categories())
            .map_err(|error| CollectorHttpError::Message(error.to_string()))?;
        if categories.is_empty() {
            return Err(CollectorHttpError::Message("未选择 arXiv 分区".to_owned()));
        }
        Ok(categories)
    }

    fn build_query(
        &self,
        categories: &[String],
        since: &str,
        until: &str,
    ) -> Result<String, CollectorHttpError> {
        if !time::is_valid_date(since) || !time::is_valid_date(until) {
            return Err(CollectorHttpError::Message("arXiv 检索日期无效".to_owned()));
        }
        let category_expression = categories
            .iter()
            .map(|category| format!("cat:{category}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        Ok(format!(
            "({category_expression}) AND submittedDate:[{}0000 TO {}2359]",
            since.replace('-', ""),
            until.replace('-', "")
        ))
    }

    fn search_url(&self, query: &str, start: usize) -> Result<String, CollectorHttpError> {
        let mut url = Url::parse(self.config.arxiv_base_url())
            .map_err(|_| CollectorHttpError::Message("arXiv Base URL 无效".to_owned()))?;
        url.query_pairs_mut()
            .append_pair("search_query", query)
            .append_pair("start", &start.to_string())
            .append_pair("max_results", &PAGE_SIZE.to_string())
            .append_pair("sortBy", "submittedDate")
            .append_pair("sortOrder", "descending");
        Ok(url.to_string())
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: "arxiv".to_owned(),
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
        let categories = self.configured_categories()?;
        let query = self.build_query(&categories, &request.since, &request.until)?;
        self.report_progress(
            10,
            format!("arXiv 正在检索 {} 个分区…", categories.len()),
            0,
            0,
        );

        let mut candidates = Vec::new();
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        let mut seen_ids = BTreeSet::new();
        let mut start = 0usize;
        let mut page = 1usize;
        while candidates.len() < limit && page <= MAX_PAGES {
            let percent = 15 + (((page - 1) * 70) / MAX_PAGES) as i32;
            self.report_progress(
                percent.min(85),
                format!("arXiv 正在检索第 {page} 页…"),
                raw_hits,
                candidates.len() as u32,
            );
            let url = self.search_url(&query, start)?;
            let xml = self.fetcher.get_text(&url).await?;
            report.requests += 1;
            let feed = parse_feed(&xml)?;
            if feed.entries.is_empty() {
                break;
            }
            let received = feed.entries.len();
            for entry in feed.entries {
                if !matches_keywords(&self.config, &entry) {
                    continue;
                }
                raw_hits = raw_hits.saturating_add(1);
                if !seen_ids.insert(entry.source_id.clone()) {
                    continue;
                }
                let Some(paper) = self.build_candidate(entry, &request.collected_date) else {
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
            start = start.saturating_add(received);
            if let Some(total) = feed.total_results {
                if start >= total {
                    break;
                }
            } else if received < PAGE_SIZE {
                break;
            }
            page += 1;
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
            90,
            format!("arXiv 筛选完成：候选 {} 篇", report.candidates.len()),
            report.raw_hits,
            report.candidates.len() as u32,
        );
        Ok(())
    }

    fn build_candidate(&self, entry: ArxivEntry, collected_date: &str) -> Option<CollectedPaper> {
        let canonical_doi = format!("10.48550/arXiv.{}", entry.source_id);
        let published_doi = normalize_doi(&entry.published_doi);
        let extra = extra_object(&[
            ("doi", Value::String(canonical_doi.clone())),
            ("journal", Value::String(JOURNAL_NAME.to_owned())),
            ("category", Value::String(entry.primary_category)),
            ("categories", json!(entry.categories)),
            ("version", Value::String(entry.version)),
            ("pdfUrl", Value::String(entry.pdf_url)),
            ("publishedDoi", Value::String(published_doi)),
            ("comment", Value::String(entry.comment)),
            ("journalRef", Value::String(entry.journal_ref)),
        ]);
        build_preprint_candidate(
            &self.config,
            "arxiv",
            CandidateInput {
                title: entry.title,
                doi: canonical_doi,
                journal: JOURNAL_NAME.to_owned(),
                published: entry.published,
                abstract_text: entry.abstract_text,
                source_id: entry.source_id,
                source_url: entry.source_url,
                authors: entry.authors,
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
struct ArxivEntry {
    source_id: String,
    source_url: String,
    version: String,
    title: String,
    abstract_text: String,
    authors: Vec<String>,
    published: String,
    primary_category: String,
    categories: Vec<String>,
    pdf_url: String,
    published_doi: String,
    comment: String,
    journal_ref: String,
}

struct ArxivFeed {
    entries: Vec<ArxivEntry>,
    total_results: Option<usize>,
}

fn parse_feed(xml: &str) -> Result<ArxivFeed, CollectorHttpError> {
    let document = roxmltree::Document::parse(xml)
        .map_err(|_| CollectorHttpError::Message("arXiv 返回无效 Atom XML".to_owned()))?;
    let feed = document.root_element();
    if feed.tag_name().name() != "feed" {
        return Err(CollectorHttpError::Message(
            "arXiv 返回非 Atom feed".to_owned(),
        ));
    }
    let total_results = child_text(feed, "totalResults").trim().parse().ok();
    let entries = feed
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "entry")
        .filter_map(parse_entry)
        .collect();
    Ok(ArxivFeed {
        entries,
        total_results,
    })
}

fn parse_entry(entry: Node<'_, '_>) -> Option<ArxivEntry> {
    let (source_id, version) = normalize_arxiv_id(&child_text(entry, "id"))?;
    let title = clean_text(&child_text(entry, "title"));
    if title.is_empty() {
        return None;
    }
    let abstract_text = clean_text(&child_text(entry, "summary"));
    let authors = entry
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "author")
        .filter_map(|author| {
            let name = clean_text(&child_text(author, "name"));
            (!name.is_empty()).then_some(name)
        })
        .collect();
    let mut categories = Vec::new();
    for category in entry
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "category")
    {
        let term = clean_text(category.attribute("term").unwrap_or(""));
        if !term.is_empty() && !categories.iter().any(|existing| existing == &term) {
            categories.push(term);
        }
    }
    let mut primary_category = child(entry, "primary_category")
        .and_then(|node| node.attribute("term"))
        .map(clean_text)
        .unwrap_or_default();
    if primary_category.is_empty() {
        primary_category = categories.first().cloned().unwrap_or_default();
    }
    let pdf_url = entry
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "link")
        .find_map(|link| {
            let href = link.attribute("href").map(str::trim).unwrap_or("");
            if href.is_empty() {
                return None;
            }
            let title = link.attribute("title").unwrap_or("");
            let mime = link.attribute("type").unwrap_or("");
            (title.eq_ignore_ascii_case("pdf") || mime.eq_ignore_ascii_case("application/pdf"))
                .then(|| href.to_owned())
        })
        .unwrap_or_default();
    let published = parse_date(&child_text(entry, "published"));
    Some(ArxivEntry {
        source_url: format!("https://arxiv.org/abs/{source_id}"),
        source_id,
        version,
        title,
        abstract_text,
        authors,
        published,
        primary_category,
        categories,
        pdf_url,
        published_doi: clean_text(&child_text(entry, "doi")),
        comment: clean_text(&child_text(entry, "comment")),
        journal_ref: clean_text(&child_text(entry, "journal_ref")),
    })
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn child_text(node: Node<'_, '_>, name: &str) -> String {
    child(node, name).map(node_text).unwrap_or_default()
}

fn node_text(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|child| child.is_text())
        .filter_map(|child| child.text())
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_arxiv_id(raw: &str) -> Option<(String, String)> {
    let mut text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(stripped) = text
        .get(..6)
        .filter(|prefix| prefix.eq_ignore_ascii_case("arxiv:"))
        .map(|_| &text[6..])
    {
        text = stripped.trim();
    }
    let lower = text.to_ascii_lowercase();
    let path = if lower.starts_with("http://") || lower.starts_with("https://") {
        Url::parse(text).ok()?.path().to_owned()
    } else if let Some(position) = lower.find("/abs/") {
        text[position + 5..].to_owned()
    } else if let Some(position) = lower.find("/pdf/") {
        text[position + 5..].to_owned()
    } else {
        text.to_owned()
    };
    let trimmed = path.trim().trim_start_matches('/');
    let lowered = trimmed.to_ascii_lowercase();
    let id = if lowered.starts_with("abs/") || lowered.starts_with("pdf/") {
        &trimmed[4..]
    } else {
        trimmed
    };
    let id = id
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/');
    let id = id.strip_suffix(".pdf").unwrap_or(id);
    if id.is_empty() || id.chars().any(char::is_whitespace) {
        return None;
    }
    let (base, version) = strip_version(id);
    if base.is_empty() {
        return None;
    }
    Some((
        base.to_ascii_lowercase(),
        version.map(str::to_owned).unwrap_or_default(),
    ))
}

fn strip_version(id: &str) -> (&str, Option<&str>) {
    let bytes = id.as_bytes();
    let mut index = bytes.len();
    while index > 0 && bytes[index - 1].is_ascii_digit() {
        index -= 1;
    }
    if index < bytes.len() && index > 1 && matches!(bytes[index - 1], b'v' | b'V') {
        return (&id[..index - 1], Some(&id[index - 1..]));
    }
    (id, None)
}

fn matches_keywords(config: &CollectorConfig, entry: &ArxivEntry) -> bool {
    let haystack = html_to_text(&format!("{} {}", entry.title, entry.abstract_text)).to_lowercase();
    config.keywords.iter().any(|keyword| {
        let needle = clean_text(keyword).to_lowercase();
        !needle.is_empty() && haystack.contains(&needle)
    })
}
