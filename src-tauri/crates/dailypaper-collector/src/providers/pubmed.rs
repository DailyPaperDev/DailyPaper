use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::{
    http::{CollectorHttpError, HttpFetcher},
    models::{CollectedPaper, ProviderReport},
    progress::{CollectionProgress, SourceProgressReporter},
    providers::{
        CandidateInput, CollectRequest, build_candidate, extra_object, is_known_paper,
        push_unique_issn, resolve_journal,
    },
    text::clean_text,
};

const EFETCH_BATCH_SIZE: usize = 150;
const MAX_ADDITIONAL_SEARCH_PAGES: usize = 20;

#[derive(Clone)]
pub struct PubMedProvider {
    config: crate::config::CollectorConfig,
    fetcher: HttpFetcher,
    progress: SourceProgressReporter,
    known_keys: Arc<BTreeSet<String>>,
}

impl PubMedProvider {
    pub fn new(config: crate::config::CollectorConfig, fetcher: HttpFetcher) -> Self {
        Self {
            config,
            fetcher,
            progress: SourceProgressReporter::new("pubmed"),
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

    fn esearch_url(&self) -> String {
        format!("{}/esearch.fcgi", self.config.pubmed_base_url())
    }

    fn efetch_url(&self) -> String {
        format!("{}/efetch.fcgi", self.config.pubmed_base_url())
    }

    fn eutils_params(&self, params: &mut Vec<(String, String)>) {
        params.push(("tool".to_owned(), "DailyPaper".to_owned()));
        if !self.config.contact_email.is_empty() {
            params.push(("email".to_owned(), self.config.contact_email.clone()));
        }
    }

    pub async fn collect(&self, request: &CollectRequest) -> ProviderReport {
        let mut report = ProviderReport {
            source: "pubmed".to_owned(),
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
        let edat = format!(
            "({}[EDAT] : {}[EDAT])",
            request.since.replace('-', "/"),
            request.until.replace('-', "/")
        );
        let issn_query = self.config.issn_query();
        let mut term = if issn_query.is_empty() {
            edat
        } else {
            format!("({issn_query}) AND {edat}")
        };
        if !self.config.keywords.is_empty() {
            let terms = self
                .config
                .keywords
                .iter()
                .map(|keyword| format!("\"{keyword}\"[Title/Abstract]"))
                .collect::<Vec<_>>()
                .join(" OR ");
            term = format!("{term} AND ({terms})");
        }
        let mut params = vec![
            ("db".to_owned(), "pubmed".to_owned()),
            ("term".to_owned(), term),
            ("retmode".to_owned(), "json".to_owned()),
            ("retmax".to_owned(), limit.to_string()),
            ("sort".to_owned(), "pub date".to_owned()),
        ];
        self.eutils_params(&mut params);
        self.report_progress(10, "PubMed 正在检索文献…".to_owned(), 0, 0);
        let payload = self
            .fetcher
            .post_form_json_with_get_fallback(&self.esearch_url(), &params)
            .await?;
        report.requests += 1;
        let pmids = parse_pmids(&payload, limit);
        report.raw_hits = pmids.len() as u32;
        self.report_progress(
            25,
            format!("PubMed 命中 {} 条，准备获取摘要…", report.raw_hits),
            report.raw_hits,
            0,
        );
        if pmids.is_empty() {
            self.report_progress(95, "PubMed 未命中文献".to_owned(), 0, 0);
            return Ok(());
        }

        let batches = pmids
            .chunks(EFETCH_BATCH_SIZE)
            .map(|batch| batch.to_vec())
            .collect::<Vec<_>>();
        let batch_count = batches.len();
        let mut results: BTreeMap<usize, Vec<CollectedPaper>> = BTreeMap::new();
        if batches.len() == 1 {
            self.report_progress(
                35,
                "PubMed 获取摘要：0/1 批完成".to_owned(),
                report.raw_hits,
                0,
            );
            let papers = self
                .fetch_batch(&batches[0], &request.collected_date)
                .await?;
            report.requests += 1;
            self.report_progress(
                90,
                format!("PubMed 摘要获取完成：候选 {} 篇", papers.len().min(limit)),
                report.raw_hits,
                papers.len().min(limit) as u32,
            );
            results.insert(0, papers);
        } else {
            self.report_progress(
                30,
                format!("PubMed 获取摘要：共 {batch_count} 批…"),
                report.raw_hits,
                0,
            );
            let semaphore = Arc::new(Semaphore::new(self.config.concurrency.min(batches.len())));
            let mut tasks = JoinSet::new();
            for (index, batch) in batches.into_iter().enumerate() {
                let provider = self.clone();
                let semaphore = semaphore.clone();
                let collected_date = request.collected_date.clone();
                tasks.spawn(async move {
                    let _permit = semaphore.acquire_owned().await;
                    let result = provider.fetch_batch(&batch, &collected_date).await;
                    (index, result)
                });
            }
            let mut first_error = None;
            let mut completed_batches = 0usize;
            let mut completed_candidates = 0usize;
            while let Some(joined) = tasks.join_next().await {
                completed_batches += 1;
                match joined {
                    Ok((index, Ok(papers))) => {
                        completed_candidates = completed_candidates.saturating_add(papers.len());
                        results.insert(index, papers);
                    }
                    Ok((_, Err(error))) => {
                        if first_error.is_none() {
                            first_error = Some(error);
                        }
                    }
                    Err(_) => {
                        if first_error.is_none() {
                            first_error = Some(CollectorHttpError::Message(
                                "PubMed 批次抓取任务异常".to_owned(),
                            ));
                        }
                    }
                }
                let percent = 35 + (55 * completed_batches as i32 / batch_count.max(1) as i32);
                self.report_progress(
                    percent.min(95),
                    format!("PubMed 获取摘要：{completed_batches}/{batch_count} 批完成"),
                    report.raw_hits,
                    completed_candidates.min(limit) as u32,
                );
            }
            if let Some(error) = first_error {
                return Err(error);
            }
            report.requests += results.len() as u32;
        }

        let mut candidates = Vec::new();
        let mut skipped_known = 0u32;
        for papers in results.into_values() {
            for paper in papers {
                if is_known_paper(&self.known_keys, &paper.doi, &paper.title) {
                    skipped_known = skipped_known.saturating_add(1);
                    continue;
                }
                candidates.push(paper);
                if candidates.len() >= limit {
                    break;
                }
            }
            if candidates.len() >= limit {
                break;
            }
        }

        let first_page_size = pmids.len();
        let mut offset = first_page_size;
        let mut extra_pages = 0usize;
        while candidates.len() < limit
            && skipped_known > 0
            && first_page_size >= limit
            && extra_pages < MAX_ADDITIONAL_SEARCH_PAGES
        {
            extra_pages += 1;
            let mut page_params = params.clone();
            page_params.push(("retstart".to_owned(), offset.to_string()));
            let page_payload = self
                .fetcher
                .post_form_json_with_get_fallback(&self.esearch_url(), &page_params)
                .await?;
            report.requests += 1;
            let page_pmids = parse_pmids(&page_payload, limit);
            if page_pmids.is_empty() {
                break;
            }
            let page_size = page_pmids.len();
            report.raw_hits = report.raw_hits.saturating_add(page_size as u32);
            offset += page_size;
            for batch in page_pmids.chunks(EFETCH_BATCH_SIZE) {
                let papers = self.fetch_batch(batch, &request.collected_date).await?;
                report.requests += 1;
                for paper in papers {
                    if is_known_paper(&self.known_keys, &paper.doi, &paper.title) {
                        skipped_known = skipped_known.saturating_add(1);
                        continue;
                    }
                    candidates.push(paper);
                    if candidates.len() >= limit {
                        break;
                    }
                }
                if candidates.len() >= limit {
                    break;
                }
            }
            if page_size < limit {
                break;
            }
        }
        report.skipped_known = skipped_known;
        report.candidates = candidates;
        Ok(())
    }

    async fn fetch_batch(
        &self,
        batch: &[String],
        collected_date: &str,
    ) -> Result<Vec<CollectedPaper>, CollectorHttpError> {
        let mut params = vec![
            ("db".to_owned(), "pubmed".to_owned()),
            ("id".to_owned(), batch.join(",")),
            ("retmode".to_owned(), "xml".to_owned()),
            ("rettype".to_owned(), "abstract".to_owned()),
        ];
        self.eutils_params(&mut params);
        let xml_payload = self
            .fetcher
            .post_form_text_with_get_fallback(&self.efetch_url(), &params)
            .await?;
        let provider = self.clone();
        let collected_date = collected_date.to_owned();
        tokio::task::spawn_blocking(move || provider.parse_xml(&xml_payload, &collected_date))
            .await
            .map_err(|_| CollectorHttpError::Message("PubMed XML 解析任务异常".to_owned()))?
    }

    fn parse_xml(
        &self,
        payload: &str,
        collected_date: &str,
    ) -> Result<Vec<CollectedPaper>, CollectorHttpError> {
        let document = roxmltree::Document::parse_with_options(
            payload,
            roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
        .map_err(|_| CollectorHttpError::Message("PubMed EFetch XML 解析失败".to_owned()))?;
        let mut papers = Vec::new();
        for article in document
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "PubmedArticle")
        {
            if let Some(paper) = self.parse_article(article, collected_date) {
                papers.push(paper);
            }
        }
        Ok(papers)
    }

    fn parse_article(
        &self,
        article: roxmltree::Node<'_, '_>,
        collected_date: &str,
    ) -> Option<CollectedPaper> {
        let citation = first_child(article, "MedlineCitation")?;
        let article_node = first_child(citation, "Article")?;
        let pmid = first_child(citation, "PMID")
            .map(element_text_clean)
            .unwrap_or_default();
        let title = first_child(article_node, "ArticleTitle")
            .map(element_text)
            .unwrap_or_default();
        let journal_node = first_child(article_node, "Journal");
        let raw_journal = journal_node
            .and_then(|journal| first_child(journal, "Title"))
            .map(element_text_clean)
            .unwrap_or_default();
        let mut issns = Vec::new();
        if let Some(journal) = journal_node {
            for node in journal
                .children()
                .filter(|child| child.is_element() && child.tag_name().name() == "ISSN")
            {
                push_unique_issn(&mut issns, &element_text(node));
            }
            if let Some(linking) = first_child(journal, "ISSNLinking") {
                push_unique_issn(&mut issns, &element_text(linking));
            }
        }
        let journal = resolve_journal(&self.config, &raw_journal, &issns);
        let mut doi = String::new();
        let mut pmcid = String::new();
        if let Some(pubmed_data) = first_child(article, "PubmedData")
            && let Some(id_list) = first_child(pubmed_data, "ArticleIdList")
        {
            for id_node in id_list
                .children()
                .filter(|child| child.is_element() && child.tag_name().name() == "ArticleId")
            {
                let id_type = id_node.attribute("IdType").unwrap_or("");
                let value = element_text_clean(id_node);
                if value.is_empty() {
                    continue;
                }
                if id_type.eq_ignore_ascii_case("doi") && doi.is_empty() {
                    doi = value;
                } else if id_type.eq_ignore_ascii_case("pmc") && pmcid.is_empty() {
                    pmcid = value;
                }
            }
        }
        if doi.is_empty() {
            for location in article_node
                .children()
                .filter(|child| child.is_element() && child.tag_name().name() == "ELocationID")
            {
                if location
                    .attribute("EIdType")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("doi"))
                {
                    let value = element_text_clean(location);
                    if !value.is_empty() {
                        doi = value;
                        break;
                    }
                }
            }
        }
        let abstract_text = article_node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "Abstract")
            .map(|abstract_node| {
                abstract_node
                    .children()
                    .filter(|child| child.is_element() && child.tag_name().name() == "AbstractText")
                    .map(element_text)
                    .filter(|text| !text.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let date_node = article_node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "ArticleDate")
            .or_else(|| {
                journal_node
                    .and_then(|journal| first_child(journal, "JournalIssue"))
                    .and_then(|issue| first_child(issue, "PubDate"))
            });
        let published = date_node.map(parse_pubmed_date_node).unwrap_or_default();
        let mut keywords = Vec::new();
        for keyword_list in citation
            .children()
            .filter(|child| child.is_element() && child.tag_name().name() == "KeywordList")
        {
            for keyword in keyword_list
                .children()
                .filter(|child| child.is_element() && child.tag_name().name() == "Keyword")
            {
                let value = element_text_clean(keyword);
                if !value.is_empty() {
                    keywords.push(value);
                }
            }
        }
        let authors = article_node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "AuthorList")
            .map(|author_list| {
                author_list
                    .children()
                    .filter(|child| child.is_element() && child.tag_name().name() == "Author")
                    .filter_map(parse_author)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let source_url = if pmid.is_empty() {
            String::new()
        } else {
            format!("https://pubmed.ncbi.nlm.nih.gov/{pmid}/")
        };
        let extra = extra_object(&[
            ("pmid", Value::String(pmid.clone())),
            ("doi", Value::String(doi.clone())),
            ("journal", Value::String(journal.clone())),
            (
                "issn",
                Value::String(issns.first().cloned().unwrap_or_default()),
            ),
            ("pmcid", Value::String(pmcid)),
        ]);
        let issn = issns.into_iter().next().unwrap_or_default();
        build_candidate(
            &self.config,
            "pubmed",
            CandidateInput {
                title,
                doi,
                journal,
                published,
                abstract_text,
                source_id: pmid,
                source_url,
                authors,
                issn,
                keywords,
                extra,
            },
            collected_date,
        )
    }
}

fn first_child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn element_text(node: roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|descendant| descendant.is_text())
        .filter_map(|descendant| descendant.text())
        .collect::<String>()
}

fn element_text_clean(node: roxmltree::Node<'_, '_>) -> String {
    clean_text(&element_text(node))
}

fn parse_author(node: roxmltree::Node<'_, '_>) -> Option<String> {
    if let Some(collective) = first_child(node, "CollectiveName") {
        let value = element_text_clean(collective);
        if !value.is_empty() {
            return Some(value);
        }
    }
    let first = first_child(node, "ForeName")
        .map(element_text_clean)
        .unwrap_or_default();
    let last = first_child(node, "LastName")
        .map(element_text_clean)
        .unwrap_or_default();
    let combined = clean_text(&format!("{first} {last}"));
    if combined.is_empty() {
        None
    } else {
        Some(combined)
    }
}

fn parse_pubmed_date_node(node: roxmltree::Node<'_, '_>) -> String {
    let year = first_child(node, "Year")
        .map(element_text_clean)
        .unwrap_or_default();
    let month = first_child(node, "Month")
        .map(element_text_clean)
        .unwrap_or_default();
    let day = first_child(node, "Day")
        .map(element_text_clean)
        .unwrap_or_default();
    let medline = first_child(node, "MedlineDate")
        .map(element_text_clean)
        .unwrap_or_default();
    parse_pubmed_date_parts(&year, &month, &day, &medline)
}

pub fn parse_pubmed_date_parts(year: &str, month: &str, day: &str, medline: &str) -> String {
    if !year.is_empty() && !month.is_empty() {
        let month_number = month.parse::<u32>().ok().or_else(|| {
            let prefix: String = month
                .chars()
                .take(3)
                .collect::<String>()
                .to_ascii_lowercase();
            match prefix.as_str() {
                "jan" => Some(1),
                "feb" => Some(2),
                "mar" => Some(3),
                "apr" => Some(4),
                "may" => Some(5),
                "jun" => Some(6),
                "jul" => Some(7),
                "aug" => Some(8),
                "sep" => Some(9),
                "oct" => Some(10),
                "nov" => Some(11),
                "dec" => Some(12),
                _ => None,
            }
        });
        if let Some(month_number) = month_number {
            let day_number = day.parse::<u32>().unwrap_or(1);
            let candidate = format!("{year}-{month_number:02}-{day_number:02}");
            let parsed = crate::normalize::parse_date(&candidate);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    if !medline.is_empty() {
        let parsed = crate::normalize::parse_date(medline);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    if year.is_empty() {
        String::new()
    } else {
        year.to_owned()
    }
}

fn parse_pmids(payload: &Value, limit: usize) -> Vec<String> {
    payload
        .get("esearchresult")
        .and_then(|value| value.get("idlist"))
        .and_then(Value::as_array)
        .map(|idlist| {
            idlist
                .iter()
                .filter_map(|value| match value {
                    Value::String(text) => Some(clean_text(text)),
                    Value::Number(number) => Some(number.to_string()),
                    _ => None,
                })
                .filter(|pmid| !pmid.is_empty())
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}
