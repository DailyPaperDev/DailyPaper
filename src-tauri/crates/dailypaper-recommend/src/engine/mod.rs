//! Explainable local multi-signal paper recommendation engine.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use dailypaper_storage::PaperRecord;
use serde::{Deserialize, Serialize};

use crate::profile::{IntentProfile, normalize};

mod features;
mod ranking;

use features::{SimpleDate, add_text_features, parse_date, raw_features};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct RecommendationStats {
    pub total: usize,
    pub rated: usize,
    pub positive: usize,
    pub negative: usize,
    pub neutral: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct RecommendationSignals {
    pub ratings: bool,
    pub intent: bool,
    pub ai: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationSource {
    pub paper_id: String,
    pub rating: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_title: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationDimension {
    pub key: String,
    pub label: String,
    pub percent: i64,
    pub tone: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationScore {
    pub id: String,
    pub score: f64,
    #[serde(rename = "match")]
    pub match_score: i64,
    pub tone: String,
    pub signal: bool,
    pub dimensions: Vec<RecommendationDimension>,
    pub reasons: Vec<String>,
    pub reason: String,
    pub top_positive: Option<RecommendationSource>,
    pub top_negative: Option<RecommendationSource>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecommendationResult {
    pub clean_ratings: BTreeMap<String, i64>,
    pub has_signal: bool,
    pub scores: BTreeMap<String, RecommendationScore>,
    pub stats: RecommendationStats,
    pub positive_tags: Vec<String>,
    pub negative_tags: Vec<String>,
    pub feature_count: usize,
    pub signals: RecommendationSignals,
}

#[derive(Clone, Debug)]
struct IntentInfo {
    strength: f64,
    keyword_strength: f64,
    description_strength: f64,
    explicit_hits: Vec<String>,
    ai_hits: Vec<String>,
    description_ratio: f64,
    label: String,
}

#[derive(Clone, Debug)]
struct RawValues {
    topic: f64,
    journal: String,
    journal_score: f64,
    intent: f64,
    intent_info: IntentInfo,
    freshness: f64,
    explore: f64,
    core: f64,
    top_positive: Option<RecommendationSource>,
    top_negative: Option<RecommendationSource>,
    journal_rated: i64,
}

#[derive(Clone, Debug)]
pub(super) struct Contribution {
    paper_id: String,
    rating: i64,
    weight: f64,
    impact: f64,
}

fn clean_ratings(
    ratings: &BTreeMap<String, i64>,
    known_ids: &BTreeSet<String>,
) -> BTreeMap<String, i64> {
    let mut clean = BTreeMap::new();
    for (paper_id, rating) in ratings {
        if !known_ids.contains(paper_id) || !(1..=5).contains(rating) {
            continue;
        }
        clean.insert(paper_id.clone(), *rating);
    }
    clean
}

fn display_name(paper: Option<&PaperRecord>, limit: usize) -> String {
    let Some(paper) = paper else {
        return "已评论文".to_owned();
    };
    let text = paper
        .short_title
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(&paper.title)
        .trim();
    let text = if text.is_empty() {
        "已评论文"
    } else {
        text
    };
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > limit {
        let prefix: String = chars[..limit.saturating_sub(1)].iter().collect();
        format!("{}…", prefix.trim_end())
    } else {
        text.to_owned()
    }
}

pub struct RecommendationModel {
    papers: Vec<PaperRecord>,
    by_id: HashMap<String, usize>,
    ids: Vec<String>,
    order: HashMap<String, usize>,
    vectors: HashMap<String, BTreeMap<String, f64>>,
    paper_features: HashMap<String, BTreeSet<String>>,
    search_texts: HashMap<String, String>,
    tag_keys: HashMap<String, BTreeSet<String>>,
    tag_names: HashMap<String, Vec<String>>,
    journal_paper_count: BTreeMap<String, usize>,
    feature_count: usize,
    freshness: HashMap<String, f64>,
}

impl RecommendationModel {
    pub fn new(papers: &[PaperRecord]) -> Self {
        let papers: Vec<PaperRecord> = papers.to_vec();
        let ids: Vec<String> = papers.iter().map(|paper| paper.id.clone()).collect();
        let order: HashMap<String, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| (id.clone(), index))
            .collect();
        let by_id: HashMap<String, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| (id.clone(), index))
            .collect();
        let mut raw_by_id: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
        let mut df: BTreeMap<String, usize> = BTreeMap::new();
        for paper in &papers {
            let raw = raw_features(paper);
            for key in raw.keys() {
                *df.entry(key.clone()).or_insert(0) += 1;
            }
            raw_by_id.insert(paper.id.clone(), raw);
        }
        let doc_count = papers.len() as f64;
        let idf: BTreeMap<String, f64> = df
            .iter()
            .map(|(key, count)| {
                (
                    key.clone(),
                    ((doc_count + 1.0) / (*count as f64 + 1.0)).ln() + 1.0,
                )
            })
            .collect();
        let mut vectors: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
        let mut paper_features: HashMap<String, BTreeSet<String>> = HashMap::new();
        let mut search_texts: HashMap<String, String> = HashMap::new();
        let mut tag_keys: HashMap<String, BTreeSet<String>> = HashMap::new();
        let mut tag_names: HashMap<String, Vec<String>> = HashMap::new();
        let mut journal_paper_count: BTreeMap<String, usize> = BTreeMap::new();
        for paper in &papers {
            let raw = &raw_by_id[&paper.id];
            let mut vector = BTreeMap::new();
            let mut norm_squared = 0.0;
            for (key, raw_value) in raw {
                let tf = 1.0 + (1.0 + raw_value).ln();
                let weight = tf * idf[key];
                vector.insert(key.clone(), weight);
                norm_squared += weight * weight;
            }
            let norm = if norm_squared > 0.0 {
                norm_squared.sqrt()
            } else {
                1.0
            };
            vectors.insert(
                paper.id.clone(),
                vector
                    .into_iter()
                    .map(|(key, weight)| (key, weight / norm))
                    .collect(),
            );
            paper_features.insert(paper.id.clone(), raw.keys().cloned().collect());
            let tags: Vec<String> = paper
                .tags
                .iter()
                .filter(|tag| !tag.trim().is_empty())
                .cloned()
                .collect();
            tag_keys.insert(
                paper.id.clone(),
                tags.iter().map(|tag| normalize(tag)).collect(),
            );
            tag_names.insert(paper.id.clone(), tags);
            *journal_paper_count
                .entry(paper.journal.clone())
                .or_insert(0) += 1;
            let search = normalize(&format!(
                "{} {} {} {} {} {}",
                paper.title,
                paper.tags.join(" "),
                paper.abstract_text.as_deref().unwrap_or(""),
                if paper.method_generated_at.is_none() {
                    &paper.method
                } else {
                    ""
                },
                if paper.contribution_generated_at.is_none() {
                    &paper.contribution
                } else {
                    ""
                },
                paper.journal
            ));
            search_texts.insert(paper.id.clone(), search);
        }
        let feature_count = df.len();
        let mut model = Self {
            papers,
            by_id,
            ids,
            order,
            vectors,
            paper_features,
            search_texts,
            tag_keys,
            tag_names,
            journal_paper_count,
            feature_count,
            freshness: HashMap::new(),
        };
        model.freshness = model.build_freshness();
        model
    }

    fn build_freshness(&self) -> HashMap<String, f64> {
        let mut dates: HashMap<String, Option<SimpleDate>> = HashMap::new();
        let mut valid: Vec<SimpleDate> = Vec::new();
        for paper in &self.papers {
            let candidate = parse_date(&paper.published)
                .or_else(|| parse_date(&paper.collected_date))
                .or_else(|| parse_date(&paper.run_date));
            if let Some(value) = candidate {
                valid.push(value);
            }
            dates.insert(paper.id.clone(), candidate);
        }
        let latest = valid.iter().map(|date| date.0).max();
        let mut result = HashMap::new();
        for (paper_id, candidate) in dates {
            let Some(latest) = latest else {
                result.insert(paper_id, 0.35);
                continue;
            };
            let Some(candidate) = candidate else {
                result.insert(paper_id, 0.35);
                continue;
            };
            let age_days = (latest - candidate.0).max(0) as f64;
            result.insert(paper_id, (-age_days / 365.0).exp().clamp(0.05, 1.0));
        }
        result
    }

    fn paper(&self, paper_id: &str) -> &PaperRecord {
        &self.papers[self.by_id[paper_id]]
    }

    fn similarity(&self, id_a: &str, id_b: &str) -> f64 {
        if !self.vectors.contains_key(id_a) || !self.vectors.contains_key(id_b) {
            return 0.0;
        }
        if id_a == id_b {
            return 1.0;
        }
        let a = &self.vectors[id_a];
        let b = &self.vectors[id_b];
        let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
        let mut dot = 0.0;
        for (key, weight) in small {
            if let Some(other) = large.get(key) {
                dot += weight * other;
            }
        }
        dot.clamp(0.0, 1.0)
    }

    fn intent_info(&self, profile: &IntentProfile) -> (HashMap<String, IntentInfo>, bool) {
        let keywords = &profile.keywords;
        let ai_keywords = &profile.ai_keywords;
        let description = &profile.description;
        let has_intent = !keywords.is_empty() || !ai_keywords.is_empty() || !description.is_empty();
        let mut desc_keys: BTreeSet<String> = BTreeSet::new();
        if !description.is_empty() {
            let mut desc_raw = BTreeMap::new();
            add_text_features(&mut desc_raw, description, 1.0);
            desc_keys.extend(desc_raw.keys().cloned());
        }
        let mut info = HashMap::new();
        for paper_id in &self.ids {
            let search = &self.search_texts[paper_id];
            let explicit_hits: Vec<String> = keywords
                .iter()
                .filter(|keyword| search.contains(&normalize(keyword)))
                .cloned()
                .collect();
            let ai_hits: Vec<String> = ai_keywords
                .iter()
                .filter(|keyword| search.contains(&normalize(keyword)))
                .cloned()
                .collect();
            let features = &self.paper_features[paper_id];
            let matched_desc = if desc_keys.is_empty() {
                0
            } else {
                desc_keys.intersection(features).count()
            };
            let desc_ratio = if desc_keys.is_empty() {
                0.0
            } else {
                matched_desc as f64 / desc_keys.len() as f64
            };
            let desc_strength = (desc_ratio * 1.2).min(1.0);
            let mut components: Vec<(f64, f64)> = Vec::new();
            let mut keyword_components: Vec<(f64, f64)> = Vec::new();
            if !keywords.is_empty() {
                let explicit_ratio =
                    (explicit_hits.len() as f64 / keywords.len().clamp(1, 2) as f64).min(1.0);
                components.push((0.58, explicit_ratio));
                keyword_components.push((0.58, explicit_ratio));
            }
            if !ai_keywords.is_empty() {
                let ai_ratio =
                    (ai_hits.len() as f64 / ai_keywords.len().clamp(1, 2) as f64).min(1.0) * 0.9;
                components.push((0.27, ai_ratio));
                keyword_components.push((0.27, ai_ratio));
            }
            if !description.is_empty() {
                components.push((0.15, desc_strength));
            }
            let strength = if components.is_empty() {
                0.0
            } else {
                let total_weight: f64 = components.iter().map(|(weight, _)| weight).sum();
                components
                    .iter()
                    .map(|(weight, value)| weight * value)
                    .sum::<f64>()
                    / total_weight
            };
            let keyword_strength = if keyword_components.is_empty() {
                0.0
            } else {
                let total_weight: f64 = keyword_components.iter().map(|(weight, _)| weight).sum();
                keyword_components
                    .iter()
                    .map(|(weight, value)| weight * value)
                    .sum::<f64>()
                    / total_weight
            };
            let label = if keywords.is_empty() && !ai_keywords.is_empty() {
                "AI 方向匹配"
            } else {
                "关键词匹配"
            };
            info.insert(
                paper_id.clone(),
                IntentInfo {
                    strength: strength.clamp(0.0, 1.0),
                    keyword_strength: keyword_strength.clamp(0.0, 1.0),
                    description_strength: desc_strength.clamp(0.0, 1.0),
                    explicit_hits,
                    ai_hits,
                    description_ratio: desc_ratio,
                    label: label.to_owned(),
                },
            );
        }
        (info, has_intent)
    }
}
