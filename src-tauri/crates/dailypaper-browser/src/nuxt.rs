use std::collections::{HashMap, HashSet};

use serde_json::Value as JsonValue;
use url::Url;

use crate::{
    html::clean_text,
    js_value::{JsValue, parse_js_expression, split_top_level_args},
    model::{ArticleMetadata, JournalMetadata},
};

#[derive(Debug, Default)]
pub(crate) struct FrontiersListData {
    pub articles: Vec<ArticleMetadata>,
    pub total_items: Option<u64>,
    pub journal: Option<JournalMetadata>,
}

struct FrontiersArticleData {
    article: ArticleMetadata,
    total_count: Option<u64>,
    journal_slug: Option<String>,
}

pub(crate) fn extract_frontiers_list(script: &str) -> FrontiersListData {
    let Some(environment) = frontiers_environment(script) else {
        return FrontiersListData::default();
    };
    let Some(body) = frontiers_return_body(script) else {
        return FrontiersListData::default();
    };
    let mut result = FrontiersListData {
        journal: frontiers_current_journal(script, body, &environment),
        ..FrontiersListData::default()
    };
    if let Some(total) = frontiers_property_u64(body, &environment, "totalArticles") {
        result.total_items = Some(total);
    }
    let mut seen = HashSet::new();
    collect_frontiers_articles(body, &environment, &mut result, &mut seen);
    enrich_frontiers_articles(&mut result);
    result
}

fn frontiers_return_body(script: &str) -> Option<&str> {
    let start = script
        .find("return {")
        .map(|index| index + "return ".len())
        .or_else(|| script.find("return{").map(|index| index + "return".len()))?;
    let end = find_matching_delimiter(script, start, b'{', b'}')?;
    Some(&script[start..=end])
}

fn collect_frontiers_articles(
    body: &str,
    environment: &HashMap<String, JsValue>,
    result: &mut FrontiersListData,
    seen: &mut HashSet<String>,
) {
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if matches!(byte, b'"' | b'\'' | b'`') {
            let Some(end) = skip_js_string_end(bytes, index) else {
                break;
            };
            let key = &body[index + 1..end];
            if matches!(key, "articles" | "items")
                && is_property_key_prefix(body, index)
                && let Some(array_start) = property_array_start(body, end + 1)
            {
                collect_frontiers_array(
                    body,
                    array_start,
                    key == "items",
                    environment,
                    result,
                    seen,
                );
            }
            index = end + 1;
            continue;
        }
        if is_js_identifier_start(byte) {
            let start = index;
            index += 1;
            while index < bytes.len() && is_js_identifier_continue(bytes[index]) {
                index += 1;
            }
            let key = &body[start..index];
            if matches!(key, "articles" | "items")
                && is_property_key_prefix(body, start)
                && let Some(array_start) = property_array_start(body, index)
            {
                collect_frontiers_array(
                    body,
                    array_start,
                    key == "items",
                    environment,
                    result,
                    seen,
                );
            }
            continue;
        }
        index += 1;
    }
}

fn collect_frontiers_array(
    body: &str,
    array_start: usize,
    require_article_items: bool,
    environment: &HashMap<String, JsValue>,
    result: &mut FrontiersListData,
    seen: &mut HashSet<String>,
) {
    let Some(array_end) = find_matching_delimiter(body, array_start, b'[', b']') else {
        return;
    };
    let array = &body[array_start..=array_end];
    if require_article_items && !looks_like_article_items(array) {
        return;
    }
    let value = parse_js_expression(array, Some(environment));
    let Some(items) = value.as_array() else {
        return;
    };
    for item in items {
        if let Some(parsed) = frontiers_article(item) {
            if result.total_items.is_none() {
                result.total_items = parsed.total_count;
            }
            merge_frontiers_journal(
                &mut result.journal,
                &parsed.article,
                parsed.journal_slug.as_deref(),
            );
            push_unique_article(&mut result.articles, seen, parsed.article);
        }
    }
}

fn looks_like_article_items(array: &str) -> bool {
    let mut preview_end = array.len().min(1024);
    while preview_end > 0 && !array.is_char_boundary(preview_end) {
        preview_end -= 1;
    }
    let preview = &array[..preview_end];
    preview.contains("articleId")
        || preview.contains("doi:")
        || preview.contains("\"doi\":")
        || preview.contains("'doi':")
}

