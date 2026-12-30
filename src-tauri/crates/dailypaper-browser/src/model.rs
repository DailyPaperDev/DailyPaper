use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::BrowserError;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageMode {
    Article,
    List,
    Journal,
}

impl PageMode {
    pub fn parse(value: &str) -> Result<Self, BrowserError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "article" => Ok(Self::Article),
            "list" => Ok(Self::List),
            "journal" => Ok(Self::Journal),
            _ => Err(BrowserError::InvalidMode(value.to_owned())),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Article => "article",
            Self::List => "list",
            Self::Journal => "journal",
        }
    }

    pub fn default_cache_ttl_secs(self) -> u64 {
        match self {
            Self::Article => 12 * 60 * 60,
            Self::List => 15 * 60,
            Self::Journal => 6 * 60 * 60,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArticleMetadata {
    pub source_id: Option<String>,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub abstract_text: Option<String>,
    pub doi: Option<String>,
    pub journal: Option<String>,
    pub issn: Option<String>,
    pub publisher: Option<String>,
    pub published_at: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub language: Option<String>,
    pub article_type: Option<String>,
    pub keywords: Vec<String>,
    pub url: Option<String>,
    pub pdf_url: Option<String>,
}

impl ArticleMetadata {
    pub fn is_meaningful(&self) -> bool {
        self.title.is_some() || self.doi.is_some() || !self.authors.is_empty()
    }

    pub fn merge_missing_from(&mut self, other: &Self) {
        if self.source_id.is_none() {
            self.source_id = other.source_id.clone();
        }
        if self.title.is_none() {
            self.title = other.title.clone();
        }
        if self.authors.is_empty() {
            self.authors = other.authors.clone();
        }
        if self.abstract_text.is_none() {
            self.abstract_text = other.abstract_text.clone();
        }
        if self.doi.is_none() {
            self.doi = other.doi.clone();
        }
        if self.journal.is_none() {
            self.journal = other.journal.clone();
        }
        if self.issn.is_none() {
            self.issn = other.issn.clone();
        }
        if self.publisher.is_none() {
            self.publisher = other.publisher.clone();
        }
        if self.published_at.is_none() {
            self.published_at = other.published_at.clone();
        }
        if self.volume.is_none() {
            self.volume = other.volume.clone();
        }
        if self.issue.is_none() {
            self.issue = other.issue.clone();
        }
        if self.pages.is_none() {
            self.pages = other.pages.clone();
        }
        if self.language.is_none() {
            self.language = other.language.clone();
        }
        if self.article_type.is_none() {
            self.article_type = other.article_type.clone();
        }
        if self.keywords.is_empty() {
            self.keywords = other.keywords.clone();
        }
        if self.url.is_none() {
            self.url = other.url.clone();
        }
        if self.pdf_url.is_none() {
            self.pdf_url = other.pdf_url.clone();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JournalMetadata {
    pub name: Option<String>,
    pub issn: Option<String>,
    pub publisher: Option<String>,
    pub url: Option<String>,
}

impl JournalMetadata {
    pub fn merge_missing_from(&mut self, other: &Self) {
        if self.name.is_none() {
            self.name = other.name.clone();
        }
        if self.issn.is_none() {
            self.issn = other.issn.clone();
        }
        if self.publisher.is_none() {
            self.publisher = other.publisher.clone();
        }
        if self.url.is_none() {
            self.url = other.url.clone();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArticleLink {
    pub url: String,
    pub title: Option<String>,
    pub doi: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageExtraction {
    pub title: Option<String>,
    pub canonical_url: Option<String>,
    pub language: Option<String>,
    pub journal: Option<JournalMetadata>,
    pub article: Option<ArticleMetadata>,
    pub articles: Vec<ArticleMetadata>,
    pub links: Vec<ArticleLink>,
    pub next_page_url: Option<String>,
    pub total_items: Option<u64>,
}

impl PageExtraction {
    pub fn has_content_for(&self, mode: PageMode) -> bool {
        match mode {
            PageMode::Article => self
                .article
                .as_ref()
                .is_some_and(ArticleMetadata::is_meaningful),
            PageMode::List => !self.articles.is_empty() || !self.links.is_empty(),
            PageMode::Journal => self
                .journal
                .as_ref()
                .is_some_and(|journal| journal.name.is_some() || journal.issn.is_some()),
        }
    }

    pub fn merge_list_page(&mut self, page: &Self) -> bool {
        if self.title.is_none() {
            self.title = page.title.clone();
        }
        if self.canonical_url.is_none() {
            self.canonical_url = page.canonical_url.clone();
        }
        if self.language.is_none() {
            self.language = page.language.clone();
        }
        if let Some(page_journal) = page.journal.as_ref() {
            if let Some(journal) = self.journal.as_mut() {
                journal.merge_missing_from(page_journal);
            } else {
                self.journal = Some(page_journal.clone());
            }
        }
        if self.total_items.is_none() {
            self.total_items = page.total_items;
        }

        let mut article_indexes = self
            .articles
            .iter()
            .enumerate()
            .filter_map(|(index, article)| article_identity(article).map(|key| (key, index)))
            .collect::<std::collections::HashMap<_, _>>();
        let mut added = false;
        for article in &page.articles {
            let Some(key) = article_identity(article) else {
                continue;
            };
            if let Some(index) = article_indexes.get(&key).copied() {
                let existing = &mut self.articles[index];
                let before = existing.clone();
                existing.merge_missing_from(article);
                if *existing != before {
                    added = true;
                }
            } else {
                article_indexes.insert(key, self.articles.len());
                self.articles.push(article.clone());
                added = true;
            }
        }

        let mut link_urls = self
            .links
            .iter()
            .map(|link| link.url.to_ascii_lowercase())
            .collect::<HashSet<_>>();
        for link in &page.links {
            if link_urls.insert(link.url.to_ascii_lowercase()) {
                self.links.push(link.clone());
                added = true;
            }
        }

        self.next_page_url = page.next_page_url.clone();
        added
    }
}

fn article_identity(article: &ArticleMetadata) -> Option<String> {
    article
        .doi
        .as_deref()
        .or(article.url.as_deref())
        .or(article.title.as_deref())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}
