//! Explainable local multi-signal paper recommendation engine.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use dailypaper_storage::PaperRecord;
use serde::{Deserialize, Serialize};

use crate::profile::{IntentProfile, normalize};

const STOP_EN: &[&str] = &[
    "a",
    "an",
    "the",
    "and",
    "or",
    "but",
    "if",
    "then",
    "else",
    "of",
    "to",
    "in",
    "on",
    "at",
    "by",
    "for",
    "from",
    "with",
    "without",
    "into",
    "onto",
    "through",
    "across",
    "between",
    "within",
    "over",
    "under",
    "about",
    "against",
    "during",
    "before",
    "after",
    "above",
    "below",
    "up",
    "down",
    "out",
    "off",
    "again",
    "further",
    "once",
    "here",
    "there",
    "when",
    "where",
    "why",
    "how",
    "all",
    "any",
    "both",
    "each",
    "few",
    "more",
    "most",
    "other",
    "some",
    "such",
    "no",
    "nor",
    "not",
    "only",
    "own",
    "same",
    "so",
    "than",
    "too",
    "very",
    "can",
    "could",
    "may",
    "might",
    "must",
    "shall",
    "should",
    "will",
    "would",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "being",
    "am",
    "do",
    "does",
    "did",
    "doing",
    "have",
    "has",
    "had",
    "having",
    "it",
    "its",
    "itself",
    "this",
    "that",
    "these",
    "those",
    "we",
    "us",
    "our",
    "ours",
    "you",
    "your",
    "they",
    "them",
    "their",
    "he",
    "she",
    "him",
    "her",
    "who",
    "whom",
    "which",
    "what",
    "also",
    "via",
    "using",
    "used",
    "use",
    "based",
    "toward",
    "towards",
    "new",
    "novel",
    "recent",
    "high",
    "low",
    "large",
    "small",
    "well",
    "much",
    "many",
    "very",
    "only",
    "method",
    "methods",
    "approach",
    "approaches",
    "framework",
    "frameworks",
    "tool",
    "tools",
    "data",
    "analysis",
    "analyses",
    "result",
    "results",
    "study",
    "studies",
    "work",
    "works",
    "paper",
    "papers",
    "model",
    "models",
    "modeling",
    "modelling",
    "task",
    "tasks",
    "performance",
    "enable",
    "enables",
    "enabled",
    "show",
    "shows",
    "demonstrate",
    "demonstrates",
    "provide",
    "provides",
    "allow",
    "allows",
    "existing",
    "current",
    "widely",
    "commonly",
    "typically",
    "often",
    "different",
    "various",
    "multiple",
    "first",
    "second",
    "two",
    "three",
    "one",
    "due",
    "while",
];

const STOP_ZH_CHARS: &str =
    "的了着过吗呢吧啊与和及或而则是在为于以为由从到使被把将就也都还又很更最";
