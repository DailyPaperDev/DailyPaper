use std::{collections::BTreeSet, sync::Arc};

use dailypaper_browser::{
    ArticleMetadata, PageMode, PublisherId, publisher_policy, validate_publisher_url,
};
use serde_json::Value;
use url::Url;

use crate::{
    browser::{BrowserPageFetcher, BrowserPageRequest, MAX_BROWSER_PAGES},
    config::CollectorConfig,
    models::ProviderReport,
    normalize::{normalize_doi, parse_date},
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, build_candidate, extra_object, is_known_paper,
        push_unique_issn, resolve_journal,
    },
    text::{clean_text, html_to_text},
    time,
};

const DEFAULT_FRONTIERS_BASE_URL: &str = "https://www.frontiersin.org";
const DEFAULT_MDPI_BASE_URL: &str = "https://www.mdpi.com";

#[derive(Clone)]
pub struct BrowserProvider {
    source: &'static str,
    publisher: PublisherId,
    config: CollectorConfig,
    fetcher: Arc<dyn BrowserPageFetcher>,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl BrowserProvider {
    pub fn frontiers(config: CollectorConfig, fetcher: Arc<dyn BrowserPageFetcher>) -> Self {
        Self::new("frontiers", PublisherId::Frontiers, config, fetcher)
    }

    pub fn mdpi(config: CollectorConfig, fetcher: Arc<dyn BrowserPageFetcher>) -> Self {
        Self::new("mdpi", PublisherId::Mdpi, config, fetcher)
    }

    fn new(
        source: &'static str,
        publisher: PublisherId,
        config: CollectorConfig,
        fetcher: Arc<dyn BrowserPageFetcher>,
    ) -> Self {
        Self {
            source,
            publisher,
            config,
            fetcher,
            progress: SourceProgressReporter::new(source),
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

    fn display_name(&self) -> &'static str {
        publisher_policy(self.publisher).display_name
    }

    fn report_progress(&self, percent: i32, message: String, raw_hits: u32, candidates: u32) {
        self.progress.report(percent, message, raw_hits, candidates);
    }

    fn default_base_url(&self) -> &'static str {
        match self.publisher {
            PublisherId::Frontiers => DEFAULT_FRONTIERS_BASE_URL,
            PublisherId::Mdpi => DEFAULT_MDPI_BASE_URL,
            _ => "",
        }
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: self.source.to_owned(),
            ..Default::default()
        };
        if let Err(error) = self.collect_into(&mut report, request).await {
            report.error = Some(error);
        }
        report
    }

    async fn collect_into(
        &self,
        report: &mut ProviderReport,
        request: &CollectRequest,
    ) -> Result<(), String> {
        let display_name = self.display_name();
        if !time::is_valid_date(&request.since)
            || !time::is_valid_date(&request.until)
            || request.since > request.until
        {
            return Err(format!("{display_name} 采集日期窗口无效"));
        }
        let source_config = self
            .config
            .sources
            .get(self.source)
            .cloned()
            .unwrap_or_default();
        if source_config.journal_urls.is_empty() {
            return Err(format!("未配置 {display_name} 期刊列表 URL"));
        }
        let tracked = self.config.tracked_journals();
        let base_url = if source_config.base_url.trim().is_empty() {
            self.default_base_url()
        } else {
            source_config.base_url.trim()
        };
        let base = Url::parse(base_url)
            .map_err(|error| format!("{display_name} Base URL 无效：{error}"))?;
        let policy = publisher_policy(self.publisher);
        let mut targets = Vec::new();
        for (journal, raw_url) in &source_config.journal_urls {
            if !tracked.contains_key(journal) || raw_url.trim().is_empty() {
                continue;
            }
            let parsed = base.join(raw_url.trim()).map_err(|error| {
                format!("{display_name} 期刊 {journal} 的列表 URL 无效：{error}")
            })?;
            validate_publisher_url(policy, &parsed).map_err(|error| {
                format!("{display_name} 期刊 {journal} 的列表 URL 不可用：{error}")
            })?;
            targets.push((journal.clone(), parsed.to_string()));
        }
        if targets.is_empty() {
            self.report_progress(90, format!("{display_name} 没有已选中的目标期刊"), 0, 0);
            return Ok(());
        }

        let limit = request.limit.max(1);
        let max_pages = source_config.max_pages.clamp(1, MAX_BROWSER_PAGES);
        self.report_progress(
            10,
            format!("{display_name} 正在准备采集 {} 个期刊列表…", targets.len()),
            0,
            0,
        );

        let mut candidates = Vec::new();
        let mut raw_hits = 0u32;
        let mut skipped_known = 0u32;
        let mut seen = BTreeSet::new();
        let mut first_error = None;

        for (index, (target_journal, url)) in targets.iter().enumerate() {
            if candidates.len() >= limit {
                break;
            }
            let percent = 10 + (index as i32 * 75 / targets.len().max(1) as i32);
            self.report_progress(
                percent,
                format!(
                    "{display_name} 正在采集 {target_journal}（{}/{}）…",
                    index + 1,
                    targets.len()
                ),
                raw_hits,
                candidates.len() as u32,
            );
            let result = self
                .fetcher
                .fetch_page(BrowserPageRequest {
                    publisher: self.publisher,
                    mode: PageMode::List,
                    url: url.clone(),
                    force_refresh: false,
                    max_pages,
                })
                .await;
            let page = match result {
                Ok(page) => page,
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(format!(
                            "{display_name} 采集 {target_journal} 失败：{error}"
                        ));
                    }
                    continue;
                }
            };
            report.requests = report.requests.saturating_add(1);

