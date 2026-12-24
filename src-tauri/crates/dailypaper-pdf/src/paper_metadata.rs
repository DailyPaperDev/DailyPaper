//! Online paper metadata lookup (Crossref) used by the library.

use std::time::Duration;

use dailypaper_net::SharedClient;
use dailypaper_storage::{LibraryPaperMetadata, normalize_library_doi};
use reqwest::{Client, StatusCode, header::ACCEPT};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const USER_AGENT: &str = "DailyPaper/0.5.0";
const LOOKUP_TIMEOUT_SECONDS: u64 = 12;

#[derive(Clone, Debug)]
pub struct CrossrefEndpoints {
    pub works: String,
    pub openalex: String,
    pub mailto: String,
}

impl Default for CrossrefEndpoints {
    fn default() -> Self {
        Self {
            works: "https://api.crossref.org/works".to_owned(),
            openalex: "https://api.openalex.org/works".to_owned(),
            mailto: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MetadataLookup {
    pub ok: bool,
    pub found: bool,
    pub metadata: Option<LibraryPaperMetadata>,
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn failed(message: impl Into<String>) -> MetadataLookup {
    MetadataLookup {
        ok: false,
        found: false,
        metadata: None,
        source: Some("Crossref".to_owned()),
        error: Some(message.into()),
    }
}

fn not_found() -> MetadataLookup {
    MetadataLookup {
        ok: true,
        found: false,
        metadata: None,
        source: Some("Crossref".to_owned()),
        error: None,
    }
}

static METADATA_CLIENT: std::sync::OnceLock<SharedClient> = std::sync::OnceLock::new();

fn lookup_client() -> &'static SharedClient {
    METADATA_CLIENT.get_or_init(|| {
        SharedClient::new(|builder| {
            builder
                .timeout(Duration::from_secs(LOOKUP_TIMEOUT_SECONDS))
                .user_agent(USER_AGENT)
        })
    })
}

pub fn encode_doi_path(doi: &str) -> String {
    let mut encoded = String::new();
    for byte in doi.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'~' | b'/' | b':' | b';' | b'(' | b')'
            )
        {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn encode_query(value: &str, mailto: &str) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer
        .append_pair("query.bibliographic", value)
        .append_pair("rows", "1")
        .append_pair(
            "select",
            "DOI,title,author,container-title,short-container-title,issued,published-print,published-online,volume,issue,page,abstract,URL,subject",
        );
    if !mailto.trim().is_empty() {
        serializer.append_pair("mailto", mailto.trim());
    }
    serializer.finish()
}

fn strip_markup(raw: &str) -> Option<String> {
    let mut text = String::new();
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let decoded = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed.chars().take(4000).collect())
    }
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_date_parts(value: Option<&Value>) -> Option<String> {
    let parts = value?.get("date-parts")?.as_array()?.first()?.as_array()?;
    let year = parts.first()?.as_i64()?;
    if !(1000..=9999).contains(&year) {
        return None;
    }
    let month = parts
        .get(1)
        .and_then(Value::as_i64)
        .filter(|month| (1..=12).contains(month));
    let day = parts
        .get(2)
        .and_then(Value::as_i64)
        .filter(|day| (1..=31).contains(day));
    Some(match (month, day) {
        (Some(month), Some(day)) => format!("{year:04}-{month:02}-{day:02}"),
        (Some(month), None) => format!("{year:04}-{month:02}"),
        _ => format!("{year:04}"),
    })
}

fn parse_author(author: &Value) -> Option<String> {
    let object = author.as_object()?;
    let given = object.get("given").and_then(Value::as_str).map(str::trim);
    let family = object.get("family").and_then(Value::as_str).map(str::trim);
    let name = match (
        given.filter(|value| !value.is_empty()),
        family.filter(|value| !value.is_empty()),
    ) {
        (Some(given), Some(family)) => Some(format!("{given} {family}")),
        (None, Some(family)) => Some(family.to_owned()),
        (Some(given), None) => Some(given.to_owned()),
        (None, None) => object
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
    }?;
    Some(name)
}

fn scalar_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn parse_crossref_work(work: &Value) -> Option<LibraryPaperMetadata> {
    let object = work.as_object()?;
    let title = string_array(object.get("title")).into_iter().next()?;
    let doi = object
        .get("DOI")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let journal = string_array(object.get("container-title"))
        .into_iter()
        .next()
        .or_else(|| {
            string_array(object.get("short-container-title"))
                .into_iter()
                .next()
        })
        .unwrap_or_default();
    let published = ["published-print", "published-online", "issued", "published"]
        .into_iter()
        .find_map(|key| parse_date_parts(object.get(key)))
        .unwrap_or_default();
    let authors = object
        .get("author")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_author)
        .collect::<Vec<_>>();
    let abstract_text = object
        .get("abstract")
        .and_then(Value::as_str)
        .and_then(strip_markup);
    let url = object
        .get("URL")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
        .map(ToOwned::to_owned);
    let mut keywords = string_array(object.get("subject"));
    keywords.truncate(80);
    let volume = scalar_string(object.get("volume"))
        .chars()
        .take(80)
        .collect();
    let issue = scalar_string(object.get("issue"))
        .chars()
        .take(80)
        .collect();
    let pages = scalar_string(object.get("page")).chars().take(80).collect();
    Some(LibraryPaperMetadata {
        doi,
        title,
        authors,
        journal,
        published,
        abstract_text,
        url,
        keywords,
        volume,
        issue,
        pages,
    })
}

fn found(metadata: LibraryPaperMetadata, source: &str) -> MetadataLookup {
    MetadataLookup {
        ok: true,
        found: true,
        metadata: Some(metadata),
        source: Some(source.to_owned()),
        error: None,
    }
}

fn found_by_doi(
    mut metadata: LibraryPaperMetadata,
    normalized: &str,
    source: &str,
) -> MetadataLookup {
    if metadata.doi.is_empty() {
        metadata.doi = normalized.to_owned();
    } else if let Ok(clean) = normalize_library_doi(&metadata.doi) {
        metadata.doi = clean;
    }
    found(metadata, source)
}

fn encode_openalex_abstract(work: &Value) -> Option<String> {
    let index = work.get("abstract_inverted_index")?.as_object()?;
    let mut words: Vec<(u64, &str)> = Vec::new();
    for (word, positions) in index {
        let Some(positions) = positions.as_array() else {
            continue;
        };
        for position in positions.iter().filter_map(Value::as_u64) {
            words.push((position, word.as_str()));
        }
    }
    if words.is_empty() {
        return None;
    }
    words.sort_by_key(|(position, _)| *position);
    let text = words
        .into_iter()
        .map(|(_, word)| word)
        .collect::<Vec<_>>()
        .join(" ");
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed.chars().take(4000).collect())
    }
}

