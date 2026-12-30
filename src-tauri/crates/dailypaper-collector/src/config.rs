use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{
    browser::{DEFAULT_BROWSER_PAGES, MAX_BROWSER_PAGES},
    models::TagRule,
    time::parse_schedule_minutes,
};

const DEFAULT_EUROPEPMC_URL: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/search";
const DEFAULT_PUBMED_URL: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils";
const DEFAULT_BIORXIV_URL: &str = "https://api.biorxiv.org/details/biorxiv";
const DEFAULT_ARXIV_URL: &str = "https://export.arxiv.org/api/query";
const DEFAULT_OPENALEX_URL: &str = "https://api.openalex.org/works";
const DEFAULT_USER_AGENT: &str = "DailyPaper-collector";
pub const MAX_SCHEDULE_TIMES: usize = 12;
pub const DEFAULT_OPENALEX_JOURNALS: [&str; 32] = [
    "Artificial Intelligence in Agriculture",
    "Information Processing in Agriculture",
    "The Plant Phenome Journal",
    "Journal of Field Robotics",
    "Robotics and Autonomous Systems",
    "Robotics",
    "ISPRS Journal of Photogrammetry and Remote Sensing",
    "Physical Review D",
    "Reviews of Modern Physics",
    "New Journal of Physics",
    "Classical and Quantum Gravity",
    "The Astrophysical Journal",
    "Physics Reports",
    "Plasma Physics and Controlled Fusion",
    "Physics of Plasmas",
    "Annals of Mathematics",
    "Journal of the American Mathematical Society",
    "Inventiones Mathematicae",
    "Duke Mathematical Journal",
    "Journal of Differential Geometry",
    "Journal of Algebra",
    "Journal of Number Theory",
    "SIAM Journal on Numerical Analysis",
    "Annals of Probability",
    "Journal of Artificial Intelligence Research",
    "ACM Transactions on Graphics",
    "ACM Computing Surveys",
    "IEEE Transactions on Software Engineering",
    "The Journal of Finance",
    "Review of Financial Studies",
    "Journal of Financial Economics",
    "Management Science",
];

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

fn default_concurrency() -> usize {
    16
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

fn default_browser_max_pages() -> u32 {
    DEFAULT_BROWSER_PAGES
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(pub String);

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectorSchedule {
    pub enabled: bool,
    pub times: Vec<String>,
    pub hour: u32,
}

impl Default for CollectorSchedule {
    fn default() -> Self {
        Self {
            enabled: true,
            times: Vec::new(),
            hour: 6,
        }
    }
}

impl CollectorSchedule {
    fn legacy_times(&self) -> Vec<String> {
        vec![format!("{:02}:00", self.hour.min(23))]
    }

    pub fn resolved(&self) -> Self {
        let times = if self.times.is_empty() {
            self.legacy_times()
        } else {
            normalize_schedule_times(&self.times).unwrap_or_else(|_| self.legacy_times())
        };
        let hour = times
            .first()
            .and_then(|value| parse_schedule_minutes(value))
            .map(|minutes| minutes / 60)
            .unwrap_or(6);
        Self {
            enabled: self.enabled,
            times,
            hour,
        }
    }
}

impl<'de> Deserialize<'de> for CollectorSchedule {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        let Some(object) = value.as_object() else {
            return Ok(Self::default());
        };
        let enabled = object
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let legacy_hour = parse_schedule_hour(object.get("hour"));
        let mut raw_times = Vec::new();
        let mut valid_times = false;
        if let Some(values) = object.get("times").and_then(Value::as_array)
            && !values.is_empty()
        {
            let all_strings = values.iter().all(Value::is_string);
            if all_strings {
                raw_times = values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|value| value.trim().to_owned())
                    .collect();
                valid_times = true;
            }
        }
        let times = if valid_times {
            normalize_schedule_times(&raw_times)
                .unwrap_or_else(|_| vec![format!("{legacy_hour:02}:00")])
        } else {
            vec![format!("{legacy_hour:02}:00")]
        };
        let hour = times
            .first()
            .and_then(|value| parse_schedule_minutes(value))
            .map(|minutes| minutes / 60)
            .unwrap_or(legacy_hour);
        Ok(Self {
            enabled,
            times,
            hour,
        })
    }
}

fn parse_schedule_hour(value: Option<&Value>) -> u32 {
    let Some(value) = value else {
        return 6;
    };
    let parsed = if let Some(number) = value.as_i64() {
        Some(number)
    } else if let Some(number) = value.as_u64() {
        Some(number.min(i64::MAX as u64) as i64)
    } else if let Some(number) = value.as_f64() {
        number.is_finite().then(|| number.trunc() as i64)
    } else if let Some(text) = value.as_str() {
        text.trim().parse::<i64>().ok()
    } else {
        None
    };
    parsed.map(|hour| hour.clamp(0, 23) as u32).unwrap_or(6)
}

