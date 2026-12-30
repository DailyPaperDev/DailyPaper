//! Shared application configuration center.
//!
//! Global application preferences (appearance, lifecycle and collector
//! orchestration) are modelled here so every backend crate and the desktop
//! UI use the same validated representation and defaults.

use std::collections::BTreeMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

pub const MIN_FONT_SIZE: u8 = 12;
pub const MAX_FONT_SIZE: u8 = 20;
pub const MIN_CONCURRENCY: usize = 1;
pub const MAX_CONCURRENCY: usize = 32;
pub const MIN_MAX_PER_SOURCE: usize = 1;
pub const MAX_MAX_PER_SOURCE: usize = 200;
pub const COLLECTOR_SOURCE_IDS: [&str; 7] = [
    "europepmc",
    "pubmed",
    "biorxiv",
    "arxiv",
    "openalex",
    "frontiers",
    "mdpi",
];

fn default_language() -> String {
    "zh-CN".to_owned()
}

fn default_theme() -> String {
    "system".to_owned()
}

fn default_font_family() -> String {
    "system".to_owned()
}

fn default_font_size() -> u8 {
    15
}

fn default_concurrency() -> usize {
    16
}

fn default_max_per_source() -> usize {
    25
}

fn default_sources() -> BTreeMap<String, bool> {
    COLLECTOR_SOURCE_IDS
        .iter()
        .map(|source| ((*source).to_owned(), true))
        .collect()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralConfig {
    pub language: String,
    pub minimize_to_tray: bool,
    pub launch_at_startup: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: default_language(),
            minimize_to_tray: false,
            launch_at_startup: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceConfig {
    pub theme: String,
    pub font_family: String,
    pub font_size: u8,
    pub sidebar_collapsed_by_default: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            font_family: default_font_family(),
            font_size: default_font_size(),
            sidebar_collapsed_by_default: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectorPreferences {
    pub concurrency: usize,
    pub max_per_source: usize,
    pub sources: BTreeMap<String, bool>,
}

impl Default for CollectorPreferences {
    fn default() -> Self {
        Self {
            concurrency: default_concurrency(),
            max_per_source: default_max_per_source(),
            sources: default_sources(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub appearance: AppearanceConfig,
    pub collector: CollectorPreferences,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
}

impl AppConfig {
    /// Normalize and validate the configuration, returning a user-facing
    /// message when a value is outside the supported range.
    pub fn normalized(mut self) -> Result<Self, ConfigError> {
        self.general.language = match self.general.language.trim() {
            "zh-CN" | "en-US" => self.general.language.trim().to_owned(),
            "" => default_language(),
            _ => return Err(ConfigError::Invalid("不支持的语言选项".to_owned())),
        };
        self.appearance.theme = match self.appearance.theme.trim() {
            "system" | "light" | "dark" => self.appearance.theme.trim().to_owned(),
            _ => return Err(ConfigError::Invalid("不支持的主题选项".to_owned())),
        };
        self.appearance.font_family = match self.appearance.font_family.trim() {
            "system" | "sans" | "serif" | "mono" => self.appearance.font_family.trim().to_owned(),
            _ => return Err(ConfigError::Invalid("不支持的字体选项".to_owned())),
        };
        if !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&self.appearance.font_size) {
            return Err(ConfigError::Invalid(format!(
                "字体大小需在 {MIN_FONT_SIZE}–{MAX_FONT_SIZE} 之间"
            )));
        }
        if !(MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(&self.collector.concurrency) {
            return Err(ConfigError::Invalid(format!(
                "并发数需在 {MIN_CONCURRENCY}–{MAX_CONCURRENCY} 之间"
            )));
        }
        if !(MIN_MAX_PER_SOURCE..=MAX_MAX_PER_SOURCE).contains(&self.collector.max_per_source) {
            return Err(ConfigError::Invalid(format!(
                "单来源篇数需在 {MIN_MAX_PER_SOURCE}–{MAX_MAX_PER_SOURCE} 之间"
            )));
        }
        let mut sources = BTreeMap::new();
        for source in COLLECTOR_SOURCE_IDS {
            let enabled = self.collector.sources.get(source).copied().unwrap_or(true);
            sources.insert(source.to_owned(), enabled);
        }
        if !sources.values().any(|enabled| *enabled) {
            return Err(ConfigError::Invalid(
                "至少需要启用一个论文采集来源".to_owned(),
            ));
        }
        self.collector.sources = sources;
        Ok(self)
    }
}

/// Process-wide configuration center. Reads are lock-protected snapshots and
/// writes only commit validated configurations.
#[derive(Debug)]
pub struct ConfigCenter {
    current: RwLock<AppConfig>,
}

impl ConfigCenter {
    pub fn new(config: AppConfig) -> Self {
        let config = config.normalized().unwrap_or_default();
        Self {
            current: RwLock::new(config),
        }
    }

    pub fn snapshot(&self) -> AppConfig {
        self.current
            .read()
            .expect("app config lock should not be poisoned")
            .clone()
    }

    pub fn replace(&self, config: AppConfig) -> Result<AppConfig, ConfigError> {
        let normalized = config.normalized()?;
        *self
            .current
            .write()
            .expect("app config lock should not be poisoned") = normalized.clone();
        Ok(normalized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_normalized() {
        let config = AppConfig::default().normalized().expect("default valid");
        assert_eq!(config.appearance.font_size, 15);
        assert_eq!(config.collector.concurrency, 16);
        assert_eq!(config.collector.sources.len(), 7);
        assert!(
            config
                .collector
                .sources
                .get("openalex")
                .copied()
                .unwrap_or(false)
        );
        assert!(
            config
                .collector
                .sources
                .get("frontiers")
                .copied()
                .unwrap_or(false)
        );
        assert!(
            config
                .collector
                .sources
                .get("mdpi")
                .copied()
                .unwrap_or(false)
        );
    }

    #[test]
    fn rejects_invalid_values_and_prunes_unknown_sources() {
        let mut config = AppConfig::default();
        config.collector.sources.insert("unknown".to_owned(), false);
        let normalized = config.normalized().expect("valid source map");
        assert_eq!(normalized.collector.sources.len(), 7);
        assert!(!normalized.collector.sources.contains_key("unknown"));

        let mut invalid = AppConfig::default();
        invalid.collector.concurrency = 0;
        assert!(invalid.normalized().is_err());

        let mut disabled = AppConfig::default();
        for enabled in disabled.collector.sources.values_mut() {
            *enabled = false;
        }
        assert!(disabled.normalized().is_err());
    }

    #[test]
    fn config_center_keeps_previous_snapshot_on_invalid_replace() {
        let center = ConfigCenter::new(AppConfig::default());
        let mut broken = center.snapshot();
        broken.appearance.font_size = 99;
        assert!(center.replace(broken).is_err());
        assert_eq!(center.snapshot().appearance.font_size, 15);
    }
}