fn openalex_keywords(work: &Value) -> Vec<String> {
    let read = |key: &str| -> Vec<String> {
        work.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("display_name").and_then(Value::as_str))
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| item.chars().take(80).collect::<String>())
            .collect()
    };
    let mut keywords = read("keywords");
    if keywords.is_empty() {
        keywords = read("concepts");
    }
    keywords.truncate(80);
    keywords
}

fn parse_openalex_work(work: &Value) -> Option<LibraryPaperMetadata> {
    let object = work.as_object()?;
    let title = object
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            object
                .get("display_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })?
        .to_owned();
    let raw_doi = object
        .get("doi")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let doi = raw_doi
        .strip_prefix("https://doi.org/")
        .or_else(|| raw_doi.strip_prefix("http://doi.org/"))
        .unwrap_or(raw_doi)
        .to_owned();
    let authors = object
        .get("authorships")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|authorship| {
            authorship
                .get("author")
                .and_then(|author| author.get("display_name"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    let primary_location = object.get("primary_location");
    let journal = primary_location
        .and_then(|location| location.get("source"))
        .and_then(|source| source.get("display_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let published = object
        .get("publication_date")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| valid_iso_date(value))
        .map(ToOwned::to_owned)
        .or_else(|| {
            object
                .get("publication_year")
                .and_then(Value::as_i64)
                .filter(|year| (1000..=9999).contains(year))
                .map(|year| format!("{year:04}"))
        })
        .unwrap_or_default();
    let biblio = object.get("biblio");
    let biblio_string = |key: &str| -> String {
        biblio
            .and_then(|value| value.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .chars()
            .take(80)
            .collect()
    };
    let volume = biblio_string("volume");
    let issue = biblio_string("issue");
    let first_page = biblio_string("first_page");
    let last_page = biblio_string("last_page");
    let pages = match (first_page.is_empty(), last_page.is_empty()) {
        (false, false) if first_page != last_page => format!("{first_page}-{last_page}"),
        (false, _) => first_page,
        (true, false) => last_page,
        (true, true) => String::new(),
    };
    let url = primary_location
        .and_then(|location| location.get("landing_page_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
        .map(ToOwned::to_owned)
        .or_else(|| (!doi.is_empty()).then(|| format!("https://doi.org/{doi}")));
    Some(LibraryPaperMetadata {
        doi,
        title,
        authors,
        journal,
        published,
        abstract_text: encode_openalex_abstract(work),
        url,
        keywords: openalex_keywords(work),
        volume,
        issue,
        pages,
    })
}

fn valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    match bytes.len() {
        4 => bytes.iter().all(u8::is_ascii_digit),
        7 => {
            bytes[..4].iter().all(u8::is_ascii_digit)
                && bytes[4] == b'-'
                && bytes[5..].iter().all(u8::is_ascii_digit)
        }
        10 => {
            bytes[..4].iter().all(u8::is_ascii_digit)
                && bytes[4] == b'-'
                && bytes[5..7].iter().all(u8::is_ascii_digit)
                && bytes[7] == b'-'
                && bytes[8..].iter().all(u8::is_ascii_digit)
        }
        _ => false,
    }
}

async fn fetch_json(client: &Client, url: &str) -> Result<Option<Value>, String> {
    let response = client
        .get(url)
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "元信息查询超时或网络不可用".to_owned()
            } else {
                "元信息查询失败，请稍后重试".to_owned()
            }
        })?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err("元信息服务暂时不可用，请稍后重试".to_owned());
    }
    response
        .json::<Value>()
        .await
        .map(Some)
        .map_err(|_| "元信息响应格式无效".to_owned())
}

fn mailto_query(mailto: &str) -> String {
    let mailto = mailto.trim();
    if mailto.is_empty() {
        return String::new();
    }
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("mailto", mailto)
        .finish()
}

fn with_mailto(mut url: String, mailto: &str) -> String {
    let query = mailto_query(mailto);
    if query.is_empty() {
        return url;
    }
    url.push(if url.contains('?') { '&' } else { '?' });
    url.push_str(&query);
    url
}

async fn fetch_crossref_by_doi(
    client: &Client,
    normalized: &str,
    endpoints: &CrossrefEndpoints,
) -> Result<Option<LibraryPaperMetadata>, String> {
    let url = with_mailto(
        format!(
            "{}/{}",
            endpoints.works.trim_end_matches('/'),
            encode_doi_path(normalized)
        ),
        &endpoints.mailto,
    );
    let Some(value) = fetch_json(client, &url).await? else {
        return Ok(None);
    };
    let Some(message) = value.get("message") else {
        return Err("元信息响应格式无效".to_owned());
    };
    Ok(parse_crossref_work(message))
}

async fn fetch_crossref_by_query(
    client: &Client,
    text: &str,
    endpoints: &CrossrefEndpoints,
) -> Result<Option<LibraryPaperMetadata>, String> {
    let url = format!(
        "{}/?{}",
        endpoints.works.trim_end_matches('/'),
        encode_query(text, &endpoints.mailto)
    );
    let Some(value) = fetch_json(client, &url).await? else {
        return Ok(None);
    };
    let item = value
        .get("message")
        .and_then(|message| message.get("items"))
        .and_then(Value::as_array)
        .and_then(|items| items.first());
    Ok(item.and_then(parse_crossref_work))
}

async fn fetch_openalex_by_doi(
    client: &Client,
    normalized: &str,
    endpoints: &CrossrefEndpoints,
) -> Result<Option<LibraryPaperMetadata>, String> {
    let url = with_mailto(
        format!(
            "{}/https://doi.org/{}",
            endpoints.openalex.trim_end_matches('/'),
            encode_doi_path(normalized)
        ),
        &endpoints.mailto,
    );
    let Some(value) = fetch_json(client, &url).await? else {
        return Ok(None);
    };
    Ok(parse_openalex_work(&value))
}

fn encode_openalex_query(text: &str, mailto: &str) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer
        .append_pair("search", text)
        .append_pair("per-page", "1");
    if !mailto.trim().is_empty() {
        serializer.append_pair("mailto", mailto.trim());
    }
    serializer.finish()
}

async fn fetch_openalex_by_query(
    client: &Client,
    text: &str,
    endpoints: &CrossrefEndpoints,
) -> Result<Option<LibraryPaperMetadata>, String> {
    let query = encode_openalex_query(text, &endpoints.mailto);
    let url = format!("{}/?{}", endpoints.openalex.trim_end_matches('/'), query);
    let Some(value) = fetch_json(client, &url).await? else {
        return Ok(None);
    };
    let item = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|items| items.first());
    Ok(item.and_then(parse_openalex_work))
}

async fn lookup_by_doi_with_endpoints(doi: &str, endpoints: &CrossrefEndpoints) -> MetadataLookup {
    let normalized = match normalize_library_doi(doi) {
        Ok(value) if !value.is_empty() => value,
        Ok(_) => return failed("DOI 不能为空"),
        Err(error) => return failed(error.to_string()),
    };
    let client = lookup_client().client();
    match fetch_crossref_by_doi(&client, &normalized, endpoints).await {
        Ok(Some(metadata)) => return found_by_doi(metadata, &normalized, "Crossref"),
        Ok(None) => {
            if let Ok(Some(metadata)) = fetch_openalex_by_doi(&client, &normalized, endpoints).await
            {
                return found_by_doi(metadata, &normalized, "OpenAlex");
            }
            return not_found();
        }
        Err(primary_error) => {
            if let Ok(Some(metadata)) = fetch_openalex_by_doi(&client, &normalized, endpoints).await
            {
                return found_by_doi(metadata, &normalized, "OpenAlex");
            }
            return failed(primary_error);
        }
    }
}

pub async fn lookup_metadata_by_doi_with_endpoints(
    doi: &str,
    endpoints: &CrossrefEndpoints,
) -> MetadataLookup {
    lookup_by_doi_with_endpoints(doi, endpoints).await
}

pub async fn lookup_metadata_by_doi(doi: &str) -> MetadataLookup {
    lookup_metadata_by_doi_with_endpoints(doi, &CrossrefEndpoints::default()).await
}

async fn lookup_by_query_with_endpoints(
    query: &str,
    endpoints: &CrossrefEndpoints,
) -> MetadataLookup {
    let text = query.trim();
    if text.is_empty() {
        return failed("检索词不能为空");
    }
    let client = lookup_client().client();
    match fetch_crossref_by_query(&client, text, endpoints).await {
        Ok(Some(metadata)) => found(metadata, "Crossref"),
        Ok(None) => {
            if let Ok(Some(metadata)) = fetch_openalex_by_query(&client, text, endpoints).await {
                return found(metadata, "OpenAlex");
            }
            not_found()
        }
        Err(primary_error) => {
            if let Ok(Some(metadata)) = fetch_openalex_by_query(&client, text, endpoints).await {
                return found(metadata, "OpenAlex");
            }
            failed(primary_error)
        }
    }
}

pub async fn lookup_metadata_by_query_with_endpoints(
    query: &str,
    endpoints: &CrossrefEndpoints,
) -> MetadataLookup {
    lookup_by_query_with_endpoints(query, endpoints).await
}

pub async fn lookup_metadata_by_query(query: &str) -> MetadataLookup {
    lookup_metadata_by_query_with_endpoints(query, &CrossrefEndpoints::default()).await
}

/// Find the first plausible DOI in free text (PDF metadata, title, filename).
pub fn extract_doi(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 4 < bytes.len() {
        if &bytes[index..index + 3] == b"10." && bytes[index + 3].is_ascii_digit() {
            let mut end = index;
            while end < bytes.len() {
                let byte = bytes[end];
                if byte.is_ascii_whitespace()
                    || matches!(
                        byte,
                        b'"' | b'\''
                            | b'<'
                            | b'>'
                            | b'('
                            | b')'
                            | b'['
                            | b']'
                            | b'{'
                            | b'}'
                            | b','
                            | b';'
                    )
                {
                    break;
                }
                end += 1;
            }
            let candidate = text[index..end].trim_end_matches(['.', ')', ']']);
            if let Ok(doi) = normalize_library_doi(candidate) {
                return Some(doi);
            }
        }
        index += 1;
    }
    None
}
