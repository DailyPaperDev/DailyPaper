use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiteratureSearchSource {
    PubMed,
    CrossRef,
    Nature,
}

impl LiteratureSearchSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pubmed" | "pmc" => Some(Self::PubMed),
            "crossref" | "cross_ref" => Some(Self::CrossRef),
            "nature" | "nature.com" | "springer_nature" => Some(Self::Nature),
            _ => None,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiteratureSearchRequest {
    Query {
        query: String,
        source: LiteratureSearchSource,
        limit: usize,
    },
    Url {
        url: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LiteratureSearchItem {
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
pub struct LiteratureSearchResponse {
    pub source: String,
    pub final_url: Option<String>,
    pub title: Option<String>,
    pub total: Option<u64>,
    pub results: Vec<LiteratureSearchItem>,
    pub html: Option<String>,
}

pub trait LiteratureSearch: Send + Sync {
    fn search<'a>(
        &'a self,
        request: LiteratureSearchRequest,
    ) -> Pin<Box<dyn Future<Output = Result<LiteratureSearchResponse, String>> + Send + 'a>>;
}