            for article in page.extraction.articles {
                if candidates.len() >= limit {
                    break;
                }
                let title = html_to_text(article.title.as_deref().unwrap_or(""));
                if title.is_empty() {
                    continue;
                }
                let doi = normalize_doi(article.doi.as_deref().unwrap_or(""));
                let source_url = article.url.as_deref().map(clean_text).unwrap_or_default();
                let source_id = article
                    .source_id
                    .as_deref()
                    .map(clean_text)
                    .filter(|value| !value.is_empty())
                    .or_else(|| (!doi.is_empty()).then(|| doi.clone()))
                    .or_else(|| (!source_url.is_empty()).then(|| source_url.clone()))
                    .unwrap_or_default();
                let identity = if !doi.is_empty() {
                    format!("doi:{}", doi.to_ascii_lowercase())
                } else if !source_id.is_empty() {
                    format!("id:{}", source_id.to_ascii_lowercase())
                } else {
                    format!("title:{}", title.to_ascii_lowercase())
                };
                if !seen.insert(identity) {
                    continue;
                }
                let Some((journal, issn)) = self.resolve_article_journal(&article, target_journal)
                else {
                    continue;
                };
                raw_hits = raw_hits.saturating_add(1);

                let published = parse_date(article.published_at.as_deref().unwrap_or(""));
                if published.is_empty() || published < request.since || published > request.until {
                    continue;
                }
                let abstract_text = article.abstract_text.as_deref().unwrap_or("");
                if !matches_keywords(&self.config, &title, abstract_text, &article.keywords) {
                    continue;
                }

                let extra = extra_object(&[
                    (
                        "publisher",
                        Value::String(
                            article
                                .publisher
                                .clone()
                                .filter(|value| !value.trim().is_empty())
                                .unwrap_or_else(|| display_name.to_owned()),
                        ),
                    ),
                    (
                        "journal",
                        Value::String(
                            article
                                .journal
                                .clone()
                                .unwrap_or_else(|| target_journal.clone()),
                        ),
                    ),
                    ("volume", optional_string(article.volume.clone())),
                    ("issue", optional_string(article.issue.clone())),
                    ("pages", optional_string(article.pages.clone())),
                    ("articleType", optional_string(article.article_type.clone())),
                    ("language", optional_string(article.language.clone())),
                    ("pdfUrl", optional_string(article.pdf_url.clone())),
                ]);
                let Some(candidate) = build_candidate(
                    &self.config,
                    self.source,
                    CandidateInput {
                        title,
                        doi,
                        journal,
                        published,
                        abstract_text: abstract_text.to_owned(),
                        source_id,
                        source_url,
                        authors: article.authors.clone(),
                        issn,
                        keywords: article.keywords.clone(),
                        extra,
                    },
                    &request.collected_date,
                ) else {
                    continue;
                };
                if is_known_paper(&self.known_keys, &candidate.doi, &candidate.title) {
                    skipped_known = skipped_known.saturating_add(1);
                    continue;
                }
                candidates.push(candidate);
            }
        }

        candidates.sort_by(|left, right| {
            right
                .published
                .cmp(&left.published)
                .then_with(|| left.doi.cmp(&right.doi))
        });
        report.raw_hits = raw_hits;
        report.skipped_known = skipped_known;
        report.candidates = candidates;
        report.error = first_error;
        self.report_progress(
            90,
            format!(
                "{display_name} 筛选完成：候选 {} 篇",
                report.candidates.len()
            ),
            report.raw_hits,
            report.candidates.len() as u32,
        );
        Ok(())
    }

    fn resolve_article_journal(
        &self,
        article: &ArticleMetadata,
        target_journal: &str,
    ) -> Option<(String, String)> {
        let mut issns = Vec::new();
        if let Some(raw) = article.issn.as_deref() {
            for value in raw.split([',', ';', '/', ' ']) {
                push_unique_issn(&mut issns, value);
            }
        }
        let raw_journal = article.journal.as_deref().unwrap_or("");
        let tracked = self.config.tracked_journals();
        let mut journal = resolve_journal(&self.config, raw_journal, &issns);
        if !tracked.contains_key(&journal) {
            if tracked.contains_key(target_journal) {
                journal = target_journal.to_owned();
            } else {
                return None;
            }
        }
        if issns.is_empty()
            && let Some(configured) = self.config.journal_issns.get(&journal)
        {
            issns = configured.clone();
        }
        Some((journal, issns.into_iter().next().unwrap_or_default()))
    }
}

fn optional_string(value: Option<String>) -> Value {
    value.map(Value::String).unwrap_or(Value::Null)
}

fn matches_keywords(
    config: &CollectorConfig,
    title: &str,
    abstract_text: &str,
    keywords: &[String],
) -> bool {
    if config.keywords.is_empty() {
        return true;
    }
    let mut haystack = html_to_text(&format!("{title} {abstract_text}")).to_lowercase();
    if !keywords.is_empty() {
        haystack.push(' ');
        haystack.push_str(&keywords.join(" ").to_lowercase());
    }
    config.keywords.iter().any(|keyword| {
        let needle = clean_text(keyword).to_lowercase();
        !needle.is_empty() && haystack.contains(&needle)
    })
}