fn is_property_key_prefix(body: &str, key_start: usize) -> bool {
    body.as_bytes()[..key_start]
        .iter()
        .rev()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| matches!(byte, b'{' | b','))
}

fn property_array_start(body: &str, after_key: usize) -> Option<usize> {
    let start = property_value_start(body, after_key)?;
    (body.as_bytes().get(start) == Some(&b'[')).then_some(start)
}

fn property_value_start(body: &str, after_key: usize) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut index = after_key;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        index += 1;
    }
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index += 1;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        index += 1;
    }
    Some(index)
}

fn skip_js_string_end(bytes: &[u8], quote_position: usize) -> Option<usize> {
    let quote = *bytes.get(quote_position)?;
    if !matches!(quote, b'"' | b'\'' | b'`') {
        return None;
    }
    let mut escaped = false;
    let mut index = quote_position + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn is_js_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$')
}

fn is_js_identifier_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn frontiers_environment(script: &str) -> Option<HashMap<String, JsValue>> {
    let params_start = script.find("(function(")? + "(function(".len();
    let params_end = script[params_start..].find(')')? + params_start;
    let params = script[params_start..params_end]
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if params.is_empty() {
        return None;
    }

    let mut search_end = script.len();
    while let Some(relative) = script[..search_end].rfind("}(") {
        let args_open = relative + 1;
        if let Some(args_close) = find_matching_delimiter(script, args_open, b'(', b')') {
            let args = split_top_level_args(&script[args_open + 1..args_close]);
            if args.len() == params.len() {
                return Some(
                    params
                        .into_iter()
                        .zip(args)
                        .map(|(name, raw)| (name, parse_js_expression(raw, None)))
                        .collect(),
                );
            }
        }
        search_end = relative;
    }
    None
}

fn find_matching_delimiter(
    source: &str,
    open_position: usize,
    open: u8,
    close: u8,
) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(open_position).copied() != Some(open) {
        return None;
    }
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    let mut index = open_position;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(current) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == current {
                quote = None;
            }
        } else if matches!(byte, b'"' | b'\'' | b'`') {
            quote = Some(byte);
        } else if byte == open {
            depth += 1;
        } else if byte == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn frontiers_current_journal(
    script: &str,
    body: &str,
    environment: &HashMap<String, JsValue>,
) -> Option<JournalMetadata> {
    let expression = frontiers_property_expression(body, "currentJournal")?.trim_start();
    if expression.starts_with('{') {
        return frontiers_journal_from_value(&parse_js_expression(expression, Some(environment)));
    }
    let identifier = leading_identifier(expression)?;
    let name = frontiers_assignment_string(script, environment, identifier, "name");
    let issn = frontiers_assignment_string(script, environment, identifier, "electronicISSN")
        .or_else(|| frontiers_assignment_string(script, environment, identifier, "printISSN"))
        .or_else(|| frontiers_assignment_string(script, environment, identifier, "issn"));
    let slug = frontiers_assignment_string(script, environment, identifier, "slug");
    let url = slug
        .as_deref()
        .map(frontiers_journal_url)
        .or_else(|| frontiers_assignment_string(script, environment, identifier, "url"));
    (name.is_some() || issn.is_some() || url.is_some()).then_some(JournalMetadata {
        name,
        issn,
        publisher: Some("Frontiers".to_owned()),
        url,
    })
}

fn frontiers_journal_from_value(value: &JsValue) -> Option<JournalMetadata> {
    let object = value.as_object()?;
    let name = clean_js_string(object.get("name")).or_else(|| clean_js_string(object.get("title")));
    let issn = clean_js_string(object.get("electronicISSN"))
        .or_else(|| clean_js_string(object.get("printISSN")))
        .or_else(|| clean_js_string(object.get("issn")));
    let slug = clean_js_string(object.get("slug"));
    let url = clean_js_string(object.get("url"))
        .filter(|value| Url::parse(value).is_ok())
        .or_else(|| slug.as_deref().map(frontiers_journal_url));
    (name.is_some() || issn.is_some() || url.is_some()).then_some(JournalMetadata {
        name,
        issn,
        publisher: Some("Frontiers".to_owned()),
        url,
    })
}

