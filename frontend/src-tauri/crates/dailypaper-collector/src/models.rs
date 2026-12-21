use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use dailypaper_storage::PaperSourceRecord;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaperLink {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagRule {
    pub tag: String,
    #[serde(default)]
    pub keywords: Vec<String>,
}

impl Default for TagRule {
    fn default() -> Self {
        Self {
            tag: String::new(),
            keywords: Vec::new(),
        }
    }
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// A normalized candidate ready to be persisted as a `poolOnly` paper row.
///
/// Only verifiable metadata is kept here; `method`/`contribution` are never
/// fabricated by the collector. Per-source metadata is preserved in
/// [`CollectedPaper::to_source_record`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectedPaper {
    pub id: String,
    pub title: String,
    pub doi: String,
    pub journal: String,
    pub journal_group: String,
    pub published: String,
    #[serde(default)]
    pub abstract_text: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub collected_date: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub short_title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub issn: String,
    #[serde(default)]
    pub links: Vec<PaperLink>,
    #[serde(default = "empty_object")]
    pub extra: Value,
}

impl CollectedPaper {
    pub fn to_source_record(&self, fetched_at: impl Into<String>) -> PaperSourceRecord {
        PaperSourceRecord {
            paper_id: self.id.clone(),
            source: self.source.clone(),
            source_id: self.source_id.clone(),
            source_url: self.source_url.clone(),
            published: self.published.clone(),
            journal: self.journal.clone(),
            issn: self.issn.clone(),
            authors: self.authors.clone(),
            keywords: self.tags.clone(),
            extra: self.extra.clone(),
            fetched_at: fetched_at.into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderReport {
    pub source: String,
    #[serde(default)]
    pub requests: u32,
    #[serde(default)]
    pub raw_hits: u32,
    #[serde(default)]
    pub candidates: Vec<CollectedPaper>,
    #[serde(default)]
    pub error: Option<String>,
}

impl ProviderReport {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }

    pub fn as_dict(&self) -> Value {
        json!({
            "source": self.source,
            "ok": self.ok(),
            "requests": self.requests,
            "rawHits": self.raw_hits,
            "newCandidates": self.candidates.len(),
            "error": self.error,
        })
    }
}

#[cfg(test)]
mod tests;
