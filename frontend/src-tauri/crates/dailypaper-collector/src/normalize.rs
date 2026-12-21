//! Pure normalization helpers: stable ids, DOI/title keys, dates and tags.

use std::collections::BTreeSet;

use sha1::{Digest, Sha1};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::{
    models::TagRule,
    text::{clean_text, html_to_text},
};

const DOI_PREFIXES: [&str; 4] = [
    "https://dx.doi.org/",
    "http://dx.doi.org/",
    "https://doi.org/",
    "http://doi.org/",
];

pub fn normalize_doi(value: &str) -> String {
    let mut text = clean_text(value);
    let lowered = text.to_ascii_lowercase();
    for prefix in DOI_PREFIXES {
        if lowered.starts_with(prefix) {
            text = text[prefix.len()..].to_owned();
            break;
        }
    }
    if text.to_ascii_lowercase().starts_with("doi:") {
        text = text[4..].trim_start().to_owned();
    }
    text.trim()
        .trim_end_matches(['.', ',', ';'])
        .trim()
        .to_lowercase()
}

pub fn normalize_title(value: &str) -> String {
    let text = clean_text(value);
    let mut output = String::new();
    for ch in text.nfkd() {
        if is_combining_mark(ch) {
            continue;
        }
        for lower in ch.to_lowercase() {
            if lower.is_ascii_alphanumeric() {
                output.push(lower);
            } else {
                output.push(' ');
            }
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn dedup_keys(doi: &str, title: &str) -> Vec<String> {
    let mut keys = BTreeSet::new();
    let normalized_doi = normalize_doi(doi);
    let normalized_title = normalize_title(title);
    if !normalized_doi.is_empty() {
        keys.insert(format!("doi:{normalized_doi}"));
    }
    if !normalized_title.is_empty() {
        keys.insert(format!("title:{normalized_title}"));
    }
    keys.into_iter().collect()
}

pub fn make_paper_id(doi: &str, title: &str, _source: &str, source_id: &str) -> String {
    let seed = if !normalize_doi(doi).is_empty() {
        normalize_doi(doi)
    } else if !clean_text(source_id).is_empty() {
        clean_text(source_id)
    } else {
        normalize_title(title)
    };
    let digest = Sha1::digest(seed.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("pool-{}", &digest[..12])
}

pub fn auto_tags(text: &str, rules: &[TagRule], limit: usize, fallback: &str) -> Vec<String> {
    let lowered = clean_text(text).to_lowercase();
    let mut tags: Vec<String> = Vec::new();
    for rule in rules {
        let tag = clean_text(&rule.tag);
        if tag.is_empty() || tags.iter().any(|existing| existing == &tag) {
            continue;
        }
        let matched = rule.keywords.iter().any(|keyword| {
            let keyword = clean_text(keyword).to_lowercase();
            !keyword.is_empty() && lowered.contains(&keyword)
        });
        if matched {
            tags.push(tag);
            if tags.len() >= limit {
                break;
            }
        }
    }
    if tags.is_empty() && !clean_text(fallback).is_empty() {
        tags.push(clean_text(fallback));
    }
    tags
}

pub fn parse_date(value: &str) -> String {
    let text = clean_text(value);
    if text.is_empty() {
        return String::new();
    }
    let bytes = text.as_bytes();
    for start in 0..bytes.len() {
        if start + 4 > bytes.len() || !bytes[start].is_ascii_digit() {
            continue;
        }
        if !bytes[start..start + 4].iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(year) = text[start..start + 4].parse::<u32>() else {
            continue;
        };
        let mut rest = &text[start + 4..];
        let month = take_component(&mut rest).unwrap_or(1);
        let day = take_component(&mut rest).unwrap_or(1);
        return valid_date(year, month, day).unwrap_or_default();
    }
    String::new()
}

fn take_component<'a>(rest: &mut &'a str) -> Option<u32> {
    if let Some(stripped) = rest.strip_prefix(['-', '/']) {
        *rest = stripped;
    }
    let digits: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .take(2)
        .collect();
    if digits.is_empty() {
        return None;
    }
    *rest = &rest[digits.len()..];
    digits.parse().ok()
}

fn valid_date(year: u32, month: u32, day: u32) -> Option<String> {
    if !(1..=12).contains(&month) || !(1..=9999).contains(&year) {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=max_day).contains(&day) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

pub fn require_abstract(value: &str, minimum: usize) -> String {
    let text = html_to_text(value);
    if text.chars().count() >= minimum {
        text
    } else {
        String::new()
    }
}