fn frontiers_journal_url(slug: &str) -> String {
    format!("https://www.frontiersin.org/journals/{slug}")
}

fn merge_frontiers_journal(
    target: &mut Option<JournalMetadata>,
    article: &ArticleMetadata,
    slug: Option<&str>,
) {
    let journal = target.get_or_insert_with(|| JournalMetadata {
        publisher: Some("Frontiers".to_owned()),
        ..JournalMetadata::default()
    });
    if journal.name.is_none() {
        journal.name = article.journal.clone();
    }
    if journal.issn.is_none() {
        journal.issn = article.issn.clone();
    }
    if journal.url.is_none() {
        journal.url = slug.map(frontiers_journal_url);
    }
    if journal.publisher.is_none() {
        journal.publisher = Some("Frontiers".to_owned());
    }
}

fn enrich_frontiers_articles(result: &mut FrontiersListData) {
    if result.journal.is_none()
        && let Some(first) = result.articles.first()
        && (first.journal.is_some() || first.issn.is_some())
    {
        result.journal = Some(JournalMetadata {
            name: first.journal.clone(),
            issn: first.issn.clone(),
            publisher: Some("Frontiers".to_owned()),
            url: None,
        });
    }
    let Some(journal) = result.journal.as_ref() else {
        return;
    };
    for article in &mut result.articles {
        if article.journal.is_none() {
            article.journal = journal.name.clone();
        }
        if article.issn.is_none() {
            article.issn = journal.issn.clone();
        }
        if article.publisher.is_none() {
            article.publisher = journal.publisher.clone();
        }
    }
}

fn frontiers_property_expression<'a>(body: &'a str, expected: &str) -> Option<&'a str> {
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if matches!(byte, b'"' | b'\'' | b'`') {
            let end = skip_js_string_end(bytes, index)?;
            if &body[index + 1..end] == expected
                && is_property_key_prefix(body, index)
                && let Some(value_start) = property_value_start(body, end + 1)
            {
                return Some(&body[value_start..]);
            }
            index = end + 1;
            continue;
        }
        if is_js_identifier_start(byte) {
            let start = index;
            index += 1;
            while index < bytes.len() && is_js_identifier_continue(bytes[index]) {
                index += 1;
            }
            if &body[start..index] == expected
                && is_property_key_prefix(body, start)
                && let Some(value_start) = property_value_start(body, index)
            {
                return Some(&body[value_start..]);
            }
            continue;
        }
        index += 1;
    }
    None
}

fn frontiers_property_u64(
    body: &str,
    environment: &HashMap<String, JsValue>,
    key: &str,
) -> Option<u64> {
    let expression = frontiers_property_expression(body, key)?;
    js_u64(Some(&parse_js_expression(expression, Some(environment))))
}

fn leading_identifier(source: &str) -> Option<&str> {
    let bytes = source.as_bytes();
    if !bytes
        .first()
        .is_some_and(|byte| is_js_identifier_start(*byte))
    {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && is_js_identifier_continue(bytes[end]) {
        end += 1;
    }
    Some(&source[..end])
}

fn frontiers_assignment_string(
    script: &str,
    environment: &HashMap<String, JsValue>,
    identifier: &str,
    field: &str,
) -> Option<String> {
    let prefix = format!("{identifier}.{field}");
    let mut search = 0;
    while let Some(relative) = script[search..].find(&prefix) {
        let start = search + relative;
        let preceded = script[..start].chars().next_back();
        let valid_start = preceded
            .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '.')));
        if valid_start {
            let mut after = start + prefix.len();
            let bytes = script.as_bytes();
            while bytes
                .get(after)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                after += 1;
            }
            if bytes.get(after) == Some(&b'=') && bytes.get(after + 1) != Some(&b'=') {
                let value = parse_js_expression(&script[after + 1..], Some(environment));
                return clean_js_string(Some(&value));
            }
        }
        search = start + prefix.len();
    }
    None
}

