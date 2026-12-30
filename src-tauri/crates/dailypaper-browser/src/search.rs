use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::BrowserError;
use crate::html::{clean_text, decode_html_entities, find_tag_end, parse_attributes};
use crate::publishers::validate_allowed_url;
use crate::rate_limit::RateLimitPolicy;

const MAX_SEARCH_RESULTS: usize = 20;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchSource {
    PubMed,
    CrossRef,
    Nature,
}

impl SearchSource {
    pub fn parse(value: &str) -> Result<Self, BrowserError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pubmed" | "pmc" => Ok(Self::PubMed),
            "crossref" | "cross_ref" => Ok(Self::CrossRef),
            "nature" | "nature.com" | "springer_nature" => Ok(Self::Nature),
            _ => Err(BrowserError::InvalidConfig(format!(
                "不支持的学术搜索来源：{value}"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PubMed => "pubmed",
            Self::CrossRef => "crossref",
            Self::Nature => "nature",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SearchPolicy {
    pub source: SearchSource,
    pub display_name: &'static str,
    pub allowed_hosts: &'static [&'static str],
    pub min_interval: Duration,
    pub jitter: Duration,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
    pub challenge_backoff: Duration,
    pub max_challenge_backoff: Duration,
}

const SEARCH_POLICIES: [SearchPolicy; 3] = [
    SearchPolicy {
        source: SearchSource::PubMed,
        display_name: "PubMed",
        allowed_hosts: &["pubmed.ncbi.nlm.nih.gov"],
        min_interval: Duration::from_secs(2),
        jitter: Duration::from_millis(500),
        base_backoff: Duration::from_secs(30),
        max_backoff: Duration::from_secs(30 * 60),
        challenge_backoff: Duration::from_secs(5 * 60),
        max_challenge_backoff: Duration::from_secs(2 * 60 * 60),
    },
    SearchPolicy {
        source: SearchSource::CrossRef,
        display_name: "Crossref",
        allowed_hosts: &["search.crossref.org"],
        min_interval: Duration::from_secs(3),
        jitter: Duration::from_millis(750),
        base_backoff: Duration::from_secs(45),
        max_backoff: Duration::from_secs(45 * 60),
        challenge_backoff: Duration::from_secs(10 * 60),
        max_challenge_backoff: Duration::from_secs(4 * 60 * 60),
    },
    SearchPolicy {
        source: SearchSource::Nature,
        display_name: "Nature",
        allowed_hosts: &["www.nature.com", "nature.com"],
        min_interval: Duration::from_secs(5),
        jitter: Duration::from_secs(1),
        base_backoff: Duration::from_secs(120),
        max_backoff: Duration::from_secs(2 * 60 * 60),
        challenge_backoff: Duration::from_secs(30 * 60),
        max_challenge_backoff: Duration::from_secs(12 * 60 * 60),
    },
];

impl RateLimitPolicy for SearchPolicy {
    fn min_interval(&self) -> Duration {
        self.min_interval
    }

    fn jitter(&self) -> Duration {
        self.jitter
    }

    fn base_backoff(&self) -> Duration {
        self.base_backoff
    }

    fn max_backoff(&self) -> Duration {
        self.max_backoff
    }

    fn challenge_backoff(&self) -> Duration {
        self.challenge_backoff
    }

    fn max_challenge_backoff(&self) -> Duration {
        self.max_challenge_backoff
    }
}

pub fn search_policy(source: SearchSource) -> &'static SearchPolicy {
    SEARCH_POLICIES
        .iter()
        .find(|policy| policy.source == source)
        .expect("every search source has a policy")
}

pub fn validate_search_url(source: SearchSource, url: &Url) -> Result<(), BrowserError> {
    let policy = search_policy(source);
    validate_allowed_url(policy.display_name, policy.allowed_hosts, url)
}

pub fn search_source_for_url(url: &Url) -> Option<SearchSource> {
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    SEARCH_POLICIES
        .iter()
        .find(|policy| {
            let host_matches = policy
                .allowed_hosts
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&host));
            if !host_matches {
                return false;
            }
            match policy.source {
                SearchSource::Nature => is_nature_search_path(url.path()),
                SearchSource::PubMed | SearchSource::CrossRef => true,
            }
        })
        .map(|policy| policy.source)
}

