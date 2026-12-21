use serde_json::{Map, Value};

use crate::{
    config::CollectorConfig,
    models::CollectedPaper,
    normalize::{auto_tags, make_paper_id, normalize_doi, parse_date, require_abstract},
    text::clean_text,
};

mod europepmc;
mod pubmed;

pub use europepmc::EuropePmcProvider;
pub use pubmed::PubMedProvider;

pub const MAX_SINGLE_QUERY_URL: usize = 1100;
pub const DEFAULT_FALLBACK_TAG: &str = "基因组分析";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectRequest {
    pub since: String,
    pub until: String,
    pub limit: usize,
    pub collected_date: String,
}

pub(crate) struct CandidateInput {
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

pub(crate) fn resolve_journal(config: &CollectorConfig, journal: &str, issns: &[String]) -> String {
    let cleaned = clean_text(journal);
    if !cleaned.is_empty() && config.tracked_journals().contains_key(&cleaned) {
        return cleaned;
    }
    if let Some(name) = config.journal_from_issn(issns) {
        return name;
    }
    cleaned
}

pub(crate) fn build_candidate(
    config: &CollectorConfig,
    source: &str,
    input: CandidateInput,
    collected_date: &str,
) -> Option<CollectedPaper> {
    let title = clean_text(&input.title);
    let doi = normalize_doi(&input.doi);
    let journal = clean_text(&input.journal);
    let published = parse_date(&input.published);
    let abstract_text = require_abstract(&input.abstract_text, config.min_abstract_chars);
    let group = config.tracked_journals().get(&journal).copied()?;
    if title.is_empty() || doi.is_empty() || published.is_empty() || abstract_text.is_empty() {
        return None;
    }
    let mut tags = auto_tags(
        &format!("{title} {abstract_text}"),
        &config.tag_rules,
        8,
        DEFAULT_FALLBACK_TAG,
    );
    for keyword in input.keywords {
        let cleaned = clean_text(&keyword);
        if !cleaned.is_empty() && !tags.contains(&cleaned) {
            tags.push(cleaned);
        }
    }
    tags.truncate(8);
    Some(CollectedPaper {
        id: make_paper_id(&doi, &title, source, &input.source_id),
        title,
        doi,
        journal,
        journal_group: group.to_owned(),
        published,
        abstract_text,
        tags,
        collected_date: collected_date.to_owned(),
        source: source.to_owned(),
        source_id: clean_text(&input.source_id),
        source_url: input.source_url,
        short_title: String::new(),
        authors: input.authors,
        issn: clean_text(&input.issn),
        links: Vec::new(),
        extra: input.extra,
    })
}

pub(crate) fn extra_object(entries: &[(&str, Value)]) -> Value {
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

#[cfg(test)]
mod tests;