fn frontiers_article(value: &JsValue) -> Option<FrontiersArticleData> {
    let object = value.as_object()?;
    let title = clean_js_string(object.get("title"));
    let doi = clean_js_string(object.get("doi")).and_then(|value| normalize_doi(&value));
    let source_id = clean_js_string(object.get("articleId")).or_else(|| doi.clone());
    let url = clean_js_string(object.get("publicUrl"))
        .filter(|value| is_frontiers_article_url(value))
        .or_else(|| {
            doi.as_ref()
                .map(|doi| format!("https://www.frontiersin.org/articles/{doi}"))
        });
    if doi.is_none() && url.is_none() {
        return None;
    }
    let authors = object
        .get("authors")
        .and_then(JsValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let author = item.as_object()?;
                    clean_js_string(author.get("fullName")).or_else(|| {
                        let first = js_string(author.get("firstName")).unwrap_or_default();
                        let last = js_string(author.get("lastName")).unwrap_or_default();
                        let combined = clean_text(&format!("{first} {last}"));
                        (!combined.is_empty()).then_some(combined)
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let journal_object = object.get("journal");
    let journal = journal_object.and_then(|value| {
        clean_js_string(value.get("title")).or_else(|| clean_js_string(value.get("name")))
    });
    let issn = journal_object.and_then(|value| {
        clean_js_string(value.get("electronicISSN"))
            .or_else(|| clean_js_string(value.get("printISSN")))
            .or_else(|| clean_js_string(value.get("issn")))
    });
    let journal_slug = journal_object.and_then(|value| clean_js_string(value.get("slug")));
    let article_type = object
        .get("articleType")
        .and_then(|value| value.get("name"))
        .and_then(|value| clean_js_string(Some(value)));
    let abstract_text = clean_js_string(object.get("abstract"));
    let published_at = ["publishedDate", "acceptedDate", "recentDate"]
        .into_iter()
        .find_map(|key| clean_js_string(object.get(key)))
        .map(|value| normalize_published_date(&value).unwrap_or(value));
    let pdf_url = clean_js_string(object.get("pdfUrl"))
        .or_else(|| clean_js_string(object.get("pdfURL")))
        .filter(|value| {
            Url::parse(value).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
        });

    Some(FrontiersArticleData {
        total_count: js_u64(object.get("totalCount")),
        journal_slug,
        article: ArticleMetadata {
            source_id,
            title,
            authors,
            abstract_text,
            doi,
            journal,
            issn,
            publisher: Some("Frontiers".to_owned()),
            published_at,
            volume: clean_js_string(object.get("articleVolume")),
            issue: None,
            pages: None,
            language: clean_js_string(object.get("language")),
            article_type,
            keywords: Vec::new(),
            url,
            pdf_url,
        },
    })
}

fn js_u64(value: Option<&JsValue>) -> Option<u64> {
    value
        .and_then(JsValue::scalar_string)
        .and_then(|value| value.trim().parse().ok())
}

fn js_string(value: Option<&JsValue>) -> Option<String> {
    value.and_then(JsValue::scalar_string)
}

fn clean_js_string(value: Option<&JsValue>) -> Option<String> {
    js_string(value)
        .map(|value| clean_text(&value))
        .filter(|value| !value.is_empty())
}

fn normalize_doi(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    let candidate = if lower.starts_with("https://doi.org/") {
        &trimmed["https://doi.org/".len()..]
    } else if lower.starts_with("http://doi.org/") {
        &trimmed["http://doi.org/".len()..]
    } else if lower.starts_with("doi:") {
        &trimmed["doi:".len()..]
    } else {
        trimmed
    }
    .trim()
    .trim_end_matches(['.', ',', ';']);
    candidate.starts_with("10.").then(|| candidate.to_owned())
}

pub(crate) fn normalize_published_date(value: &str) -> Option<String> {
    let cleaned = clean_text(value);
    if cleaned.is_empty() {
        return None;
    }
    if let Some((year, month, day)) = parse_leading_numeric_date(&cleaned) {
        return format_valid_date(year, month, day);
    }
    let month = find_month_name(&cleaned)?;
    let mut year = None;
    let mut day = None;
    let bytes = cleaned.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let digits = &cleaned[start..index];
        if digits.len() == 4 {
            year = digits.parse::<u32>().ok();
        } else if digits.len() <= 2 && day.is_none() {
            let parsed = digits.parse::<u32>().ok()?;
            if (1..=31).contains(&parsed) {
                day = Some(parsed);
            }
        }
    }
    format_valid_date(year?, month, day.unwrap_or(1))
}

fn parse_leading_numeric_date(value: &str) -> Option<(u32, u32, u32)> {
    let bytes = value.as_bytes();
    if bytes.len() < 6
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !matches!(bytes[4], b'-' | b'/')
    {
        return None;
    }
    let year = value[..4].parse::<u32>().ok()?;
    let mut index = 5;
    let month_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() && index - month_start < 2 {
        index += 1;
    }
    if index == month_start {
        return None;
    }
    let month = value[month_start..index].parse::<u32>().ok()?;
    let day = if bytes
        .get(index)
        .is_some_and(|byte| matches!(byte, b'-' | b'/'))
    {
        index += 1;
        let day_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() && index - day_start < 2 {
            index += 1;
        }
        if index == day_start {
            1
        } else {
            value[day_start..index].parse::<u32>().ok()?
        }
    } else {
        1
    };
    Some((year, month, day))
}

fn find_month_name(value: &str) -> Option<u32> {
    const MONTHS: [(&str, u32); 12] = [
        ("jan", 1),
        ("feb", 2),
        ("mar", 3),
        ("apr", 4),
        ("may", 5),
        ("jun", 6),
        ("jul", 7),
        ("aug", 8),
        ("sep", 9),
        ("oct", 10),
        ("nov", 11),
        ("dec", 12),
    ];
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_alphabetic() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
            index += 1;
        }
        if index - start >= 3 {
            let prefix = value[start..start + 3].to_ascii_lowercase();
            if let Some((_, month)) = MONTHS.iter().find(|(name, _)| *name == prefix) {
                return Some(*month);
            }
        }
    }
    None
}

