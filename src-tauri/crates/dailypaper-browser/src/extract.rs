use std::collections::HashSet;

use serde_json::Value as JsonValue;
use url::Url;

use crate::{
    BrowserError,
    html::{HtmlDocument, clean_text, parse_html},
    model::{ArticleLink, ArticleMetadata, JournalMetadata, PageExtraction, PageMode},
    nuxt,
    publishers::{BrowserAccessConfig, PublisherId, PublisherPolicy, RobotsMode, publisher_policy},
};

pub fn extract_page(
    publisher: PublisherId,
    mode: PageMode,
    final_url: &str,
    html: &str,
) -> Result<PageExtraction, BrowserError> {
    extract_page_with_access(
        publisher,
        mode,
        final_url,
        html,
        &BrowserAccessConfig::enforce(),
    )
}

pub fn extract_page_with_access(
    publisher: PublisherId,
    mode: PageMode,
    final_url: &str,
    html: &str,
    access: &BrowserAccessConfig,
) -> Result<PageExtraction, BrowserError> {
    let policy = publisher_policy(publisher);
    if access.robots_mode() == RobotsMode::Enforce {
        policy.ensure_automated_access()?;
    }
    let document_url = Url::parse(final_url)?;
    access.ensure_url_access(policy, &document_url)?;
    let document = parse_html(html);
    let link_base = document
        .base_href
        .as_deref()
        .and_then(|href| document_url.join(href).ok())
        .unwrap_or_else(|| document_url.clone());

    let mut json_ld_articles = Vec::new();
    let mut json_ld_journals = Vec::new();
    for raw in &document.json_ld {
        if let Ok(value) = serde_json::from_str::<JsonValue>(raw) {
            collect_json_ld(&value, &mut json_ld_articles, &mut json_ld_journals);
        }
    }

    let canonical_url = link_href(&document, "canonical")
        .and_then(|href| document_url.join(&href).ok())
        .map(|url| url.to_string());
    let language = meta_first(&document, "citation_language")
        .or_else(|| meta_first(&document, "dc.language"))
        .or_else(|| document.lang.clone());
    let mut extraction = PageExtraction {
        title: document
            .title
            .clone()
            .or_else(|| meta_first(&document, "og:title")),
        canonical_url: canonical_url.clone(),
        language: language.clone(),
        journal: json_ld_journals.first().cloned(),
        article: None,
        articles: Vec::new(),
        links: Vec::new(),
        next_page_url: None,
        total_items: None,
    };

    if mode == PageMode::Journal
        && let Some(mut journal) = document
            .nuxt_data_json
            .as_deref()
            .and_then(nuxt::extract_mdpi_journal)
    {
        merge_journal(&mut extraction.journal, &mut journal);
    }

    let mut article = article_from_meta(&document, &document_url, &link_base);
    if let Some(json_ld_article) = json_ld_articles.first() {
        article.merge_missing_from(json_ld_article);
    }
    if let Some(journal) = extraction.journal.as_ref() {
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
    if let Some(language) = extraction.language.clone()
        && article.language.is_none()
    {
        article.language = Some(language);
    }
    if article.publisher.is_none() {
        article.publisher = Some(policy.display_name.to_owned());
    }
    if mode == PageMode::Article && article.is_meaningful() {
        extraction.article = Some(article);
    }

    if mode == PageMode::Journal && extraction.journal.is_none() {
        let name = meta_first(&document, "citation_journal_title")
            .or_else(|| meta_first(&document, "prism.publicationname"));
        let issn =
            meta_first(&document, "citation_issn").or_else(|| meta_first(&document, "prism.issn"));
        if name.is_some() || issn.is_some() {
            extraction.journal = Some(JournalMetadata {
                name,
                issn,
                publisher: meta_first(&document, "citation_publisher"),
                url: canonical_url.clone(),
            });
        }
    }

    if mode == PageMode::List {
        match publisher {
            PublisherId::Frontiers => {
                let frontiers = document
                    .nuxt_payload_script
                    .as_deref()
                    .map(nuxt::extract_frontiers_list)
                    .unwrap_or_default();
                extraction.articles = frontiers.articles;
                extraction.total_items = frontiers.total_items;
                if let Some(mut journal) = frontiers.journal {
                    merge_journal(&mut extraction.journal, &mut journal);
                }
            }
            PublisherId::Mdpi => {
                let mdpi = document
                    .nuxt_data_json
                    .as_deref()
                    .map(nuxt::extract_mdpi_list)
                    .unwrap_or_default();
                extraction.articles = mdpi.articles;
                extraction.total_items = mdpi.total_items;
                if let Some(mut journal) = mdpi.journal {
                    merge_journal(&mut extraction.journal, &mut journal);
                }
            }
            _ => {}
        };
        if let Some(first) = extraction.articles.first() {
            let mut fallback = JournalMetadata {
                name: first.journal.clone(),
                issn: first.issn.clone(),
                publisher: first.publisher.clone(),
                url: None,
            };
            if fallback.name.is_some() || fallback.issn.is_some() {
                merge_journal(&mut extraction.journal, &mut fallback);
            }
        }
        if let Some(journal) = extraction.journal.as_mut()
            && journal.publisher.is_none()
        {
            journal.publisher = Some(policy.display_name.to_owned());
        }
        if let Some(journal) = extraction.journal.as_ref() {
            enrich_articles_from_journal(&mut extraction.articles, journal);
        }
        extraction.links = extract_article_links(publisher, &document, &link_base, access);
        extraction.next_page_url = next_page_url_from_document(
            publisher,
            &document,
            &document_url,
            &link_base,
            policy,
            access,
        );
    }

    if let Some(journal) = extraction.journal.as_mut()
        && journal.publisher.is_none()
    {
        journal.publisher = Some(policy.display_name.to_owned());
    }

    Ok(extraction)
}

fn next_page_url_from_document(
    publisher: PublisherId,
    document: &HtmlDocument,
    document_url: &Url,
    link_base: &Url,
    policy: &PublisherPolicy,
    access: &BrowserAccessConfig,
) -> Option<String> {
    if let Some(href) = link_href(document, "next")
        && let Ok(next) = link_base.join(href.trim())
        && let Some(validated) = validate_next_page_url(next, document_url, policy, access)
    {
        return Some(validated);
    }
    validate_next_page_url(
        continuation_url(publisher, document, link_base)?,
        document_url,
        policy,
        access,
    )
}

fn validate_next_page_url(
    mut next: Url,
    document_url: &Url,
    policy: &PublisherPolicy,
    access: &BrowserAccessConfig,
) -> Option<String> {
    if !matches!(next.scheme(), "http" | "https") {
        return None;
    }
    next.set_fragment(None);
    let mut current = document_url.clone();
    current.set_fragment(None);
    if next == current {
        return None;
    }
    access.ensure_url_access(policy, &next).ok()?;
    Some(next.to_string())
}

fn continuation_url(
    publisher: PublisherId,
    document: &HtmlDocument,
    link_base: &Url,
) -> Option<Url> {
    for anchor in &document.anchors {
        let Some(url) = resolve_link(link_base, &anchor.href) else {
            continue;
        };
        let label = normalized_anchor_label(&anchor.text);
        if label.is_empty() {
            continue;
        }
        let path = url.path().trim_end_matches('/');
        let matches = match publisher {
            PublisherId::Mdpi => {
                let search_continuation = path == "/search"
                    && (label == "more articles"
                        || label == "more results"
                        || label == "next"
                        || label == "next page"
                        || label.starts_with("more articles "));
                let recent_continuation = path.ends_with("/most-recent")
                    && label.starts_with("see all")
                    && label.contains("most recent");
                search_continuation || recent_continuation
            }
            PublisherId::Frontiers => {
                let article_list = path.ends_with("/articles");
                let see_all = article_list && label.starts_with("see all");
                let next = article_list
                    && matches!(
                        label.as_str(),
                        "next" | "next page" | "older" | "older articles"
                    );
                see_all || next
            }
            _ => false,
        };
        if matches {
            return Some(url);
        }
    }
    None
}

fn normalized_anchor_label(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn enrich_articles_from_journal(articles: &mut [ArticleMetadata], journal: &JournalMetadata) {
    for article in articles {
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

fn merge_journal(target: &mut Option<JournalMetadata>, fallback: &mut JournalMetadata) {
    let Some(target) = target else {
        *target = Some(fallback.clone());
        return;
    };
    if target.name.is_none() {
        target.name = fallback.name.take();
    }
    if target.issn.is_none() {
        target.issn = fallback.issn.take();
    }
    if target.publisher.is_none() {
        target.publisher = fallback.publisher.take();
    }
    if target.url.is_none() {
        target.url = fallback.url.take();
    }
}

fn article_from_meta(
    document: &HtmlDocument,
    document_url: &Url,
    link_base: &Url,
) -> ArticleMetadata {
    let title = meta_first(document, "citation_title")
        .or_else(|| meta_first(document, "dc.title"))
        .or_else(|| meta_first(document, "og:title"));
    let mut authors = meta_all(document, "citation_author");
    if authors.is_empty() {
        authors = meta_all(document, "dc.creator");
    }
    if authors.is_empty() {
        for value in meta_all(document, "citation_authors") {
            authors.extend(
                value
                    .split(';')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    authors = dedupe_values(authors);

    let strong_article = title.is_some()
        || meta_first(document, "citation_doi").is_some()
        || meta_first(document, "citation_journal_title").is_some();
    let abstract_text = meta_first(document, "citation_abstract")
        .or_else(|| meta_first(document, "dc.description"))
        .or_else(|| {
            strong_article
                .then(|| meta_first(document, "description"))
                .flatten()
        });
    let doi = meta_first(document, "citation_doi")
        .or_else(|| meta_first(document, "prism.doi"))
        .and_then(|value| normalize_doi(&value))
        .or_else(|| {
            meta_all(document, "dc.identifier")
                .into_iter()
                .find_map(|value| normalize_doi(&value))
        });
    let source_id = meta_first(document, "citation_id").or_else(|| doi.clone());
    let journal = meta_first(document, "citation_journal_title")
        .or_else(|| meta_first(document, "prism.publicationname"));
    let issn = meta_first(document, "citation_issn")
        .or_else(|| meta_first(document, "prism.issn"))
        .or_else(|| meta_first(document, "prism.eissn"));
    let publisher_name =
        meta_first(document, "citation_publisher").or_else(|| meta_first(document, "dc.publisher"));
    let published_at = meta_first(document, "citation_online_date")
        .or_else(|| meta_first(document, "citation_publication_date"))
        .or_else(|| meta_first(document, "citation_date"))
        .or_else(|| meta_first(document, "prism.publicationdate"))
        .or_else(|| meta_first(document, "dc.date"))
        .map(|value| nuxt::normalize_published_date(&value).unwrap_or(value));
    let volume =
        meta_first(document, "citation_volume").or_else(|| meta_first(document, "prism.volume"));
    let issue = meta_first(document, "citation_issue")
        .or_else(|| meta_first(document, "prism.issue"))
        .or_else(|| meta_first(document, "prism.number"));
    let pages = pages_from_meta(document);
    let language = meta_first(document, "citation_language")
        .or_else(|| meta_first(document, "dc.language"))
        .or_else(|| document.lang.clone());
    let article_type =
        meta_first(document, "citation_article_type").or_else(|| meta_first(document, "dc.type"));
    let keywords = keywords_from_meta(document);
    let url = link_href(document, "canonical")
        .and_then(|href| document_url.join(&href).ok())
        .or_else(|| {
            meta_first(document, "citation_abstract_html_url")
                .and_then(|value| Url::parse(&value).ok())
        })
        .or_else(|| {
            meta_first(document, "citation_fulltext_html_url")
                .and_then(|value| Url::parse(&value).ok())
        })
        .or_else(|| meta_first(document, "og:url").and_then(|value| Url::parse(&value).ok()))
        .unwrap_or_else(|| document_url.clone());
    let pdf_url = meta_first(document, "citation_pdf_url")
        .and_then(|value| link_base.join(&value).ok())
        .map(|url| url.to_string());

    ArticleMetadata {
        source_id,
        title,
        authors,
        abstract_text,
        doi,
        journal,
        issn,
        publisher: publisher_name,
        published_at,
        volume,
        issue,
        pages,
        language,
        article_type,
        keywords,
        url: Some(url.to_string()),
        pdf_url,
    }
}

fn pages_from_meta(document: &HtmlDocument) -> Option<String> {
    if let Some(pages) = meta_first(document, "citation_pages") {
        return Some(pages);
    }
    let first = meta_first(document, "citation_firstpage")
        .or_else(|| meta_first(document, "prism.startingpage"));
    let last = meta_first(document, "citation_lastpage")
        .or_else(|| meta_first(document, "prism.endingpage"));
    match (first, last) {
        (Some(first), Some(last)) if first != last => Some(format!("{first}-{last}")),
        (Some(first), _) => Some(first),
        (None, Some(last)) => Some(last),
        (None, None) => None,
    }
}

fn collect_json_ld(
    value: &JsonValue,
    articles: &mut Vec<ArticleMetadata>,
    journals: &mut Vec<JournalMetadata>,
) {
    match value {
        JsonValue::Array(items) => {
            for item in items {
                collect_json_ld(item, articles, journals);
            }
        }
        JsonValue::Object(map) => {
            let types = json_types(map.get("@type"));
            if types.iter().any(|kind| {
                matches!(
                    kind.as_str(),
                    "ScholarlyArticle"
                        | "Article"
                        | "NewsArticle"
                        | "Report"
                        | "MedicalScholarlyArticle"
                )
            }) {
                articles.push(article_from_json_ld(map));
            }
            if types
                .iter()
                .any(|kind| matches!(kind.as_str(), "Periodical" | "Journal"))
            {
                journals.push(journal_from_json_ld(map));
            }
            if let Some(graph) = map.get("@graph") {
                collect_json_ld(graph, articles, journals);
            }
        }
        _ => {}
    }
}

fn article_from_json_ld(map: &serde_json::Map<String, JsonValue>) -> ArticleMetadata {
    let title = json_string(map.get("headline")).or_else(|| json_string(map.get("name")));
    let authors = map
        .get("author")
        .map(json_items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(json_author_name)
        .collect::<Vec<_>>();
    let abstract_text =
        json_string(map.get("abstract")).or_else(|| json_string(map.get("description")));
    let doi = map
        .get("doi")
        .and_then(json_doi)
        .or_else(|| map.get("identifier").and_then(json_doi));
    let source_id = doi.clone().or_else(|| json_string(map.get("identifier")));
    let part_of = map.get("isPartOf").and_then(JsonValue::as_object);
    let journal = json_string(map.get("isPartOf"))
        .or_else(|| part_of.and_then(|part| json_string(part.get("name"))));
    let issn = json_first_string(map.get("issn"))
        .or_else(|| part_of.and_then(|part| json_first_string(part.get("issn"))));
    let publisher = map.get("publisher").and_then(json_entity_name);
    let published_at = json_string(map.get("datePublished"))
        .map(|value| nuxt::normalize_published_date(&value).unwrap_or(value));
    let volume = json_string(map.get("volumeNumber"));
    let issue = json_string(map.get("issueNumber"));
    let pages = json_string(map.get("pagination")).or_else(|| {
        let start = json_string(map.get("pageStart"));
        let end = json_string(map.get("pageEnd"));
        match (start, end) {
            (Some(start), Some(end)) if start != end => Some(format!("{start}-{end}")),
            (Some(start), _) => Some(start),
            (None, Some(end)) => Some(end),
            (None, None) => None,
        }
    });
    let language = json_string(map.get("inLanguage"));
    let article_type = json_string(map.get("articleSection"))
        .or_else(|| json_types(map.get("@type")).into_iter().next());
    let keywords = json_keywords(map.get("keywords"));
    let url = json_string(map.get("url")).or_else(|| {
        map.get("mainEntityOfPage").and_then(|value| {
            json_string(Some(value))
                .or_else(|| value.get("@id").and_then(|id| json_string(Some(id))))
        })
    });
    let pdf_url = json_pdf_url(map);

    ArticleMetadata {
        source_id,
        title,
        authors,
        abstract_text,
        doi,
        journal,
        issn,
        publisher,
        published_at,
        volume,
        issue,
        pages,
        language,
        article_type,
        keywords,
        url,
        pdf_url,
    }
}

fn journal_from_json_ld(map: &serde_json::Map<String, JsonValue>) -> JournalMetadata {
    JournalMetadata {
        name: json_string(map.get("name")),
        issn: json_first_string(map.get("issn"))
            .or_else(|| json_first_string(map.get("issnL")))
            .or_else(|| json_first_string(map.get("eissn"))),
        publisher: map.get("publisher").and_then(json_entity_name),
        url: json_string(map.get("url")).or_else(|| json_string(map.get("@id"))),
    }
}

fn json_types(value: Option<&JsonValue>) -> Vec<String> {
    value
        .map(json_items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .map(|value| value.rsplit('/').next().unwrap_or(&value).to_owned())
        .collect()
}

fn json_items(value: &JsonValue) -> Vec<&JsonValue> {
    match value {
        JsonValue::Array(items) => items.iter().collect(),
        _ => vec![value],
    }
}

fn json_string(value: Option<&JsonValue>) -> Option<String> {
    let value = value?;
    let raw = match value {
        JsonValue::String(value) => value.clone(),
        JsonValue::Number(value) => value.to_string(),
        JsonValue::Object(map) => map
            .get("name")
            .or_else(|| map.get("value"))
            .or_else(|| map.get("@id"))
            .and_then(|value| value.as_str())
            .map(str::to_owned)?,
        _ => return None,
    };
    let cleaned = clean_text(&raw);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn json_first_string(value: Option<&JsonValue>) -> Option<String> {
    match value? {
        JsonValue::Array(items) => items.iter().find_map(|item| json_string(Some(item))),
        other => json_string(Some(other)),
    }
}

fn json_keywords(value: Option<&JsonValue>) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    let mut keywords = Vec::new();
    collect_json_keywords(value, &mut keywords);
    dedupe_values(keywords)
}

fn collect_json_keywords(value: &JsonValue, keywords: &mut Vec<String>) {
    match value {
        JsonValue::Array(items) => {
            for item in items {
                collect_json_keywords(item, keywords);
            }
        }
        JsonValue::String(text) => keywords.extend(split_keyword_text(text)),
        JsonValue::Object(map) => {
            if let Some(name) = json_string(map.get("name")) {
                keywords.push(name);
            }
        }
        _ => {}
    }
}

fn json_entity_name(value: &JsonValue) -> Option<String> {
    match value {
        JsonValue::String(name) => {
            let cleaned = clean_text(name);
            (!cleaned.is_empty()).then_some(cleaned)
        }
        JsonValue::Object(map) => json_string(map.get("name")),
        JsonValue::Array(items) => items.first().and_then(json_entity_name),
        _ => None,
    }
}

fn json_author_name(value: &JsonValue) -> Option<String> {
    let raw = match value {
        JsonValue::String(name) => clean_text(name),
        JsonValue::Object(map) => {
            if let Some(name) = json_string(map.get("name")) {
                name
            } else {
                let given = json_string(map.get("givenName")).unwrap_or_default();
                let family = json_string(map.get("familyName")).unwrap_or_default();
                clean_text(&format!("{given} {family}"))
            }
        }
        _ => return None,
    };
    (!raw.is_empty()).then_some(raw)
}

fn json_doi(value: &JsonValue) -> Option<String> {
    match value {
        JsonValue::String(raw) => normalize_doi(raw),
        JsonValue::Object(map) => {
            let property_is_doi = map
                .get("propertyID")
                .and_then(JsonValue::as_str)
                .is_some_and(|property| property.eq_ignore_ascii_case("doi"));
            let type_is_property = map
                .get("@type")
                .and_then(JsonValue::as_str)
                .is_some_and(|kind| kind.eq_ignore_ascii_case("PropertyValue"));
            if property_is_doi || type_is_property {
                map.get("value")
                    .or_else(|| map.get("identifier"))
                    .and_then(JsonValue::as_str)
                    .and_then(normalize_doi)
            } else {
                map.get("value")
                    .and_then(JsonValue::as_str)
                    .and_then(normalize_doi)
            }
        }
        JsonValue::Array(items) => items.iter().find_map(json_doi),
        _ => None,
    }
}

fn json_pdf_url(map: &serde_json::Map<String, JsonValue>) -> Option<String> {
    if let Some(url) = json_string(map.get("pdfUrl")) {
        return Some(url);
    }
    let encoding = map.get("encoding")?;
    for item in json_items(encoding) {
        let JsonValue::Object(encoding) = item else {
            continue;
        };
        let Some(content_url) = json_string(encoding.get("contentUrl")) else {
            continue;
        };
        let format = encoding
            .get("encodingFormat")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        if format.to_ascii_lowercase().contains("pdf")
            || content_url.to_ascii_lowercase().ends_with(".pdf")
        {
            return Some(content_url);
        }
    }
    None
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

fn extract_article_links(
    publisher: PublisherId,
    document: &HtmlDocument,
    base: &Url,
    access: &BrowserAccessConfig,
) -> Vec<ArticleLink> {
    let policy = publisher_policy(publisher);
    let mut links: Vec<ArticleLink> = Vec::new();
    let mut index_by_url: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for anchor in &document.anchors {
        let Some(mut url) = resolve_link(base, &anchor.href) else {
            continue;
        };
        if access.ensure_url_access(policy, &url).is_err() || !is_article_url(publisher, &url) {
            continue;
        }
        url.set_query(None);
        url.set_fragment(None);
        let key = url.to_string();
        let title = (!anchor.text.is_empty() && !is_generic_anchor_title(&anchor.text))
            .then(|| anchor.text.clone());
        if let Some(existing) = index_by_url.get(&key).copied() {
            if links[existing].title.is_none() && title.is_some() {
                links[existing].title = title;
            }
            continue;
        }
        let link = ArticleLink {
            url: key.clone(),
            title,
            doi: derive_doi_from_url(publisher, &url),
        };
        index_by_url.insert(key, links.len());
        links.push(link);
    }
    links
}

fn resolve_link(base: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with("mailto:")
        || href.starts_with("tel:")
        || href.starts_with("javascript:")
        || href.starts_with("data:")
    {
        return None;
    }
    let mut url = base.join(href).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

fn is_article_url(publisher: PublisherId, url: &Url) -> bool {
    let path = url.path();
    let lower = path.to_ascii_lowercase();
    let segments = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    match publisher {
        PublisherId::Frontiers => {
            let Some(position) = segments.iter().position(|segment| *segment == "articles") else {
                return false;
            };
            segments
                .get(position + 1)
                .is_some_and(|doi| doi.starts_with("10."))
                && !lower.ends_with("/pdf")
        }
        PublisherId::Mdpi => {
            segments.len() == 4
                && is_issn(segments[0])
                && segments[1].bytes().all(|byte| byte.is_ascii_digit())
                && segments[2].bytes().all(|byte| byte.is_ascii_digit())
                && segments[3]
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        }
        PublisherId::SpringerNature => {
            let host = url.host_str().unwrap_or_default();
            if host.eq_ignore_ascii_case("link.springer.com") {
                (path.starts_with("/article/") || path.starts_with("/chapter/"))
                    && path.contains("10.")
                    && !lower.ends_with(".pdf")
            } else {
                segments.first() == Some(&"articles")
                    && segments.len() >= 2
                    && !lower.ends_with(".pdf")
            }
        }
        PublisherId::Elsevier => {
            path.starts_with("/science/article/pii/")
                || path.starts_with("/science/article/abs/pii/")
        }
        PublisherId::Wiley => {
            path.starts_with("/doi/")
                && path.contains("10.")
                && !lower.contains("/pdf")
                && segments.get(1) != Some(&"pdf")
        }
    }
}

fn derive_doi_from_url(publisher: PublisherId, url: &Url) -> Option<String> {
    let segments = url
        .path()
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    match publisher {
        PublisherId::Frontiers => {
            let position = segments
                .iter()
                .position(|segment| segment.starts_with("10."))?;
            let prefix = segments.get(position)?;
            let suffix = segments.get(position + 1)?;
            Some(format!("{prefix}/{suffix}"))
        }
        PublisherId::SpringerNature | PublisherId::Wiley => {
            let position = segments
                .iter()
                .position(|segment| segment.starts_with("10."))?;
            let mut parts = segments[position..].to_vec();
            while parts.last().is_some_and(|part| {
                matches!(
                    part.to_ascii_lowercase().as_str(),
                    "full" | "abstract" | "pdf"
                )
            }) {
                parts.pop();
            }
            (!parts.is_empty()).then(|| parts.join("/"))
        }
        PublisherId::Mdpi | PublisherId::Elsevier => None,
    }
}

fn is_issn(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 9
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..8].iter().all(u8::is_ascii_digit)
        && (bytes[8].is_ascii_digit() || matches!(bytes[8], b'X' | b'x'))
}

fn is_generic_anchor_title(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "pdf" | "full text" | "view article" | "read more" | "abstract" | "open access" | "html"
    )
}

fn link_href(document: &HtmlDocument, rel: &str) -> Option<String> {
    document
        .links
        .iter()
        .find(|link| {
            link.rel
                .split_whitespace()
                .any(|token| token.eq_ignore_ascii_case(rel))
        })
        .map(|link| link.href.clone())
        .filter(|href| !href.trim().is_empty())
}

fn meta_first(document: &HtmlDocument, key: &str) -> Option<String> {
    document
        .meta
        .iter()
        .filter(|entry| entry.key.eq_ignore_ascii_case(key))
        .map(|entry| clean_text(&entry.content))
        .find(|value| !value.is_empty())
}

fn meta_all(document: &HtmlDocument, key: &str) -> Vec<String> {
    document
        .meta
        .iter()
        .filter(|entry| entry.key.eq_ignore_ascii_case(key))
        .map(|entry| clean_text(&entry.content))
        .filter(|value| !value.is_empty())
        .collect()
}

fn keywords_from_meta(document: &HtmlDocument) -> Vec<String> {
    let mut values = Vec::new();
    for key in ["citation_keywords", "keywords"] {
        for raw in meta_all(document, key) {
            values.extend(split_keyword_text(&raw));
        }
    }
    for key in ["dc.subject", "article:tag"] {
        values.extend(meta_all(document, key));
    }
    dedupe_values(values)
}

fn split_keyword_text(value: &str) -> Vec<String> {
    value
        .split([';', ','])
        .map(clean_text)
        .filter(|value| !value.is_empty())
        .collect()
}

fn dedupe_values(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|value| seen.insert(value.to_ascii_lowercase()))
        .collect()
}