fn is_nature_search_path(path: &str) -> bool {
    path == "/search" || path.starts_with("/search/")
}

pub fn build_search_url(
    source: SearchSource,
    query: &str,
    limit: usize,
) -> Result<Url, BrowserError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(BrowserError::InvalidConfig("搜索关键词不能为空".to_owned()));
    }
    let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
    let mut url = match source {
        SearchSource::PubMed => {
            let size = if limit <= 10 { "10" } else { "20" };
            let mut url = Url::parse("https://pubmed.ncbi.nlm.nih.gov/")?;
            url.query_pairs_mut()
                .append_pair("term", query)
                .append_pair("size", size);
            url
        }
        SearchSource::CrossRef => {
            let mut url = Url::parse("https://search.crossref.org/search/works")?;
            url.query_pairs_mut()
                .append_pair("q", query)
                .append_pair("from_ui", "yes");
            url
        }
        SearchSource::Nature => {
            let mut url = Url::parse("https://www.nature.com/search")?;
            url.query_pairs_mut()
                .append_pair("q", query)
                .append_pair("order", "relevance");
            url
        }
    };
    url.set_fragment(None);
    validate_search_url(source, &url)?;
    Ok(url)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchResultItem {
    pub title: String,
    pub authors: Vec<String>,
    pub journal: Option<String>,
    pub year: Option<String>,
    pub doi: Option<String>,
    pub pmid: Option<String>,
    pub url: Option<String>,
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchExtraction {
    pub total_items: Option<u64>,
    pub results: Vec<SearchResultItem>,
    #[serde(skip)]
    pub recognized: bool,
}

pub fn extract_search_page(
    source: SearchSource,
    final_url: &str,
    html: &str,
    limit: usize,
) -> Result<SearchExtraction, BrowserError> {
    let document_url = Url::parse(final_url)?;
    validate_search_url(source, &document_url)?;
    let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
    let extraction = match source {
        SearchSource::PubMed => extract_pubmed(html, &document_url, limit),
        SearchSource::CrossRef => extract_crossref(html, &document_url, limit),
        SearchSource::Nature => extract_nature(html, &document_url, limit),
    };
    Ok(dedupe_results(extraction))
}

fn extract_pubmed(html: &str, document_url: &Url, limit: usize) -> SearchExtraction {
    let blocks = find_elements(html, "article", "full-docsum");
    let recognized = !blocks.is_empty()
        || find_ascii_ci(html, "results-amount").is_some()
        || find_ascii_ci(html, "no results were found").is_some();
    let results = blocks
        .into_iter()
        .filter_map(|block| parse_pubmed_item(block.inner, document_url))
        .take(limit)
        .collect();
    SearchExtraction {
        total_items: extract_pubmed_total(html),
        results,
        recognized,
    }
}

fn parse_pubmed_item(block: &str, document_url: &Url) -> Option<SearchResultItem> {
    let title_element = find_element(block, "a", "docsum-title")?;
    let title = clean_text(title_element.inner);
    if title.is_empty() {
        return None;
    }
    let href = title_element
        .attrs
        .get("href")
        .map(|value| decode_html_entities(value));
    let url = href
        .as_deref()
        .and_then(|href| document_url.join(href).ok())
        .map(|url| url.to_string());
    let pmid = title_element
        .attrs
        .get("data-article-id")
        .map(|value| clean_text(value))
        .filter(|value| !value.is_empty())
        .or_else(|| element_text(block, "span", "docsum-pmid"));
    let authors = element_text(block, "span", "full-authors")
        .or_else(|| element_text(block, "span", "short-authors"))
        .map(|value| split_pubmed_authors(&value))
        .unwrap_or_default();
    let citation = element_text(block, "span", "full-journal-citation")
        .or_else(|| element_text(block, "span", "short-journal-citation"));
    let doi = citation
        .as_deref()
        .and_then(extract_doi_from_text)
        .or_else(|| first_doi_link(block, document_url));
    let year = citation.as_deref().and_then(extract_year);
    let journal = citation
        .as_deref()
        .and_then(|value| journal_before_year(value));
    let snippet = element_text(block, "div", "docsum-snippet")
        .or_else(|| element_text(block, "div", "full-view-snippet"))
        .map(|value| truncate_chars(&value, 1200));
    Some(SearchResultItem {
        title,
        authors,
        journal,
        year,
        doi,
        pmid,
        url,
        snippet,
    })
}

fn extract_pubmed_total(html: &str) -> Option<u64> {
    if let Some(start) = find_ascii_ci(html, "data-results-amount=\"") {
        let rest = &html[start + "data-results-amount=\"".len()..];
        let end = rest.find('"').unwrap_or(rest.len());
        if let Some(total) = parse_compact_u64(&rest[..end]) {
            return Some(total);
        }
    }
    element_text(html, "div", "results-amount").and_then(|text| parse_first_u64(&text))
}

fn extract_crossref(html: &str, document_url: &Url, limit: usize) -> SearchExtraction {
    let blocks = find_elements(html, "td", "item-data");
    let recognized = !blocks.is_empty()
        || find_ascii_ci(html, "list-info").is_some()
        || find_ascii_ci(html, "search-form").is_some();
    let results = blocks
        .into_iter()
        .filter_map(|block| parse_crossref_item(block.inner, document_url))
        .take(limit)
        .collect();
    SearchExtraction {
        total_items: extract_crossref_total(html),
        results,
        recognized,
    }
}

fn parse_crossref_item(block: &str, document_url: &Url) -> Option<SearchResultItem> {
    let title = element_text(block, "p", "lead")?;
    let authors = element_text(block, "p", "expand")
        .map(|value| {
            strip_authors_prefix(&value)
                .split('|')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let extra = element_text(block, "p", "extra").unwrap_or_default();
    let year = extract_year(&extra);
    let journal = crossref_journal(&extra);
    let doi = first_doi_link(block, document_url);
    let url = doi.as_ref().map(|doi| format!("https://doi.org/{doi}"));
    Some(SearchResultItem {
        title,
        authors,
        journal,
        year,
        doi,
        pmid: None,
        url,
        snippet: None,
    })
}

fn strip_authors_prefix(value: &str) -> &str {
    let trimmed = value.trim();
    if find_ascii_ci(trimmed, "authors:") == Some(0) {
        trimmed[8..].trim()
    } else if find_ascii_ci(trimmed, "author:") == Some(0) {
        trimmed[7..].trim()
    } else {
        trimmed
    }
}

fn crossref_journal(extra: &str) -> Option<String> {
    let index = find_ascii_ci(extra, " in ")?;
    let journal = extra[index + 4..].trim();
    (!journal.is_empty()).then(|| journal.to_owned())
}

fn extract_crossref_total(html: &str) -> Option<u64> {
    let text = element_text(html, "h6", "number")?;
    let index = find_ascii_ci(&text, " of ")?;
    parse_first_u64(&text[index + 4..])
}

fn extract_nature(html: &str, document_url: &Url, limit: usize) -> SearchExtraction {
    let blocks = find_elements(html, "article", "c-card");
    let recognized = !blocks.is_empty()
        || find_ascii_ci(html, "search-article-list").is_some()
        || find_ascii_ci(html, "results-data").is_some();
    let results = blocks
        .into_iter()
        .filter_map(|block| parse_nature_item(block.inner, document_url))
        .take(limit)
        .collect();
    SearchExtraction {
        total_items: extract_nature_total(html),
        results,
        recognized,
    }
}

fn parse_nature_item(block: &str, document_url: &Url) -> Option<SearchResultItem> {
    let title_element = find_element(block, "a", "c-card__link")?;
    let title = clean_text(title_element.inner);
    if title.is_empty() {
        return None;
    }
    let href = title_element
        .attrs
        .get("href")
        .map(|value| decode_html_entities(value));
    let url = href
        .as_deref()
        .and_then(|href| document_url.join(href.trim()).ok());
    let authors = find_tags_with_attr(block, "ul", "data-test", "author-list")
        .into_iter()
        .next()
        .map(|list| nature_author_names(list.inner))
        .unwrap_or_default();
    let journal = element_text_by_attr(block, "div", "data-test", "journal-title-and-link")
        .or_else(|| element_text(block, "div", "c-meta__item"));
    let year = find_tags_with_attr(block, "time", "itemprop", "datePublished")
        .into_iter()
        .next()
        .and_then(|time| {
            time.attrs
                .get("datetime")
                .and_then(|value| extract_year(value))
                .or_else(|| extract_year(&clean_text(time.inner)))
        });
    let doi = url
        .as_ref()
        .and_then(nature_doi_from_url)
        .or_else(|| first_doi_link(block, document_url));
    let snippet = element_text(block, "div", "c-card__summary")
        .or_else(|| element_text_by_attr(block, "div", "data-test", "article-description"))
        .map(|value| truncate_chars(&value, 1200));
    Some(SearchResultItem {
        title,
        authors,
        journal,
        year,
        doi,
        pmid: None,
        url: url.map(|value| value.to_string()),
        snippet,
    })
}

fn nature_author_names(html: &str) -> Vec<String> {
    let names = find_tags_with_attr(html, "span", "itemprop", "name")
        .into_iter()
        .map(|element| clean_text(element.inner))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    if !names.is_empty() {
        return names;
    }
    find_tags_with_attr(html, "li", "itemprop", "creator")
        .into_iter()
        .map(|element| clean_text(element.inner))
        .filter(|name| !name.is_empty())
        .collect()
}

fn nature_doi_from_url(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    if !matches!(host.as_str(), "www.nature.com" | "nature.com") {
        return None;
    }
    let slug = url.path().trim_matches('/').strip_prefix("articles/")?;
    if slug.is_empty() || slug.contains('/') {
        return None;
    }
    Some(format!("10.1038/{slug}"))
}

fn extract_nature_total(html: &str) -> Option<u64> {
    let element = find_tags_with_attr(html, "span", "data-test", "results-data")
        .into_iter()
        .next()?;
    let text = clean_text(element.inner);
    if let Some(index) = find_ascii_ci(&text, " of ") {
        return parse_first_u64(&text[index + 4..]);
    }
    parse_first_u64(&text)
}

fn extract_doi_from_text(text: &str) -> Option<String> {
    for marker in ["doi:", "doi.org/"] {
        if let Some(index) = find_ascii_ci(text, marker) {
            let rest = text[index + marker.len()..].trim_start();
            let token = rest.split_whitespace().next().unwrap_or_default();
            if let Some(doi) = normalize_doi_token(token) {
                return Some(doi);
            }
        }
    }
    None
}

fn first_doi_link(html: &str, document_url: &Url) -> Option<String> {
    for element in find_tags(html, "a", None) {
        let Some(href) = element.attrs.get("href") else {
            continue;
        };
        let href = decode_html_entities(href);
        let href = href.trim();
        if href.is_empty() || href.to_ascii_lowercase().starts_with("javascript:") {
            continue;
        }
        let Ok(url) = document_url.join(href) else {
            continue;
        };
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        if !matches!(host.as_str(), "doi.org" | "dx.doi.org") {
            continue;
        }
        if let Some(doi) = normalize_doi_token(url.path().trim_start_matches('/')) {
            return Some(doi);
        }
    }
    None
}

fn normalize_doi_token(raw: &str) -> Option<String> {
    let mut value = raw.trim();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ] {
        if value
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        {
            value = value[prefix.len()..].trim_start();
            break;
        }
    }
    while value.ends_with(['.', ',', ';', ')', ']']) {
        value = &value[..value.len() - 1];
    }
    value.starts_with("10.").then(|| value.to_owned())
}

fn split_pubmed_authors(value: &str) -> Vec<String> {
    let value = value.trim().trim_end_matches('.');
    value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn extract_year(text: &str) -> Option<String> {
    find_year_start(text).map(|index| text[index..index + 4].to_owned())
}

fn journal_before_year(citation: &str) -> Option<String> {
    let year_start = find_year_start(citation)?;
    let prefix = citation[..year_start].trim();
    let prefix = prefix.trim_end_matches(|ch: char| {
        ch.is_whitespace() || matches!(ch, '.' | ',' | ';' | ':' | '-')
    });
    (!prefix.is_empty()).then(|| prefix.to_owned())
}

fn find_year_start(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.len() < 4 {
        return None;
    }
    for index in 0..=bytes.len() - 4 {
        if index > 0 && bytes[index - 1].is_ascii_digit() {
            continue;
        }
        if index + 4 < bytes.len() && bytes[index + 4].is_ascii_digit() {
            continue;
        }
        if !bytes[index..index + 4].iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Some(year) = std::str::from_utf8(&bytes[index..index + 4])
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            && (1800..=2200).contains(&year)
        {
            return Some(index);
        }
    }
    None
}

fn parse_compact_u64(value: &str) -> Option<u64> {
    let digits = value
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == ',')
        .collect::<String>();
    if digits.is_empty() {
        return None;
    }
    digits.replace(',', "").parse().ok()
}

fn parse_first_u64(value: &str) -> Option<u64> {
    let start = value.find(|ch: char| ch.is_ascii_digit())?;
    let rest = &value[start..];
    let end = rest
        .find(|ch: char| !ch.is_ascii_digit() && ch != ',')
        .unwrap_or(rest.len());
    parse_compact_u64(&rest[..end])
}

fn dedupe_results(mut extraction: SearchExtraction) -> SearchExtraction {
    let mut seen = HashSet::new();
    extraction.results.retain(|item| {
        let key = item
            .doi
            .as_deref()
            .map(|doi| format!("doi:{}", doi.to_ascii_lowercase()))
            .or_else(|| item.pmid.as_deref().map(|pmid| format!("pmid:{pmid}")))
            .unwrap_or_else(|| format!("title:{}", item.title.to_ascii_lowercase()));
        seen.insert(key)
    });
    extraction
}

fn truncate_chars(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut result = value
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    result.push('…');
    result
}

#[derive(Clone, Debug)]
struct ElementSlice<'a> {
    attrs: BTreeMap<String, String>,
    inner: &'a str,
}

fn find_element<'a>(html: &'a str, tag: &str, class: &str) -> Option<ElementSlice<'a>> {
    find_tags(html, tag, Some(class)).into_iter().next()
}