fn format_valid_date(year: u32, month: u32, day: u32) -> Option<String> {
    if !(1..=12).contains(&month) || !(1..=9999).contains(&year) || day == 0 {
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
    (day <= max_day).then(|| format!("{year:04}-{month:02}-{day:02}"))
}

fn is_frontiers_article_url(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    let host_matches = url.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("www.frontiersin.org")
            || host.eq_ignore_ascii_case("frontiersin.org")
    });
    if !matches!(url.scheme(), "http" | "https") || !host_matches {
        return false;
    }
    let mut segments = url.path().split('/').filter(|segment| !segment.is_empty());
    while let Some(segment) = segments.next() {
        if segment.eq_ignore_ascii_case("articles") {
            return segments.next().is_some_and(|doi| doi.starts_with("10."));
        }
    }
    false
}

#[derive(Debug, Default)]
pub(crate) struct MdpiListData {
    pub articles: Vec<ArticleMetadata>,
    pub total_items: Option<u64>,
    pub journal: Option<JournalMetadata>,
}

pub(crate) fn extract_mdpi_list(script: &str) -> MdpiListData {
    let Ok(data) = serde_json::from_str::<Vec<JsonValue>>(script.trim()) else {
        return MdpiListData::default();
    };
    let Some(state) = mdpi_state(&data) else {
        return MdpiListData::default();
    };
    let mut result = MdpiListData {
        journal: mdpi_journal_from_state(&data, state),
        ..MdpiListData::default()
    };
    let mut seen = HashSet::new();
    for (key, value) in state {
        if !key.to_ascii_lowercase().contains("articles") {
            continue;
        }
        let Some(container) = deref_value(&data, value).and_then(JsonValue::as_object) else {
            continue;
        };
        if result.total_items.is_none() {
            result.total_items =
                mdpi_u64(&data, container, "count").or_else(|| mdpi_u64(&data, container, "total"));
        }
        for section in mdpi_article_sections(&data, container) {
            for raw in section {
                if let Some(article) = mdpi_article(&data, raw) {
                    push_unique_article(&mut result.articles, &mut seen, article);
                }
            }
        }
    }
    if result.total_items.is_none() {
        result.total_items = mdpi_journal_total_items(&data, state);
    }
    if let Some(article_journal) = mdpi_journal_from_articles(&result.articles) {
        if let Some(journal) = result.journal.as_mut() {
            journal.merge_missing_from(&article_journal);
        } else {
            result.journal = Some(article_journal);
        }
    }
    if let Some(journal) = result.journal.as_ref() {
        for article in &mut result.articles {
            if article.journal.is_none() {
                article.journal = journal.name.clone();
            }
            if article.issn.is_none() {
                article.issn = journal.issn.clone();
            }
            if article.publisher.is_none() {
                article.publisher = journal.publisher.clone();
            }
        }
    }
    result
}

