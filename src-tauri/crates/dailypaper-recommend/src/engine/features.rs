//! Text feature extraction and date parsing helpers for the recommendation engine.

use std::collections::BTreeMap;

use dailypaper_storage::PaperRecord;

use crate::profile::normalize;

#[derive(Clone, Copy)]
pub(super) struct SimpleDate(pub(super) i64);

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

pub(super) fn parse_date(value: &str) -> Option<SimpleDate> {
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
    } else if w.len() > 4 && (w.ends_with("ed") || w.ends_with("es")) {
        w.truncate(w.len() - 2);
    } else if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
        w.truncate(w.len() - 1);
    }
    w
}

pub(super) fn add_text_features(target: &mut BTreeMap<String, f64>, text: &str, weight: f64) {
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

pub(super) fn raw_features(paper: &PaperRecord) -> BTreeMap<String, f64> {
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