pub fn normalize_schedule_times(values: &[String]) -> Result<Vec<String>, ConfigError> {
    let mut normalized = BTreeSet::new();
    for raw in values {
        let text = raw.trim();
        let minutes = parse_schedule_minutes(text)
            .ok_or_else(|| ConfigError("采集时间格式必须为 HH:MM（24 小时制）".to_owned()))?;
        normalized.insert(format!("{:02}:{:02}", minutes / 60, minutes % 60));
    }
    if normalized.is_empty() {
        return Err(ConfigError("至少需要设置一个采集时间".to_owned()));
    }
    if normalized.len() > MAX_SCHEDULE_TIMES {
        return Err(ConfigError(format!("采集时间最多 {MAX_SCHEDULE_TIMES} 个")));
    }
    Ok(normalized.into_iter().collect())
}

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
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub journals: Vec<String>,
    #[serde(default)]
    pub journal_urls: BTreeMap<String, String>,
    #[serde(default = "default_browser_max_pages")]
    pub max_pages: u32,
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
    #[serde(default)]
    pub schedule: CollectorSchedule,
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
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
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
        Self::from_value(value)
    }

    pub fn from_value(value: serde_json::Value) -> Result<Self, ConfigError> {
        if !value.is_object() {
            return Err(ConfigError("collector 配置必须是 JSON 对象".to_owned()));
        }
        let mut config: Self = serde_json::from_value(value)
            .map_err(|_| ConfigError("collector 配置字段格式无效".to_owned()))?;
        config.normalize();
        if let Some(source) = config.sources.get_mut("arxiv") {
            source.categories =
                crate::arxiv_categories::normalize_arxiv_categories(&source.categories)?;
        }
        if let Some(source) = config.sources.get_mut("biorxiv") {
            source.categories =
                crate::biorxiv_categories::normalize_biorxiv_categories(&source.categories)?;
        }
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
        for source in self.sources.values_mut() {
            source.journals = normalize_unique_list(std::mem::take(&mut source.journals));
        }
        self.contact_email = self.contact_email.trim().to_owned();
        self.user_agent = self.user_agent.trim().to_owned();
        if self.user_agent.is_empty() {
            self.user_agent = DEFAULT_USER_AGENT.to_owned();
        }
        self.timeout_seconds = self.timeout_seconds.max(1);
        self.max_per_source = self.max_per_source.clamp(1, 200);
        self.concurrency = self.concurrency.clamp(1, 32);
        self.window_days = self.window_days.max(1);
        self.min_abstract_chars = self.min_abstract_chars.max(1);
        self.backoff_seconds = self.backoff_seconds.max(0.0);
        self.rate_limit_seconds = self.rate_limit_seconds.max(0.0);
        self.schedule = self.schedule.resolved();
        for source in self.sources.values_mut() {
            source.base_url = source.base_url.trim().to_owned();
            source.max_pages = source.max_pages.clamp(1, MAX_BROWSER_PAGES);
            source.journal_urls = std::mem::take(&mut source.journal_urls)
                .into_iter()
                .filter_map(|(journal, url)| {
                    let journal = journal.trim().to_owned();
                    let url = url.trim().to_owned();
                    (!journal.is_empty() && !url.is_empty()).then_some((journal, url))
                })
                .collect();
        }
    }

    pub fn schedule_times(&self) -> Vec<String> {
        self.schedule.resolved().times
    }

    pub fn schedule_enabled(&self) -> bool {
        self.schedule.enabled
    }

    pub fn scheduled_hour(&self) -> u32 {
        self.schedule.resolved().hour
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
        clone
            .journals
            .core
            .retain(|name| picked.contains(name.as_str()));
        clone
            .journals
            .extended
            .retain(|name| picked.contains(name.as_str()));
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

    pub fn biorxiv_base_url(&self) -> &str {
        self.sources
            .get("biorxiv")
            .map(|source| source.base_url.trim())
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_BIORXIV_URL)
            .trim_end_matches('/')
    }

    pub fn arxiv_base_url(&self) -> &str {
        self.sources
            .get("arxiv")
            .map(|source| source.base_url.trim())
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_ARXIV_URL)
    }

    pub fn openalex_base_url(&self) -> &str {
        self.sources
            .get("openalex")
            .map(|source| source.base_url.trim())
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_OPENALEX_URL)
    }

    pub fn arxiv_categories(&self) -> &[String] {
        self.sources
            .get("arxiv")
            .map(|source| source.categories.as_slice())
            .unwrap_or(&[])
    }

    pub fn with_arxiv_categories(&self, categories: Vec<String>) -> Self {
        let mut clone = self.clone();
        if let Some(source) = clone.sources.get_mut("arxiv") {
            source.categories = categories;
        }
        clone
    }

    pub fn biorxiv_categories(&self) -> &[String] {
        self.sources
            .get("biorxiv")
            .map(|source| source.categories.as_slice())
            .unwrap_or(&[])
    }

    pub fn openalex_journals(&self) -> Vec<String> {
        let tracked = self.tracked_journals();
        self.sources
            .get("openalex")
            .map(|source| {
                source
                    .journals
                    .iter()
                    .filter(|name| tracked.contains_key(name.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn with_biorxiv_categories(&self, categories: Vec<String>) -> Self {
        let mut clone = self.clone();
        if let Some(source) = clone.sources.get_mut("biorxiv") {
            source.categories = categories;
        }
        clone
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

fn normalize_unique_list(values: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    values
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .collect()
}

pub fn default_openalex_journals() -> Vec<String> {
    DEFAULT_OPENALEX_JOURNALS
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}