pub(crate) fn extract_mdpi_journal(script: &str) -> Option<JournalMetadata> {
    let data = serde_json::from_str::<Vec<JsonValue>>(script.trim()).ok()?;
    let state = mdpi_state(&data)?;
    mdpi_journal_from_state(&data, state)
}

fn mdpi_journal_from_state(
    data: &[JsonValue],
    state: &serde_json::Map<String, JsonValue>,
) -> Option<JournalMetadata> {
    let mut result = JournalMetadata {
        publisher: Some("MDPI".to_owned()),
        ..JournalMetadata::default()
    };
    for (key, value) in state {
        if !key.starts_with("journal-base-") && !key.starts_with("journal-header-simple-") {
            continue;
        }
        let Some(container) = deref_value(data, value).and_then(JsonValue::as_object) else {
            continue;
        };
        let journal = container
            .get("journal")
            .and_then(|value| deref_value(data, value))
            .and_then(JsonValue::as_object)
            .unwrap_or(container);
        let name_object = journal
            .get("name")
            .and_then(|value| deref_value(data, value))
            .and_then(JsonValue::as_object);
        let name = name_object
            .and_then(|name| {
                mdpi_text(data, name, "full")
                    .or_else(|| mdpi_text(data, name, "system"))
                    .or_else(|| mdpi_text(data, name, "short"))
            })
            .or_else(|| mdpi_text(data, journal, "name"));
        let system = name_object
            .and_then(|name| mdpi_text(data, name, "system"))
            .or_else(|| mdpi_text(data, journal, "slug"));
        let issn = mdpi_text(data, journal, "issn");
        if result.name.is_none() {
            result.name = name;
        }
        if result.issn.is_none() {
            result.issn = issn;
        }
        if result.url.is_none() {
            result.url = system.map(|slug| format!("https://www.mdpi.com/journal/{slug}"));
        }
        if result.name.is_some() && result.issn.is_some() && result.url.is_some() {
            break;
        }
    }
    (result.name.is_some() || result.issn.is_some()).then_some(result)
}

fn mdpi_journal_total_items(
    data: &[JsonValue],
    state: &serde_json::Map<String, JsonValue>,
) -> Option<u64> {
    for (key, value) in state {
        if !key.starts_with("journal-base-") && !key.starts_with("journal-header-simple-") {
            continue;
        }
        let Some(container) = deref_value(data, value).and_then(JsonValue::as_object) else {
            continue;
        };
        let journal = container
            .get("journal")
            .and_then(|value| deref_value(data, value))
            .and_then(JsonValue::as_object)
            .unwrap_or(container);
        if let Some(total) = mdpi_u64(data, journal, "totalArticles")
            .or_else(|| mdpi_u64(data, container, "totalArticles"))
        {
            return Some(total);
        }
    }
    None
}

fn mdpi_journal_from_articles(articles: &[ArticleMetadata]) -> Option<JournalMetadata> {
    let first = articles
        .iter()
        .find(|article| article.journal.is_some() || article.issn.is_some())?;
    Some(JournalMetadata {
        name: first.journal.clone(),
        issn: first.issn.clone(),
        publisher: first.publisher.clone(),
        url: None,
    })
}

fn mdpi_state(data: &[JsonValue]) -> Option<&serde_json::Map<String, JsonValue>> {
    let root = data.first()?.as_object()?;
    deref_value(data, root.get("data")?)?.as_object()
}

fn mdpi_article_sections<'a>(
    data: &'a [JsonValue],
    container: &'a serde_json::Map<String, JsonValue>,
) -> Vec<&'a [JsonValue]> {
    const PREFERRED_KEYS: [&str; 4] = ["articles", "latest", "highlyAccessed", "featured"];
    let mut sections = Vec::new();
    for key in PREFERRED_KEYS {
        if let Some(section) = container
            .get(key)
            .and_then(|value| mdpi_article_section(data, value))
        {
            sections.push(section);
        }
    }
    for (key, value) in container {
        if PREFERRED_KEYS.contains(&key.as_str()) {
            continue;
        }
        if let Some(section) = mdpi_article_section(data, value) {
            sections.push(section);
        }
    }
    sections
}