fn find_elements<'a>(html: &'a str, tag: &str, class: &str) -> Vec<ElementSlice<'a>> {
    find_tags(html, tag, Some(class))
}

fn element_text(html: &str, tag: &str, class: &str) -> Option<String> {
    find_element(html, tag, class)
        .map(|element| clean_text(element.inner))
        .filter(|text| !text.is_empty())
}

fn element_text_by_attr(html: &str, tag: &str, attr: &str, value: &str) -> Option<String> {
    find_tags_with_attr(html, tag, attr, value)
        .into_iter()
        .next()
        .map(|element| clean_text(element.inner))
        .filter(|text| !text.is_empty())
}

fn find_tags<'a>(html: &'a str, tag: &str, class: Option<&str>) -> Vec<ElementSlice<'a>> {
    find_tags_filtered(html, tag, class, None)
}

fn find_tags_with_attr<'a>(
    html: &'a str,
    tag: &str,
    attr: &str,
    value: &str,
) -> Vec<ElementSlice<'a>> {
    find_tags_filtered(html, tag, None, Some((attr, value)))
}

fn find_tags_filtered<'a>(
    html: &'a str,
    tag: &str,
    class: Option<&str>,
    attr_filter: Option<(&str, &str)>,
) -> Vec<ElementSlice<'a>> {
    let mut elements = Vec::new();
    let mut cursor = 0usize;
    while let Some(parsed) = next_tag(html, cursor) {
        if matches!(parsed.name.as_str(), "script" | "style") && !parsed.closing {
            cursor = skip_raw_text(html, parsed.end, &parsed.name);
            continue;
        }
        cursor = parsed.end;
        if parsed.closing || !parsed.name.eq_ignore_ascii_case(tag) {
            continue;
        }
        if let Some(required) = class
            && !has_class(&parsed.attrs, required)
        {
            continue;
        }
        if let Some((attr, expected)) = attr_filter
            && !parsed
                .attrs
                .get(attr)
                .is_some_and(|actual| actual.trim().eq_ignore_ascii_case(expected))
        {
            continue;
        }
        let Some(close_start) = find_matching_close(html, parsed.end, tag) else {
            break;
        };
        elements.push(ElementSlice {
            attrs: parsed.attrs,
            inner: &html[parsed.end..close_start],
        });
        cursor = after_closing_tag(html, close_start);
    }
    elements
}

