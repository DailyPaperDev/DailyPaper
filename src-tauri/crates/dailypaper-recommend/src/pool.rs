//! Pure paper-pool grouping, search matching, and sort order rules.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use dailypaper_storage::PaperRecord;

use crate::engine::RecommendationResult;
use crate::profile::normalize;

pub const POOL_SORTS: &[&str] = &[
    "published",
    "published_asc",
    "collected",
    "interest",
    "curated",
    "journal",
];
pub const DEFAULT_POOL_SORT: &str = "published";

pub fn pool_day(paper: &PaperRecord) -> &str {
    if !paper.collected_date.is_empty() {
        &paper.collected_date
    } else {
        &paper.run_date
    }
}

pub fn papers_for_day<'a>(papers: &'a [PaperRecord], day: &str) -> Vec<&'a PaperRecord> {
    papers
        .iter()
        .filter(|paper| pool_day(paper) == day)
        .collect()
}

pub fn list_days(papers: &[PaperRecord]) -> Vec<String> {
    let mut days: BTreeSet<String> = BTreeSet::new();
    for paper in papers {
        let day = pool_day(paper);
        if !day.is_empty() {
            days.insert(day.to_owned());
        }
    }
    days.into_iter().rev().collect()
}

pub fn group_ids_by_day(papers: &[PaperRecord]) -> BTreeMap<String, Vec<String>> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for paper in papers {
        grouped
            .entry(pool_day(paper).to_owned())
            .or_default()
            .push(paper.id.clone());
    }
    grouped
}

pub fn parse_query(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = raw.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '"' || ch == '“' {
            let closing = if ch == '"' { '"' } else { '”' };
            let start = index + 1;
            let mut end = start;
            while end < chars.len() && chars[end] != closing {
                end += 1;
            }
            if end < chars.len() {
                let token: String = chars[start..end].iter().collect();
                let token = token.trim().to_owned();
                if !token.is_empty() {
                    tokens.push(token);
                }
                index = end + 1;
                continue;
            }
        }
        let start = index;
        while index < chars.len() && !chars[index].is_whitespace() {
            index += 1;
        }
        let token: String = chars[start..index].iter().collect();
        let token = token.trim().to_owned();
        if !token.is_empty() {
            tokens.push(token);
        }
    }
    tokens
}

pub fn paper_text(paper: &PaperRecord) -> String {
    let links = paper
        .links
        .iter()
        .map(|link| format!("{} {}", link.label, link.url))
        .collect::<Vec<_>>()
        .join(" ");
    let journal_group = if paper.journal_group == "core" {
        "核心期刊"
    } else {
        "扩展期刊"
    };
    let parts = [
        paper.title.clone(),
        paper.journal.clone(),
        journal_group.to_owned(),
        paper.doi.clone(),
        format!("https://doi.org/{}", paper.doi),
        paper.published.clone(),
        paper.run_date.clone(),
        paper.collected_date.clone(),
        paper.method.clone(),
        paper.contribution.clone(),
        paper.data_code.clone(),
        paper.tags.join(" "),
        links,
    ];
    normalize(&parts.join(" "))
}

pub fn matches_tokens(tokens: &[String], haystack: &str) -> bool {
    if tokens.is_empty() {
        return true;
    }
    tokens
        .iter()
        .all(|token| haystack.contains(&normalize(token)))
}

fn interest_tier(paper: &PaperRecord, ratings: &BTreeMap<String, i64>) -> i64 {
    // Doubled ratings keep the 3.5 position for unrated papers exact:
    // 5 > 4 > unrated (3.5) > 3 > 2 > 1.
    match ratings.get(&paper.id).copied() {
        Some(rating) if (1..=5).contains(&rating) => rating * 2,
        _ => 7,
    }
}

fn compare_desc_str(left: &str, right: &str) -> Ordering {
    right.cmp(left)
}

pub fn sort_papers<'a>(
    pairs: Vec<(usize, &'a PaperRecord)>,
    sort: &str,
    ratings: &BTreeMap<String, i64>,
    recommendation: &RecommendationResult,
) -> Vec<&'a PaperRecord> {
    let sort_value = if POOL_SORTS.contains(&sort) {
        sort
    } else {
        DEFAULT_POOL_SORT
    };
    let mut ordered = pairs;
    match sort_value {
        "interest" => {
            let has_signal = recommendation.has_signal;
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                let tier_a = interest_tier(paper_a, ratings);
                let tier_b = interest_tier(paper_b, ratings);
                let score = |paper: &PaperRecord, tier: i64| -> f64 {
                    if has_signal && tier == 7 {
                        recommendation
                            .scores
                            .get(&paper.id)
                            .map(|score| score.score)
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    }
                };
                let score_a = score(paper_a, tier_a);
                let score_b = score(paper_b, tier_b);
                tier_b
                    .cmp(&tier_a)
                    .then_with(|| score_b.total_cmp(&score_a))
                    .then_with(|| compare_desc_str(&paper_a.run_date, &paper_b.run_date))
                    .then_with(|| order_a.cmp(order_b))
            });
        }
        "curated" => {
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                compare_desc_str(&paper_a.run_date, &paper_b.run_date)
                    .then_with(|| order_a.cmp(order_b))
            });
        }
        "collected" => {
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                compare_desc_str(pool_day(paper_a), pool_day(paper_b))
                    .then_with(|| order_a.cmp(order_b))
            });
        }
        "published_asc" => {
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                let empty_a = paper_a.published.is_empty();
                let empty_b = paper_b.published.is_empty();
                empty_a
                    .cmp(&empty_b)
                    .then_with(|| paper_a.published.cmp(&paper_b.published))
                    .then_with(|| order_a.cmp(order_b))
            });
        }
        "journal" => {
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                paper_a
                    .journal
                    .to_lowercase()
                    .cmp(&paper_b.journal.to_lowercase())
                    .then_with(|| compare_desc_str(pool_day(paper_a), pool_day(paper_b)))
                    .then_with(|| order_a.cmp(order_b))
            });
        }
        _ => {
            ordered.sort_by(|(order_a, paper_a), (order_b, paper_b)| {
                compare_desc_str(&paper_a.published, &paper_b.published)
                    .then_with(|| order_a.cmp(order_b))
            });
        }
    }
    ordered.into_iter().map(|(_, paper)| paper).collect()
}