fn mdpi_article_section<'a>(
    data: &'a [JsonValue],
    value: &'a JsonValue,
) -> Option<&'a [JsonValue]> {
    let items = deref_value(data, value)?.as_array()?;
    let first = deref_value(data, items.first()?)?.as_object()?;
    let looks_like_article = first.contains_key("title")
        && ["reference", "doi", "identifier", "contentType"]
            .iter()
            .any(|key| first.contains_key(*key));
    looks_like_article.then_some(items)
}

fn mdpi_article(data: &[JsonValue], raw: &JsonValue) -> Option<ArticleMetadata> {
    let article = deref_value(data, raw)?.as_object()?;
    let title = mdpi_text(data, article, "title");
    let reference = article
        .get("reference")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_object);
    let doi = reference
        .and_then(|reference| mdpi_text(data, reference, "doi"))
        .or_else(|| mdpi_text(data, article, "doi"))
        .and_then(|value| normalize_doi(&value));
    if title.is_none() && doi.is_none() {
        return None;
    }
    let source_id = mdpi_text(data, article, "id").or_else(|| doi.clone());
    let volume = mdpi_text(data, article, "volume");
    let issue = mdpi_text(data, article, "issue");
    let identifier = mdpi_text(data, article, "identifier");
    let journal = article
        .get("journal")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_object);
    let issn = journal.and_then(|journal| mdpi_text(data, journal, "issn"));
    let journal_name = journal
        .and_then(|journal| journal.get("name"))
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_object)
        .and_then(|name| {
            mdpi_text(data, name, "full")
                .or_else(|| mdpi_text(data, name, "system"))
                .or_else(|| mdpi_text(data, name, "short"))
        })
        .or_else(|| journal.and_then(|journal| mdpi_text(data, journal, "name")));
    let authors = article
        .get("authors")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_array)
        .map(|authors| {
            authors
                .iter()
                .filter_map(|author| {
                    let author = deref_value(data, author)?;
                    if let Some(name) = author.as_str() {
                        let cleaned = clean_text(name);
                        return (!cleaned.is_empty()).then_some(cleaned);
                    }
                    mdpi_text(data, author.as_object()?, "name")
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let abstract_text = mdpi_text(data, article, "fullAbstract")
        .or_else(|| mdpi_text(data, article, "shortAbstract"));
    let keywords = mdpi_keywords(data, article);
    let url = match (
        issn.as_deref(),
        volume.as_deref(),
        issue.as_deref(),
        identifier.as_deref(),
    ) {
        (Some(issn), Some(volume), Some(issue), Some(identifier)) => Some(format!(
            "https://www.mdpi.com/{issn}/{volume}/{issue}/{identifier}"
        )),
        _ => None,
    };
    let pdf_url = (mdpi_bool(data, article, "pdfExists") != Some(false))
        .then(|| url.as_ref().map(|url| format!("{url}/pdf")))
        .flatten();
    let published_at = mdpi_text(data, article, "pubdate")
        .map(|value| normalize_published_date(&value).unwrap_or(value));

    Some(ArticleMetadata {
        source_id,
        title,
        authors,
        abstract_text,
        doi,
        journal: journal_name,
        issn,
        publisher: Some("MDPI".to_owned()),
        published_at,
        volume,
        issue,
        pages: identifier,
        language: mdpi_text(data, article, "language"),
        article_type: mdpi_text(data, article, "contentType"),
        keywords,
        url,
        pdf_url,
    })
}

fn mdpi_keywords(data: &[JsonValue], article: &serde_json::Map<String, JsonValue>) -> Vec<String> {
    let mut keywords = Vec::new();
    if let Some(items) = article
        .get("keywords")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_array)
    {
        for item in items {
            push_mdpi_keyword(data, item, &mut keywords);
        }
    }
    if let Some(items) = article
        .get("taxonomyConcepts")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_array)
    {
        for item in items {
            let Some(item) = deref_value(data, item).and_then(JsonValue::as_object) else {
                continue;
            };
            if let Some(name) =
                mdpi_text(data, item, "conceptName").or_else(|| mdpi_text(data, item, "name"))
            {
                push_keyword_value(&mut keywords, name);
            }
        }
    }
    if let Some(items) = article
        .get("labels")
        .and_then(|value| deref_value(data, value))
        .and_then(JsonValue::as_array)
    {
        for item in items {
            let Some(item) = deref_value(data, item).and_then(JsonValue::as_object) else {
                continue;
            };
            let is_keyword = mdpi_text(data, item, "type")
                .is_some_and(|kind| kind.to_ascii_lowercase().contains("keyword"));
            if is_keyword && let Some(name) = mdpi_text(data, item, "name") {
                push_keyword_value(&mut keywords, name);
            }
        }
    }
    keywords
}

fn push_mdpi_keyword(data: &[JsonValue], raw: &JsonValue, keywords: &mut Vec<String>) {
    let Some(value) = deref_value(data, raw) else {
        return;
    };
    let keyword = match value {
        JsonValue::String(value) => Some(clean_text(value)),
        JsonValue::Object(object) => mdpi_text(data, object, "name"),
        _ => None,
    };
    if let Some(keyword) = keyword {
        push_keyword_value(keywords, keyword);
    }
}

fn push_keyword_value(keywords: &mut Vec<String>, value: String) {
    if !value.is_empty()
        && !keywords
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&value))
    {
        keywords.push(value);
    }
}

