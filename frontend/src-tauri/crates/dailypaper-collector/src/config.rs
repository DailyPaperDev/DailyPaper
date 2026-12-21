use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::models::TagRule;

const DEFAULT_EUROPEPMC_URL: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/search";
const DEFAULT_PUBMED_URL: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils";
const DEFAULT_USER_AGENT: &str = "DailyPaper-collector";

fn default_timeout_seconds() -> u64 {
    15
}

fn default_retries() -> u32 {
    2
}

fn default_backoff_seconds() -> f64 {
    0.5
}

fn default_rate_limit_seconds() -> f64 {
    0.5
}

fn default_max_per_source() -> usize {
    25
}

fn default_window_days() -> u32 {
    7
}

fn default_min_abstract_chars() -> usize {
    80
}

fn default_user_agent() -> String {
    DEFAULT_USER_AGENT.to_owned()
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(pub String);

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct JournalGroups {
    #[serde(default)]
    pub core: Vec<String>,
    #[serde(default)]
    pub extended: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub base_url: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectorConfig {
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub journals: JournalGroups,
    #[serde(default)]
    pub journal_issns: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub tag_rules: Vec<TagRule>,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceConfig>,
    #[serde(default = "default_timeout_seconds")]
    pub timeout_seconds: u64,
    #[serde(default = "default_retries")]
    pub retries: u32,
    #[serde(default = "default_backoff_seconds")]
    pub backoff_seconds: f64,
    #[serde(default = "default_rate_limit_seconds")]
    pub rate_limit_seconds: f64,
    #[serde(default = "default_max_per_source")]
    pub max_per_source: usize,
    #[serde(default = "default_window_days")]
    pub window_days: u32,
    #[serde(default = "default_min_abstract_chars")]
    pub min_abstract_chars: usize,
    #[serde(default)]
    pub contact_email: String,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl CollectorConfig {
    pub fn from_json_str(text: &str) -> Result<Self, ConfigError> {
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|_| ConfigError("collector 配置必须是合法 JSON".to_owned()))?;
        if !value.is_object() {
            return Err(ConfigError("collector 配置必须是 JSON 对象".to_owned()));
        }
        let mut config: Self = serde_json::from_value(value)
            .map_err(|_| ConfigError("collector 配置字段格式无效".to_owned()))?;
        config.normalize();
        if config.keywords.is_empty() {
            return Err(ConfigError(
                "collector 配置需要至少包含一个非空 keywords 检索词".to_owned(),
            ));
        }
        if config.sources.is_empty() {
            return Err(ConfigError(
                "collector.sources 至少需要配置一个来源".to_owned(),
            ));
        }
        Ok(config)
    }

    fn normalize(&mut self) {
        self.keywords = normalize_list(std::mem::take(&mut self.keywords));
        self.journals.core = normalize_list(std::mem::take(&mut self.journals.core));
        self.journals.extended = normalize_list(std::mem::take(&mut self.journals.extended));
        for issns in self.journal_issns.values_mut() {
            *issns = normalize_list(std::mem::take(issns));
        }
        self.journal_issns
            .retain(|name, issns| !name.trim().is_empty() && !issns.is_empty());
        for rule in &mut self.tag_rules {
            rule.tag = rule.tag.trim().to_owned();
            rule.keywords = normalize_list(std::mem::take(&mut rule.keywords));
        }
        self.tag_rules.retain(|rule| !rule.tag.is_empty());
        self.contact_email = self.contact_email.trim().to_owned();
        self.user_agent = self.user_agent.trim().to_owned();
        if self.user_agent.is_empty() {
            self.user_agent = DEFAULT_USER_AGENT.to_owned();
        }
        self.timeout_seconds = self.timeout_seconds.max(1);
        self.max_per_source = self.max_per_source.max(1);
        self.window_days = self.window_days.max(1);
        self.min_abstract_chars = self.min_abstract_chars.max(1);
        self.backoff_seconds = self.backoff_seconds.max(0.0);
        self.rate_limit_seconds = self.rate_limit_seconds.max(0.0);
    }

    pub fn all_journals(&self) -> Vec<String> {
        self.journals
            .core
            .iter()
            .chain(self.journals.extended.iter())
            .cloned()
            .collect()
    }

    pub fn tracked_journals(&self) -> BTreeMap<String, &'static str> {
        let mut mapping = BTreeMap::new();
        for name in &self.journals.core {
            mapping.insert(name.clone(), "core");
        }
        for name in &self.journals.extended {
            mapping.insert(name.clone(), "extended");
        }
        mapping
    }

    pub fn with_journals(&self, selection: Option<&[String]>) -> Self {
        let Some(selection) = selection else {
            return self.clone();
        };
        let picked: BTreeSet<&str> = selection.iter().map(String::as_str).collect();
        let mut clone = self.clone();
        clone.journals.core = clone
            .journals
            .core
            .into_iter()
            .filter(|name| picked.contains(name.as_str()))
            .collect();
        clone.journals.extended = clone
            .journals
            .extended
            .into_iter()
            .filter(|name| picked.contains(name.as_str()))
            .collect();
        clone
    }

    pub fn issn_query(&self) -> String {
        let mut seen = BTreeSet::new();
        let mut issns = Vec::new();
        for journal in self.all_journals() {
            if let Some(values) = self.journal_issns.get(&journal) {
                for issn in values {
                    if seen.insert(issn.clone()) {
                        issns.push(issn.clone());
                    }
                }
            }
        }
        issns
            .into_iter()
            .map(|issn| format!("\"{issn}\""))
            .collect::<Vec<_>>()
            .join(" OR ")
    }

    pub fn source_enabled(&self, name: &str) -> bool {
        self.sources.get(name).is_some_and(|source| source.enabled)
    }

    pub fn europepmc_base_url(&self) -> &str {
        self.sources
            .get("europepmc")
            .map(|source| source.base_url.trim())
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_EUROPEPMC_URL)
    }

    pub fn pubmed_base_url(&self) -> &str {
        self.sources
            .get("pubmed")
            .map(|source| source.base_url.trim())
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_PUBMED_URL)
            .trim_end_matches('/')
    }

    pub fn journal_from_issn(&self, issns: &[String]) -> Option<String> {
        for (name, configured) in &self.journal_issns {
            if issns
                .iter()
                .any(|issn| configured.iter().any(|value| value == issn))
            {
                return Some(name.clone());
            }
        }
        None
    }
}

fn normalize_list(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect()
}

#[cfg(test)]
mod tests;