const STOP_ZH_BIGRAMS: &[&str] = &[
    "以及", "并且", "或者", "基于", "通过", "用于", "进行", "提供", "实现", "采用", "利用", "其中",
    "包括", "相关", "能够", "可以", "这个", "这些", "一种", "具有", "对于", "由于", "为了", "从而",
    "进而", "同时", "此外", "不同", "我们", "他们", "它们", "一个", "本文", "提出", "开发", "建立",
    "构建", "结合", "针对", "面向", "涵盖", "支持", "方法", "算法", "工具", "数据", "结果", "研究",
    "模型", "任务", "性能", "提升", "提高", "准确", "能力", "过程", "问题", "挑战", "优势", "表现",
    "表明", "显示", "发现", "使用", "无需", "所有", "任何", "主要", "其他", "多种", "多个", "每种",
    "每个", "直接", "有效", "新的", "现有", "传统", "已有", "目前", "工作", "文章", "系统", "方案",
    "策略", "流程", "平台", "技术", "应用", "场景", "方面", "水平", "程度", "范围", "部分", "情况",
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationStats {
    pub total: usize,
    pub rated: usize,
    pub positive: usize,
    pub negative: usize,
    pub neutral: usize,
}

impl Default for RecommendationStats {
    fn default() -> Self {
        Self {
            total: 0,
            rated: 0,
            positive: 0,
            negative: 0,
            neutral: 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationSignals {
    pub ratings: bool,
    pub intent: bool,
    pub ai: bool,
}

impl Default for RecommendationSignals {
    fn default() -> Self {
        Self {
            ratings: false,
            intent: false,
            ai: false,
        }
    }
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
    #[allow(dead_code)]
    has_intent: bool,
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
struct Contribution {
    paper_id: String,
    rating: i64,
    weight: f64,
    impact: f64,
}

#[derive(Clone, Copy)]
struct SimpleDate(i64);

fn is_cjk(ch: char) -> bool {
    ('\u{3400}'..='\u{9FFF}').contains(&ch)
}

fn stem_en(word: &str) -> String {
    let mut w = word.to_owned();
    if w.len() > 4 && w.ends_with("ies") {
        return format!("{}y", &w[..w.len() - 3]);
    }
    if w.len() > 5 && w.ends_with("ing") {
        w.truncate(w.len() - 3);
    } else if w.len() > 4 && w.ends_with("ed") {
        w.truncate(w.len() - 2);
    } else if w.len() > 4 && w.ends_with("es") {
        w.truncate(w.len() - 2);
    } else if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
        w.truncate(w.len() - 1);
    }
    w
}

fn add_text_features(target: &mut BTreeMap<String, f64>, text: &str, weight: f64) {
    let value = normalize(text);
    let chars: Vec<char> = value.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if is_cjk(chars[index]) {
            let start = index;
            while index < chars.len() && is_cjk(chars[index]) {
                index += 1;
            }
            for cursor in start..index.saturating_sub(1) {
                let bigram: String = chars[cursor..cursor + 2].iter().collect();
                if STOP_ZH_BIGRAMS.contains(&bigram.as_str())
                    || bigram.chars().any(|ch| STOP_ZH_CHARS.contains(ch))
                {
                    continue;
                }
                *target.entry(format!("zh:{bigram}")).or_insert(0.0) += weight;
            }
        } else {
            index += 1;
        }
    }
    let latin: String = chars
        .iter()
        .map(|ch| if is_cjk(*ch) { ' ' } else { *ch })
        .collect();
    let latin_chars: Vec<char> = latin.chars().collect();
    let mut pos = 0;
    while pos < latin_chars.len() {
        let ch = latin_chars[pos];
        if !ch.is_ascii_lowercase() {
            pos += 1;
            continue;
        }
        let start = pos;
        pos += 1;
        while pos < latin_chars.len()
            && (latin_chars[pos].is_ascii_lowercase() || latin_chars[pos].is_ascii_digit())
        {
            pos += 1;
        }
        loop {
            if pos + 1 < latin_chars.len()
                && latin_chars[pos] == '-'
                && (latin_chars[pos + 1].is_ascii_lowercase()
                    || latin_chars[pos + 1].is_ascii_digit())
            {
                pos += 1;
                while pos < latin_chars.len()
                    && (latin_chars[pos].is_ascii_lowercase() || latin_chars[pos].is_ascii_digit())
                {
                    pos += 1;
                }
            } else {
                break;
            }
        }
        let word: String = latin_chars[start..pos].iter().collect();
        let parts: Vec<&str> = word.split('-').collect();
        if parts.len() > 1 && word.len() >= 4 {
            *target.entry(format!("en:{word}")).or_insert(0.0) += weight;
        }
        for part in parts {
            if part.len() < 2 || STOP_EN.contains(&part) {
                continue;
            }
            let stem = stem_en(part);
            if stem.len() >= 2 && !STOP_EN.contains(&stem.as_str()) {
                *target.entry(format!("en:{stem}")).or_insert(0.0) += weight;
            }
        }
    }
}

fn raw_features(paper: &PaperRecord) -> BTreeMap<String, f64> {
    let mut raw = BTreeMap::new();
    let tags = &paper.tags;
    add_text_features(&mut raw, &paper.title, 3.1);
    add_text_features(&mut raw, &tags.join(" "), 2.5);
    for tag in tags {
        *raw.entry(format!("tag:{}", normalize(tag))).or_insert(0.0) += 4.8;
    }
    if paper.method_generated_at.is_none() {
        add_text_features(&mut raw, &paper.method, 1.65);
    }
    if paper.contribution_generated_at.is_none() {
        add_text_features(&mut raw, &paper.contribution, 1.2);
    }
    add_text_features(&mut raw, paper.abstract_text.as_deref().unwrap_or(""), 0.95);
    *raw.entry(format!("journal:{}", normalize(&paper.journal)))
        .or_insert(0.0) += 0.55;
    raw
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month = month as i32;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) as i64
}

fn parse_date(value: &str) -> Option<SimpleDate> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if text.len() >= 10
        && text.is_char_boundary(10)
        && text.as_bytes()[4] == b'-'
        && text.as_bytes()[7] == b'-'
    {
        let head = &text[..10];
        let parts = head.split('-').collect::<Vec<_>>();
        if parts.len() == 3
            && parts[0].len() == 4
            && parts[1].len() == 2
            && parts[2].len() == 2
            && parts
                .iter()
                .all(|part| part.chars().all(|ch| ch.is_ascii_digit()))
        {
            let year: i32 = parts[0].parse().ok()?;
            let month: u32 = parts[1].parse().ok()?;
            let day: u32 = parts[2].parse().ok()?;
            if (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day) {
                return Some(SimpleDate(days_from_civil(year, month, day)));
            }
        }
        return None;
    }
    if text.len() == 4 && text.chars().all(|ch| ch.is_ascii_digit()) {
        let year: i32 = text.parse().ok()?;
        return Some(SimpleDate(days_from_civil(year, 1, 1)));
    }
    None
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
                    (explicit_hits.len() as f64 / keywords.len().min(2).max(1) as f64).min(1.0);
                components.push((0.58, explicit_ratio));
                keyword_components.push((0.58, explicit_ratio));
            }
            if !ai_keywords.is_empty() {
                let ai_ratio =
                    (ai_hits.len() as f64 / ai_keywords.len().min(2).max(1) as f64).min(1.0) * 0.9;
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
                    has_intent,
                    label: label.to_owned(),
                },
            );
        }
        (info, has_intent)
    }

    pub fn recommend(
        &self,
        ratings: &BTreeMap<String, i64>,
        profile: &IntentProfile,
    ) -> RecommendationResult {
        let known_ids: BTreeSet<String> = self.ids.iter().cloned().collect();
        let clean = clean_ratings(ratings, &known_ids);
        let active_ids = clean
            .iter()
            .filter(|(_, rating)| **rating != 3)
            .map(|(id, rating)| (id.clone(), *rating, (*rating - 3) as f64 / 2.0))
            .collect::<Vec<_>>();
        let has_rating = !active_ids.is_empty();
        let rated_items = clean
            .iter()
            .map(|(id, rating)| (id.clone(), *rating, (*rating - 3) as f64 / 2.0))
            .collect::<Vec<_>>();
        let stats = RecommendationStats {
            total: self.papers.len(),
            rated: rated_items.len(),
            positive: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating >= 4)
                .count(),
            negative: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating <= 2)
                .count(),
            neutral: rated_items
                .iter()
                .filter(|(_, rating, _)| *rating == 3)
                .count(),
        };
        let mut tag_weights_raw: BTreeMap<String, f64> = BTreeMap::new();
        for (paper_id, _, weight) in &active_ids {
            for tag_key in &self.tag_keys[paper_id] {
                *tag_weights_raw.entry(tag_key.clone()).or_insert(0.0) += weight;
            }
        }
        let mut positive_raw: Vec<(String, f64)> = tag_weights_raw
            .iter()
            .filter(|(_, weight)| **weight > 0.01)
            .map(|(tag, weight)| (tag.clone(), *weight))
            .collect();
        positive_raw.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let positive_raw = positive_raw.into_iter().take(6).collect::<Vec<_>>();
        let mut negative_raw: Vec<(String, f64)> = tag_weights_raw
            .iter()
            .filter(|(_, weight)| **weight < -0.01)
            .map(|(tag, weight)| (tag.clone(), *weight))
            .collect();
        negative_raw.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let negative_raw = negative_raw.into_iter().take(4).collect::<Vec<_>>();
        let mut readable_tag: HashMap<String, String> = HashMap::new();
        for paper_id in &self.ids {
            if let Some(tags) = self.tag_names.get(paper_id) {
                for raw_tag in tags {
                    readable_tag
                        .entry(normalize(raw_tag))
                        .or_insert_with(|| raw_tag.clone());
                }
            }
        }
        let positive_tags = positive_raw
            .iter()
            .map(|(tag, _)| {
                readable_tag
                    .get(tag)
                    .cloned()
                    .unwrap_or_else(|| tag.clone())
            })
            .collect::<Vec<_>>();
        let negative_tags = negative_raw
            .iter()
            .map(|(tag, _)| {
                readable_tag
                    .get(tag)
                    .cloned()
                    .unwrap_or_else(|| tag.clone())
            })
            .collect::<Vec<_>>();
        let (intent_info, has_intent) = self.intent_info(profile);
        if !has_rating && !has_intent {
            let mut scores = BTreeMap::new();
            for paper_id in &self.ids {
                scores.insert(
                    paper_id.clone(),
                    RecommendationScore {
                        id: paper_id.clone(),
                        score: 0.0,
                        match_score: 50,
                        tone: "neutral".to_owned(),
                        signal: false,
                        dimensions: Vec::new(),
                        reasons: Vec::new(),
                        reason: String::new(),
                        top_positive: None,
                        top_negative: None,
                    },
                );
            }
            return RecommendationResult {
                clean_ratings: clean,
                has_signal: false,
                scores,
                stats,
                positive_tags,
                negative_tags,
                feature_count: self.feature_count,
                signals: RecommendationSignals::default(),
            };
        }

        let mut tag_norm: BTreeMap<String, f64> = BTreeMap::new();
        let max_abs_tag = tag_weights_raw
            .values()
            .map(|value| value.abs())
            .fold(0.0_f64, f64::max);
        if max_abs_tag > 0.0 {
            for (tag, weight) in &tag_weights_raw {
                tag_norm.insert(tag.clone(), weight / max_abs_tag);
            }
        }
        let mut journal_weight: BTreeMap<String, f64> = BTreeMap::new();
        let mut journal_rated: BTreeMap<String, i64> = BTreeMap::new();
        let mut tag_rated: BTreeMap<String, i64> = BTreeMap::new();
        for paper_id in clean.keys() {
            let paper = self.paper(paper_id);
            *journal_rated.entry(paper.journal.clone()).or_insert(0) += 1;
            for tag_key in &self.tag_keys[paper_id] {
                *tag_rated.entry(tag_key.clone()).or_insert(0) += 1;
            }
        }
        for (paper_id, _, weight) in &active_ids {
            let journal = &self.paper(paper_id).journal;
            *journal_weight.entry(journal.clone()).or_insert(0.0) += weight;
        }

        let mut contributions_by_id: HashMap<String, Vec<Contribution>> = HashMap::new();
        for paper_id in &self.ids {
            let mut contributions = Vec::new();
            for (pref_id, rating, weight) in &active_ids {
                if pref_id == paper_id {
                    continue;
                }
                let similarity = self.similarity(paper_id, pref_id);
                contributions.push(Contribution {
                    paper_id: pref_id.clone(),
                    rating: *rating,
                    weight: *weight,
                    impact: weight * similarity,
                });
            }
            contributions_by_id.insert(paper_id.clone(), contributions);
        }
        let total_papers = self.papers.len().max(1) as f64;
        let mut base_scores: HashMap<String, f64> = HashMap::new();
        let mut raw_values: HashMap<String, RawValues> = HashMap::new();
        for paper_id in &self.ids {
            let paper = self.paper(paper_id);
            let contributions = &contributions_by_id[paper_id];
            let abs_weight: f64 = if has_rating {
                contributions.iter().map(|item| item.weight.abs()).sum()
            } else {
                0.0
            };
            let raw_content: f64 = contributions.iter().map(|item| item.impact).sum();
            let mut content_score = if abs_weight > 0.0 {
                raw_content / abs_weight
            } else {
                0.0
            };
            if !has_rating {
                content_score = 0.0;
            }
            let mut top_positive_index: Option<usize> = None;
            let mut top_negative_index: Option<usize> = None;
            for (index, item) in contributions.iter().enumerate() {
                if item.impact > 0.0 {
                    let replace = top_positive_index
                        .map(|current| item.impact > contributions[current].impact)
                        .unwrap_or(true);
                    if replace {
                        top_positive_index = Some(index);
                    }
                }
                if item.impact < 0.0 {
                    let replace = top_negative_index
                        .map(|current| item.impact < contributions[current].impact)
                        .unwrap_or(true);
                    if replace {
                        top_negative_index = Some(index);
                    }
                }
            }
            let top_positive = top_positive_index.map(|index| RecommendationSource {
                paper_id: contributions[index].paper_id.clone(),
                rating: contributions[index].rating,
                title: None,
                short_title: None,
            });
            let top_negative = top_negative_index.map(|index| RecommendationSource {
                paper_id: contributions[index].paper_id.clone(),
                rating: contributions[index].rating,
                title: None,
                short_title: None,
            });
            let tag_keys = &self.tag_keys[paper_id];
            let tag_score = if !tag_keys.is_empty() && has_rating {
                tag_keys
                    .iter()
                    .map(|tag_key| tag_norm.get(tag_key).copied().unwrap_or(0.0))
                    .sum::<f64>()
                    / tag_keys.len() as f64
            } else {
                0.0
            };
            let topic_score = if has_rating {
                0.72 * content_score + 0.28 * tag_score
            } else {
                0.0
            };
            let journal = &paper.journal;
            let journal_score = if has_rating {
                journal_weight.get(journal).copied().unwrap_or(0.0)
                    / (*journal_rated.get(journal).unwrap_or(&0) as f64 + 1.2)
            } else {
                0.0
            };
            let intent = intent_info[paper_id].clone();
            let intent_strength = if has_intent { intent.strength } else { 0.0 };
            let freshness = self.freshness.get(paper_id).copied().unwrap_or(0.35);
            let journal_share =
                *self.journal_paper_count.get(journal).unwrap_or(&0) as f64 / total_papers;
            let rarity = (1.0 - journal_share).clamp(0.0, 1.0);
            let j_seen = *journal_rated.get(journal).unwrap_or(&0);
            let journal_novelty = 0.75 * (1.0 / (1.0 + 0.9 * j_seen as f64)) + 0.25 * rarity;
            let tag_novelty = if !tag_keys.is_empty() {
                tag_keys
                    .iter()
                    .map(|tag_key| {
                        1.0 / (1.0 + 0.65 * *tag_rated.get(tag_key).unwrap_or(&0) as f64)
                    })
                    .sum::<f64>()
                    / tag_keys.len() as f64
            } else {
                0.5
            };
            let explore = (0.6 * journal_novelty + 0.4 * tag_novelty).clamp(0.0, 1.0);
            let core = if has_rating && has_intent {
                0.46 * topic_score + 0.16 * journal_score + 0.36 * intent_strength
            } else if has_rating {
                0.68 * topic_score + 0.22 * journal_score
            } else {
                0.88 * intent_strength
            };
            let base = core + 0.06 * (freshness - 0.5) + 0.05 * (explore - 0.5);
            base_scores.insert(paper_id.clone(), base);
            raw_values.insert(
                paper_id.clone(),
                RawValues {
                    topic: topic_score,
                    journal: journal.clone(),
                    journal_score,
                    intent: intent_strength,
                    intent_info: intent,
                    freshness,
                    explore,
                    core,
                    top_positive,
                    top_negative,
                    journal_rated: j_seen,
                },
            );
        }

        let mut ranked_ids = self.ids.clone();
        ranked_ids.sort_by(|left, right| {
            base_scores[right]
                .total_cmp(&base_scores[left])
                .then_with(|| self.order[left].cmp(&self.order[right]))
        });
        let top_pool: Vec<String> = ranked_ids
            .into_iter()
            .take(60.min(self.ids.len()))
            .collect();
        let mut adjusted = base_scores.clone();
        for (index, paper_id) in top_pool.iter().enumerate() {
            let start = index.saturating_sub(12);
            let peers = &top_pool[start..index];
            if peers.is_empty() {
                continue;
            }
            let current_journal = &self.paper(paper_id).journal;
            let same_journal = peers
                .iter()
                .filter(|peer_id| &self.paper(peer_id).journal == current_journal)
                .count() as f64
                / peers.len() as f64;
            let current_tags = &self.tag_keys[paper_id];
            let tag_overlap = if !current_tags.is_empty() {
                let mut total = 0.0;
                for peer_id in peers {
                    let peer_tags = &self.tag_keys[peer_id];
                    let union = current_tags.union(peer_tags).count();
                    let intersection = current_tags.intersection(peer_tags).count();
                    total += if union > 0 {
                        intersection as f64 / union as f64
                    } else {
                        0.0
                    };
                }
                total / peers.len() as f64
            } else {
                0.0
            };
            adjusted.insert(
                paper_id.clone(),
                base_scores[paper_id] - (0.055 * same_journal + 0.025 * tag_overlap),
            );
        }

        let has_signal = has_rating || has_intent;
        let mut scores = BTreeMap::new();
        for paper_id in &self.ids {
            let values = &raw_values[paper_id];
            let final_score = adjusted[paper_id];
            let tone = if values.core > 0.03 {
                "positive"
            } else if values.core < -0.03 {
                "negative"
            } else {
                "neutral"
            };
            let signal = has_rating || values.intent > 0.0;
            let match_score = ((50.0 + 50.0 * (final_score * 2.2).tanh())
                .round()
                .clamp(0.0, 100.0)) as i64;
            let (dimensions, reasons) =
                self.explain(paper_id, values, profile, tone, has_rating, has_intent);
            scores.insert(
                paper_id.clone(),
                RecommendationScore {
                    id: paper_id.clone(),
                    score: final_score,
                    match_score,
                    tone: tone.to_owned(),
                    signal,
                    dimensions,
                    reason: reasons.join("；"),
                    reasons,
                    top_positive: values.top_positive.clone(),
                    top_negative: values.top_negative.clone(),
                },
            );
        }
        RecommendationResult {
            clean_ratings: clean,
            has_signal,
            scores,
            stats,
            positive_tags,
            negative_tags,
            feature_count: self.feature_count,
            signals: RecommendationSignals {
                ratings: has_rating,
                intent: has_intent,
                ai: profile.ai_enabled && !profile.ai_keywords.is_empty(),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn explain(
        &self,
        paper_id: &str,
        values: &RawValues,
        profile: &IntentProfile,
        tone: &str,
        has_rating: bool,
        has_intent: bool,
    ) -> (Vec<RecommendationDimension>, Vec<String>) {
        let journal = &values.journal;
        let intent = &values.intent_info;
        let intent_strength = values.intent;
        let topic = values.topic;
        let journal_score = values.journal_score;
        let freshness = values.freshness;
        let explore = values.explore;
        let mut dimensions = Vec::new();

        if has_intent && (!profile.keywords.is_empty() || !profile.ai_keywords.is_empty()) {
            let note = if !intent.explicit_hits.is_empty() {
                format!(
                    "命中：{}",
                    intent
                        .explicit_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                )
            } else if !intent.ai_hits.is_empty() {
                format!(
                    "AI 扩展：{}",
                    intent
                        .ai_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                )
            } else {
                "未命中已填写的关键词".to_owned()
            };
            let keyword_strength = intent.keyword_strength;
            dimensions.push(RecommendationDimension {
                key: "keyword".to_owned(),
                label: intent.label.clone(),
                percent: (keyword_strength * 100.0).round() as i64,
                tone: if keyword_strength > 0.08 {
                    "positive"
                } else {
                    "neutral"
                }
                .to_owned(),
                note: Some(note),
            });
        }
        if has_intent && !profile.description.is_empty() {
            let desc_strength = intent.description_strength;
            let desc_hit = intent.description_ratio >= 0.12;
            dimensions.push(RecommendationDimension {
                key: "description".to_owned(),
                label: "描述匹配".to_owned(),
                percent: (desc_strength * 100.0).round() as i64,
                tone: if desc_hit { "positive" } else { "neutral" }.to_owned(),
                note: Some(if desc_hit {
                    "与你的描述方向相符".to_owned()
                } else {
                    "尚未命中描述关键词".to_owned()
                }),
            });
        }
        if has_rating {
            let (topic_tone, topic_label, topic_note) = if topic > 0.025 {
                let source = values.top_positive.as_ref().and_then(|source| {
                    self.by_id
                        .get(&source.paper_id)
                        .map(|index| &self.papers[*index])
                });
                let note = if let Some(source) = source {
                    format!("与《{}》方向相近", display_name(Some(source), 28))
                } else {
                    "与你的正向评分主题接近".to_owned()
                };
                ("positive", "主题相近", note)
            } else if topic < -0.025 {
                let source = values.top_negative.as_ref().and_then(|source| {
                    self.by_id
                        .get(&source.paper_id)
                        .map(|index| &self.papers[*index])
                });
                let note = if let Some(source) = source {
                    format!("与低分论文《{}》方向接近", display_name(Some(source), 28))
                } else {
                    "与你的低分论文方向接近".to_owned()
                };
                ("negative", "方向偏离", note)
            } else {
                ("neutral", "主题相近", "暂无明确主题倾向".to_owned())
            };
            dimensions.push(RecommendationDimension {
                key: "topic".to_owned(),
                label: topic_label.to_owned(),
                percent: (topic.abs().min(1.0) * 100.0).round() as i64,
                tone: topic_tone.to_owned(),
                note: Some(topic_note),
            });
            let (dim_tone, dim_label, journal_note) = if journal_score > 0.025 {
                (
                    "positive",
                    "期刊偏好",
                    format!("你更认可《{journal}》的论文"),
                )
            } else if journal_score < -0.025 {
                (
                    "negative",
                    "期刊偏低",
                    format!("你对《{journal}》的论文评分较低"),
                )
            } else {
                ("neutral", "期刊偏好", format!("《{journal}》尚无明确偏好"))
            };
            dimensions.push(RecommendationDimension {
                key: "journal".to_owned(),
                label: dim_label.to_owned(),
                percent: (journal_score.abs().min(1.0) * 100.0).round() as i64,
                tone: dim_tone.to_owned(),
                note: Some(journal_note),
            });
        }
        dimensions.push(RecommendationDimension {
            key: "freshness".to_owned(),
            label: "新鲜度".to_owned(),
            percent: (freshness * 100.0).round() as i64,
            tone: if freshness >= 0.7 {
                "positive"
            } else {
                "neutral"
            }
            .to_owned(),
            note: Some(if freshness >= 0.7 {
                "近期发表".to_owned()
            } else {
                "发表时间较早".to_owned()
            }),
        });
        let explore_note = if values.journal_rated == 0 {
            format!("你较少阅读《{journal}》")
        } else if explore >= 0.62 {
            "换一个角度拓展阅读范围".to_owned()
        } else {
            "保持阅读多样性".to_owned()
        };
        dimensions.push(RecommendationDimension {
            key: "explore".to_owned(),
            label: "探索发现".to_owned(),
            percent: (explore * 100.0).round() as i64,
            tone: "explore".to_owned(),
            note: Some(explore_note),
        });
        let mut candidates: Vec<(f64, String)> = Vec::new();
        if !intent.explicit_hits.is_empty() {
            candidates.push((
                0.74 + 0.2 * intent_strength,
                format!(
                    "命中关键词：{}",
                    intent
                        .explicit_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                ),
            ));
        }
        if !intent.ai_hits.is_empty() {
            candidates.push((
                0.66 + 0.16 * intent_strength,
                format!(
                    "AI 扩展匹配：{}",
                    intent
                        .ai_hits
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("、")
                ),
            ));
        }
        if intent.description_ratio >= 0.14 {
            candidates.push((
                0.58 + 0.2 * intent.description_ratio.min(1.0),
                "符合你的描述方向".to_owned(),
            ));
        }
        if has_rating {
            if let Some(top) = &values.top_positive
                && topic > 0.02
            {
                let source = self
                    .by_id
                    .get(&top.paper_id)
                    .map(|index| &self.papers[*index]);
                candidates.push((
                    0.86 * topic.min(1.0) + 0.3,
                    format!("与《{}》方向相近", display_name(source, 28)),
                ));
            }
            if let Some(top) = &values.top_negative
                && topic < -0.02
            {
                let source = self
                    .by_id
                    .get(&top.paper_id)
                    .map(|index| &self.papers[*index]);
                candidates.push((
                    0.86 * topic.abs().min(1.0) + 0.3,
                    format!("与《{}》方向相近，但你给了低分", display_name(source, 28)),
                ));
            }
            if journal_score > 0.025 {
                candidates.push((
                    0.44 + 0.2 * journal_score.min(1.0),
                    format!("偏好期刊《{journal}》"),
                ));
            } else if journal_score < -0.025 {
                candidates.push((
                    0.44 + 0.2 * journal_score.abs().min(1.0),
                    format!("较少认可期刊《{journal}》"),
                ));
            }
        }
        if tone != "negative" && explore >= 0.62 {
            if values.journal_rated == 0 {
                candidates.push((0.34 + 0.2 * explore, format!("探索较少阅读的《{journal}》")));
            } else {
                candidates.push((0.3 + 0.15 * explore, "拓展新的研究方向".to_owned()));
            }
        }
        if freshness >= 0.78 {
            candidates.push((0.25 + 0.15 * freshness, "较新发表".to_owned()));
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut reasons: Vec<String> = Vec::new();
        for (_, text) in candidates {
            if !reasons.contains(&text) {
                reasons.push(text);
            }
            if reasons.len() >= 2 {
                break;
            }
        }
        if reasons.is_empty() {
            if tone == "negative" {
                reasons.push("与低分论文方向接近".to_owned());
            } else if tone == "positive" {
                reasons.push("综合偏好推荐".to_owned());
            }
        }
        let _ = paper_id;
        (dimensions, reasons)
    }
}