fn mdpi_text(
    data: &[JsonValue],
    object: &serde_json::Map<String, JsonValue>,
    key: &str,
) -> Option<String> {
    let value = deref_value(data, object.get(key)?)?;
    let raw = match value {
        JsonValue::String(value) => value.clone(),
        JsonValue::Number(value) => value.to_string(),
        _ => return None,
    };
    let cleaned = clean_text(&raw);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn mdpi_u64(
    data: &[JsonValue],
    object: &serde_json::Map<String, JsonValue>,
    key: &str,
) -> Option<u64> {
    match deref_value(data, object.get(key)?)? {
        JsonValue::Number(value) => value.as_u64(),
        JsonValue::String(value) => value.trim().parse().ok(),
        _ => None,
    }
}

fn mdpi_bool(
    data: &[JsonValue],
    object: &serde_json::Map<String, JsonValue>,
    key: &str,
) -> Option<bool> {
    match deref_value(data, object.get(key)?)? {
        JsonValue::Bool(value) => Some(*value),
        JsonValue::Number(value) => value.as_u64().map(|value| value != 0),
        _ => None,
    }
}

fn deref_value<'a>(data: &'a [JsonValue], value: &'a JsonValue) -> Option<&'a JsonValue> {
    let item = if let Some(index) = value
        .as_u64()
        .and_then(|number| usize::try_from(number).ok())
    {
        match data.get(index) {
            Some(item) => item,
            None => return Some(value),
        }
    } else {
        value
    };
    if let Some(unwrapped) = unwrap_nuxt_wrapper(data, item, 0) {
        Some(unwrapped)
    } else {
        Some(item)
    }
}

fn unwrap_nuxt_wrapper<'a>(
    data: &'a [JsonValue],
    value: &'a JsonValue,
    depth: usize,
) -> Option<&'a JsonValue> {
    if depth > 8 {
        return Some(value);
    }
    let array = value.as_array()?;
    let marker = array.first()?.as_str()?;
    if !matches!(
        marker,
        "ShallowReactive" | "Reactive" | "Ref" | "ShallowRef" | "Set" | "Map"
    ) {
        return None;
    }
    let pointer = array.get(1)?.as_u64()?;
    let item = data.get(usize::try_from(pointer).ok()?)?;
    if let Some(nested) = unwrap_nuxt_wrapper(data, item, depth + 1) {
        Some(nested)
    } else {
        Some(item)
    }
}

fn push_unique_article(
    articles: &mut Vec<ArticleMetadata>,
    seen: &mut HashSet<String>,
    article: ArticleMetadata,
) -> bool {
    let key = article
        .doi
        .clone()
        .or_else(|| article.url.clone())
        .or_else(|| article.title.clone())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if key.is_empty() || !seen.insert(key) {
        return false;
    }
    articles.push(article);
    true
}
