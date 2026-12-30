use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::{
    config::CollectorConfig,
    models::CollectedPaper,
    normalize::{
        auto_tags, dedup_keys, make_paper_id, normalize_doi, parse_date, require_abstract,
    },
    text::{clean_text, html_to_text},
};

mod arxiv;
mod biorxiv;
mod browser;
mod europepmc;
mod openalex;
mod pubmed;

pub use arxiv::ArxivProvider;
pub use biorxiv::BioRxivProvider;
pub use browser::BrowserProvider;
pub use europepmc::EuropePmcProvider;
pub use openalex::OpenAlexProvider;
pub use pubmed::{PubMedProvider, parse_pubmed_date_parts};

pub const MAX_SINGLE_QUERY_URL: usize = 1100;
pub const DEFAULT_FALLBACK_TAG: &str = "基因组分析";

pub(crate) fn is_known_paper(known_keys: &BTreeSet<String>, doi: &str, title: &str) -> bool {
    !known_keys.is_empty()
        && dedup_keys(doi, title)
            .iter()
            .any(|key| known_keys.contains(key))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectRequest {
    pub since: String,
    pub until: String,
    pub limit: usize,
    pub collected_date: String,
}

pub struct CandidateInput {
    pub title: String,
    pub doi: String,
    pub journal: String,
    pub published: String,
    pub abstract_text: String,
    pub source_id: String,
    pub source_url: String,
    pub authors: Vec<String>,
    pub issn: String,
    pub keywords: Vec<String>,
    pub extra: Value,
}

pub fn resolve_journal(config: &CollectorConfig, journal: &str, issns: &[String]) -> String {
    let cleaned = html_to_text(journal);
    if !cleaned.is_empty() && config.tracked_journals().contains_key(&cleaned) {
        return cleaned;
    }
    if let Some(name) = config.journal_from_issn(issns) {
        return name;
    }
    cleaned
}

pub fn build_candidate(
    config: &CollectorConfig,
    source: &str,
    input: CandidateInput,
    collected_date: &str,
) -> Option<CollectedPaper> {
    build_candidate_inner(config, source, input, collected_date, None, false)
}

pub(crate) fn build_preprint_candidate(
    config: &CollectorConfig,
    source: &str,
    input: CandidateInput,
    collected_date: &str,
    journal_group: &str,
) -> Option<CollectedPaper> {
    build_candidate_inner(
        config,
        source,
        input,
        collected_date,
        Some(journal_group),
        false,
    )
}

pub fn build_supplemental_candidate(
    config: &CollectorConfig,
    source: &str,
    input: CandidateInput,
    collected_date: &str,
) -> Option<CollectedPaper> {
    build_candidate_inner(config, source, input, collected_date, None, true)
}

fn build_candidate_inner(
    config: &CollectorConfig,
    source: &str,
    input: CandidateInput,
    collected_date: &str,
    forced_group: Option<&str>,
    allow_missing_abstract: bool,
) -> Option<CollectedPaper> {
    let title = html_to_text(&input.title);
    let doi = normalize_doi(&input.doi);
    let journal = html_to_text(&input.journal);
    let published = parse_date(&input.published);
    let abstract_text = if allow_missing_abstract {
        html_to_text(&input.abstract_text)
    } else {
        require_abstract(&input.abstract_text, config.min_abstract_chars)
    };
    let group = match forced_group {
        Some(group) => group.to_owned(),
        None => config.tracked_journals().get(&journal).copied()?.to_owned(),
    };
    if title.is_empty() || doi.is_empty() || published.is_empty() {
        return None;
    }
    if abstract_text.is_empty() && !allow_missing_abstract {
        return None;
    }
    let mut tags = auto_tags(
        &format!("{title} {abstract_text}"),
        &config.tag_rules,
        8,
        DEFAULT_FALLBACK_TAG,
    );
    for keyword in input.keywords {
        let cleaned = html_to_text(&keyword);
        if !cleaned.is_empty() && !tags.contains(&cleaned) {
            tags.push(cleaned);
        }
    }
    tags.truncate(8);
    let authors = input
        .authors
        .into_iter()
        .map(|author| html_to_text(&author))
        .filter(|author| !author.is_empty())
        .collect();
    Some(CollectedPaper {
        id: make_paper_id(&doi, &title, source, &input.source_id),
        title,
        doi,
        journal,
        journal_group: group,
        published,
        abstract_text,
        tags,
        collected_date: collected_date.to_owned(),
        source: source.to_owned(),
        source_id: clean_text(&input.source_id),
        source_url: input.source_url,
        short_title: String::new(),
        authors,
        issn: clean_text(&input.issn),
        links: Vec::new(),
        extra: clean_extra_value(input.extra),
    })
}

fn clean_extra_value(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(html_to_text(&text)),
        Value::Array(values) => Value::Array(values.into_iter().map(clean_extra_value).collect()),
        Value::Object(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, clean_extra_value(value)))
                .collect(),
        ),
        other => other,
    }
}

pub fn extra_object(entries: &[(&str, Value)]) -> Value {
    let mut object = Map::new();
    for (key, value) in entries {
        let keep = match value {
            Value::Null => false,
            Value::String(text) => !text.trim().is_empty(),
            _ => true,
        };
        if keep {
            object.insert((*key).to_owned(), value.clone());
        }
    }
    Value::Object(object)
}

pub(crate) fn push_unique_issn(values: &mut Vec<String>, raw: &str) {
    let cleaned = clean_text(raw);
    if !cleaned.is_empty() && !values.contains(&cleaned) {
        values.push(cleaned);
    }
}