fn has_class(attrs: &BTreeMap<String, String>, required: &str) -> bool {
    attrs.get("class").is_some_and(|classes| {
        classes
            .split_whitespace()
            .any(|class| class.eq_ignore_ascii_case(required))
    })
}

struct ParsedTag {
    name: String,
    attrs: BTreeMap<String, String>,
    closing: bool,
    self_closing: bool,
    start: usize,
    end: usize,
}

fn next_tag(html: &str, mut cursor: usize) -> Option<ParsedTag> {
    while cursor < html.len() {
        let relative = html[cursor..].find('<')?;
        let start = cursor + relative;
        if html[start..].starts_with("<!--") {
            cursor = html[start + 4..]
                .find("-->")
                .map(|end| start + 4 + end + 3)
                .unwrap_or(html.len());
            continue;
        }
        if html[start..].starts_with("<!") || html[start..].starts_with("<?") {
            cursor = html[start..]
                .find('>')
                .map(|end| start + end + 1)
                .unwrap_or(html.len());
            continue;
        }
        let end = find_tag_end(html, start + 1)?;
        let mut inner = &html[start + 1..end];
        let closing = inner.trim_start().starts_with('/');
        if closing {
            inner = inner.trim_start().trim_start_matches('/').trim_start();
        }
        let name_len = inner
            .bytes()
            .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
            .unwrap_or(inner.len());
        if name_len == 0 {
            cursor = end + 1;
            continue;
        }
        let name = inner[..name_len].to_ascii_lowercase();
        let self_closing = inner.trim_end().ends_with('/');
        let attrs = if closing {
            BTreeMap::new()
        } else {
            parse_attributes(&inner[name_len..])
        };
        return Some(ParsedTag {
            name,
            attrs,
            closing,
            self_closing,
            start,
            end: end + 1,
        });
    }
    None
}

fn find_matching_close(html: &str, content_start: usize, tag: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut cursor = content_start;
    while let Some(parsed) = next_tag(html, cursor) {
        cursor = parsed.end;
        if matches!(parsed.name.as_str(), "script" | "style") && !parsed.closing {
            cursor = skip_raw_text(html, parsed.end, &parsed.name);
            continue;
        }
        if !parsed.name.eq_ignore_ascii_case(tag) {
            continue;
        }
        if parsed.closing {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(parsed.start);
            }
        } else if !parsed.self_closing {
            depth = depth.saturating_add(1);
        }
    }
    None
}

fn skip_raw_text(html: &str, content_start: usize, tag: &str) -> usize {
    let closing = format!("</{}", tag);
    find_ascii_ci(&html[content_start..], &closing)
        .map(|relative| after_closing_tag(html, content_start + relative))
        .unwrap_or(html.len())
}

fn after_closing_tag(html: &str, closing_start: usize) -> usize {
    html[closing_start..]
        .find('>')
        .map(|end| closing_start + end + 1)
        .unwrap_or(html.len())
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}
