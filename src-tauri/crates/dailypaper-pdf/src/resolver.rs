//! Article landing-page PDF resolver inspired by Zotero's file resolver chain.
//!
//! Fetches article pages, follows HTML meta-refresh intermediates, and extracts
//! direct PDF links from `citation_pdf_url`, publisher download anchors,
//! embedded viewers, and common publisher URL patterns.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use dailypaper_net::SharedClient;
use reqwest::{
    Client,
    header::{ACCEPT, CONTENT_TYPE},
    redirect::Policy,
};
use url::Url;

use crate::{PdfError, PdfErrorCategory, is_safe_url};

const USER_AGENT: &str = "DailyPaper/0.5.1 (open-access PDF resolver)";
const LANDING_TIMEOUT_SECONDS: u64 = 12;
const MAX_PAGE_REDIRECTS: usize = 10;
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_INTERMEDIATE_PAGES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandingPageResolution {
    pub page_url: String,
    pub pdf_urls: Vec<String>,
}

pub async fn resolve_landing_page(
    page_url: &str,
    enforce_url_policy: bool,
) -> Result<LandingPageResolution, PdfError> {
    let trimmed = page_url.trim();
    if trimmed.is_empty() {
        return Err(PdfError::new("PDF 来源页面地址为空", PdfErrorCategory::Url));
    }
    if enforce_url_policy && !is_safe_url(trimmed) {
        return Err(PdfError::new(
            "仅支持 http/https 的开放获取链接",
            PdfErrorCategory::Url,
        ));
    }
    let client = build_page_client(enforce_url_policy)?;
    let mut queue: VecDeque<String> = VecDeque::from([trimmed.to_owned()]);
    let mut visited: Vec<String> = Vec::new();
    let mut pdf_urls: Vec<String> = Vec::new();
    let mut fetched_pages = 0usize;
    let mut last_page_url = trimmed.to_owned();

    while let Some(next_url) = queue.pop_front() {
        if visited.iter().any(|seen| seen == &next_url) {
            continue;
        }
        visited.push(next_url.clone());
        if enforce_url_policy && !is_safe_url(&next_url) {
            continue;
        }
        fetched_pages += 1;
        let page = fetch_page(&client, &next_url).await?;
        last_page_url = page.final_url.clone();
        if page.is_pdf {
            push_unique(&mut pdf_urls, page.final_url);
            break;
        }
        let parsed = parse_html_links(&page.body, &page.final_url);
        for url in parsed.pdf_urls {
            if looks_like_pdf_url(&url) {
                push_unique(&mut pdf_urls, url);
            } else if !visited.iter().any(|seen| seen == &url) {
                queue.push_back(url);
            }
        }
        if !pdf_urls.is_empty() {
            break;
        }
        if fetched_pages > MAX_INTERMEDIATE_PAGES {
            break;
        }
    }

    if pdf_urls.is_empty() {
        return Err(PdfError::new(
            "页面中未找到可下载的 PDF 文件",
            PdfErrorCategory::Content,
        ));
    }
    Ok(LandingPageResolution {
        page_url: last_page_url,
        pdf_urls,
    })
}

fn push_unique(urls: &mut Vec<String>, url: String) {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return;
    }
    if !urls.iter().any(|existing| existing == trimmed) {
        urls.push(trimmed.to_owned());
    }
}

struct FetchedPage {
    final_url: String,
    is_pdf: bool,
    body: String,
}

async fn fetch_page(client: &Client, url: &str) -> Result<FetchedPage, PdfError> {
    let mut response = client
        .get(url.trim())
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/pdf;q=0.9,*/*;q=0.8",
        )
        .send()
        .await
        .map_err(map_page_error)?;
    if !response.status().is_success() {
        return Err(PdfError::new(
            "下载失败，请稍后重试",
            PdfErrorCategory::Unknown,
        ));
    }
    let final_url = response.url().to_string();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if content_type.contains("pdf") {
        return Ok(FetchedPage {
            final_url,
            is_pdf: true,
            body: String::new(),
        });
    }
    let sniff_binary = content_type.contains("octet-stream") || content_type.contains("binary");
    if !content_type.is_empty()
        && !content_type.contains("html")
        && !content_type.contains("xml")
        && !content_type.starts_with("text/")
        && !sniff_binary
    {
        return Err(PdfError::new(
            "响应不是 PDF 文件",
            PdfErrorCategory::ContentType,
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_page_error)? {
        if chunk.is_empty() {
            continue;
        }
        let remaining = MAX_PAGE_BYTES.saturating_sub(bytes.len());
        if remaining == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
    if bytes.starts_with(b"%PDF-") {
        return Ok(FetchedPage {
            final_url,
            is_pdf: true,
            body: String::new(),
        });
    }
    if sniff_binary {
        return Err(PdfError::new(
            "响应不是 PDF 文件",
            PdfErrorCategory::ContentType,
        ));
    }
    Ok(FetchedPage {
        final_url,
        is_pdf: false,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

fn build_page_client(enforce_url_policy: bool) -> Result<Client, PdfError> {
    Ok(SharedClient::new(move |builder| {
        let policy = Policy::custom(move |attempt| {
            if attempt.previous().len() > MAX_PAGE_REDIRECTS {
                return attempt.error("too many redirects");
            }
            if enforce_url_policy && !is_safe_url(attempt.url().as_str()) {
                return attempt.error("redirect rejected");
            }
            attempt.follow()
        });
        builder
            .timeout(Duration::from_secs(LANDING_TIMEOUT_SECONDS))
            .redirect(policy)
            .user_agent(USER_AGENT)
    })
    .client())
}

fn map_page_error(error: reqwest::Error) -> PdfError {
    if error.is_timeout() {
        return PdfError::new("下载超时或网络不可用", PdfErrorCategory::Timeout);
    }
    if error.is_redirect() {
        return PdfError::new("重定向次数过多或目标不安全", PdfErrorCategory::Redirect);
    }
    PdfError::new("下载失败，请稍后重试", PdfErrorCategory::Unknown)
}

struct ParsedHtmlLinks {
    pdf_urls: Vec<String>,
}

fn parse_html_links(html: &str, base_url: &str) -> ParsedHtmlLinks {
    let tags = scan_tags(html);
    let mut nature_downloads = Vec::new();
    let mut meta_pdf_urls = Vec::new();
    let mut direct_links = Vec::new();
    let mut embedded_links = Vec::new();
    let mut meta_refresh: Option<String> = None;
    let mut canonical: Option<String> = None;

    for tag in &tags {
        match tag.name.as_str() {
            "meta" => {
                let name = attribute(tag, "name")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let property = attribute(tag, "property")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if (name == "citation_pdf_url" || property == "citation_pdf_url")
                    && let Some(url) =
                        attribute(tag, "content").and_then(|value| resolve_url(base_url, value))
                {
                    meta_pdf_urls.push(url);
                }
                if attribute(tag, "http-equiv")
                    .is_some_and(|value| value.eq_ignore_ascii_case("refresh"))
                    && let Some(content) = attribute(tag, "content")
                    && let Some((delay, url)) = parse_meta_refresh(content, base_url)
                    && delay <= 15
                    && meta_refresh.is_none()
                {
                    meta_refresh = Some(url);
                }
            }
            "link" => {
                let rel = attribute(tag, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let kind = attribute(tag, "type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if rel.split_whitespace().any(|part| part == "canonical")
                    && let Some(href) =
                        attribute(tag, "href").and_then(|value| resolve_url(base_url, value))
                {
                    canonical = Some(href);
                }
                if rel.split_whitespace().any(|part| part == "alternate")
                    && kind.contains("application/pdf")
                    && let Some(href) =
                        attribute(tag, "href").and_then(|value| resolve_url(base_url, value))
                {
                    direct_links.push(href);
                }
            }
            "a" => {
                let track = attribute(tag, "data-track-action")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let Some(href) =
                    attribute(tag, "href").and_then(|value| resolve_url(base_url, value))
                else {
                    continue;
                };
                if track.contains("download pdf") {
                    nature_downloads.push(href);
                    continue;
                }
                let id = attribute(tag, "id")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let class = attribute(tag, "class")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let aria = attribute(tag, "aria-label")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let title = attribute(tag, "title")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let hint_pdf = id.contains("pdf")
                    || class.contains("pdf")
                    || aria.contains("pdf")
                    || title.contains("pdf")
                    || track.contains("pdf")
                    || class.contains("redirect")
                    || id.contains("redirect");
                if looks_like_pdf_url(&href) || hint_pdf {
                    direct_links.push(href);
                }
            }
            "iframe" | "embed" | "object" => {
                let Some(src) = attribute(tag, "src")
                    .or_else(|| attribute(tag, "data"))
                    .and_then(|value| resolve_url(base_url, value))
                else {
                    continue;
                };
                let kind = attribute(tag, "type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let id = attribute(tag, "id")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let class = attribute(tag, "class")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if kind.contains("pdf")
                    || looks_like_pdf_url(&src)
                    || id.contains("pdf")
                    || class.contains("pdf")
                {
                    embedded_links.push(src);
                }
            }
            _ => {}
        }
    }

    let mut pdf_urls = Vec::new();
    for url in nature_downloads
        .into_iter()
        .chain(meta_pdf_urls)
        .chain(direct_links)
        .chain(embedded_links)
    {
        push_unique(&mut pdf_urls, url);
    }

    if let Some(canonical) = canonical.as_deref()
        && host_is(canonical, "sciencedirect.com")
        && !looks_like_pdf_url(canonical)
    {
        push_unique(
            &mut pdf_urls,
            format!("{}/pdfft?download=true", canonical.trim_end_matches('/')),
        );
    }
    if let Some(refresh) = meta_refresh {
        if looks_like_pdf_url(&refresh) {
            push_unique(&mut pdf_urls, refresh.clone());
        }
        // Keep intermediate page hints in the list so the resolver can follow
        // meta refresh / intermediate redirect pages.
        if !looks_like_pdf_url(&refresh) {
            push_unique(&mut pdf_urls, refresh);
        }
    }
    if let Some(fallback) = publisher_fallback_from_page_url(base_url) {
        push_unique(&mut pdf_urls, fallback);
    }

    pdf_urls.retain(|url| !same_page(url, base_url) && !is_api_page(url));
    ParsedHtmlLinks { pdf_urls }
}

fn publisher_fallback_from_page_url(page_url: &str) -> Option<String> {
    let parsed = Url::parse(page_url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host = host.trim_start_matches("www.");
    let path = parsed.path().trim_end_matches('/');
    let lower_path = path.to_ascii_lowercase();
    if lower_path.ends_with(".pdf") {
        return Some(parsed.to_string());
    }
    if host.ends_with("nature.com")
        && let Some(rest) = path.strip_prefix("/articles/")
        && !rest.is_empty()
        && !rest.contains('/')
    {
        return Some(format!("https://www.nature.com/articles/{rest}.pdf"));
    }
    if host.ends_with("arxiv.org")
        && let Some(rest) = path.strip_prefix("/abs/")
        && !rest.is_empty()
    {
        return Some(format!("https://arxiv.org/pdf/{rest}"));
    }
    if host.ends_with("pmc.ncbi.nlm.nih.gov")
        && let Some(rest) = path.strip_prefix("/articles/")
    {
        let pmcid = rest.split('/').next().unwrap_or("");
        if pmcid.to_ascii_uppercase().starts_with("PMC") {
            return Some(format!("https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/pdf"));
        }
    }
    if host.ends_with("sciencedirect.com") && lower_path.contains("/science/article/") {
        let base = page_url
            .split(['?', '#'])
            .next()
            .unwrap_or(page_url)
            .trim_end_matches('/');
        return Some(format!("{base}/pdfft?download=true"));
    }
    if host.ends_with("ieeexplore.ieee.org")
        && let Some(query) = parsed.query()
        && let Some(arnumber) = query_param(query, "arnumber")
    {
        return Some(format!(
            "https://ieeexplore.ieee.org/stampPDF/getPDF.jsp?tp=&arnumber={arnumber}"
        ));
    }
    if lower_path.ends_with(".full.pdf+html") {
        return Some(page_url.replace(".full.pdf+html", ".full.pdf"));
    }
    if lower_path.ends_with(".full+html") {
        return Some(page_url.replace(".full+html", ".full.pdf"));
    }
    if host.ends_with("mdpi.com") && !lower_path.ends_with("/pdf") {
        let base = page_url
            .split(['?', '#'])
            .next()
            .unwrap_or(page_url)
            .trim_end_matches('/');
        return Some(format!("{base}/pdf"));
    }
    None
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name.eq_ignore_ascii_case(key) && !value.is_empty()).then(|| value.to_owned())
    })
}

fn parse_meta_refresh(content: &str, base_url: &str) -> Option<(u64, String)> {
    let trimmed = content.trim();
    let (delay_part, url_part) = trimmed.split_once(';')?;
    let delay = delay_part.trim().parse::<u64>().ok()?;
    let lower = url_part.to_ascii_lowercase();
    let index = lower.find("url=")?;
    let raw = url_part[index + 4..].trim();
    let raw = raw.trim_matches(|ch| ch == '"' || ch == '\'');
    let url = resolve_url(base_url, raw)?;
    Some((delay, url))
}

pub fn looks_like_pdf_url(value: &str) -> bool {
    let Ok(parsed) = Url::parse(value.trim()) else {
        return false;
    };
    let path = parsed.path().to_ascii_lowercase();
    let query = parsed.query().unwrap_or("").to_ascii_lowercase();
    path.ends_with(".pdf")
        || path.contains(".full.pdf")
        || path.contains("/pdfdirect/")
        || path.ends_with("/pdf")
        || path.contains("/pdf/")
        || path.contains("/pdfft")
        || path.contains("getpdf.jsp")
        || path.contains("/stamp/")
        || path.contains("/stamppdf/")
        || query.contains("pdf=")
        || query.contains("format=pdf")
}

fn is_api_page(value: &str) -> bool {
    crate::sources::is_api_url(value)
}

fn host_is(value: &str, domain: &str) -> bool {
    let host = crate::sources::url_host(value);
    let host = host.trim_start_matches("www.");
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn same_page(left: &str, right: &str) -> bool {
    left.trim_end_matches('/') == right.trim_end_matches('/')
}

fn resolve_url(base_url: &str, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.starts_with('#')
        || raw.to_ascii_lowercase().starts_with("javascript:")
        || raw.to_ascii_lowercase().starts_with("mailto:")
        || raw.to_ascii_lowercase().starts_with("data:")
    {
        return None;
    }
    let base = Url::parse(base_url).ok()?;
    let mut joined = base.join(raw).ok()?;
    if !matches!(joined.scheme(), "http" | "https") {
        return None;
    }
    joined.set_fragment(None);
    Some(joined.to_string())
}

struct RawTag {
    name: String,
    attrs: HashMap<String, String>,
}

fn attribute<'a>(tag: &'a RawTag, name: &str) -> Option<&'a str> {
    tag.attrs.get(name).map(String::as_str)
}

fn scan_tags(html: &str) -> Vec<RawTag> {
    let mut tags = Vec::new();
    let bytes = html.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let Some(relative) = html[index..].find('<') else {
            break;
        };
        index += relative;
        if html[index..].starts_with("<!--") {
            if let Some(end) = html[index + 4..].find("-->") {
                index += 4 + end + 3;
            } else {
                break;
            }
            continue;
        }
        if html[index..].starts_with("<!") || html[index..].starts_with("<?") {
            if let Some(end) = html[index..].find('>') {
                index += end + 1;
            } else {
                break;
            }
            continue;
        }
        let Some(end) = find_tag_end(html, index) else {
            break;
        };
        let raw = &html[index + 1..end];
        index = end + 1;
        if raw.is_empty() || raw.starts_with('/') {
            continue;
        }
        let (name, rest) = split_tag_name(raw);
        let lower_name = name.to_ascii_lowercase();
        if lower_name.is_empty() {
            continue;
        }
        if lower_name == "script" || lower_name == "style" {
            let closing = format!("</{lower_name}");
            if let Some(close_index) = find_ascii_case_insensitive(html, index, &closing) {
                index = close_index;
            } else {
                break;
            }
            continue;
        }
        tags.push(RawTag {
            name: lower_name,
            attrs: parse_attributes(rest),
        });
    }
    tags
}

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(active) if byte == active => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index),
            None => {}
        }
        index += 1;
    }
    None
}

fn split_tag_name(raw: &str) -> (&str, &str) {
    let trimmed = raw.trim_start();
    let end = trimmed
        .find(|ch: char| ch.is_whitespace() || ch == '/')
        .unwrap_or(trimmed.len());
    (&trimmed[..end], &trimmed[end..])
}

fn parse_attributes(input: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
            && bytes[index] != b'>'
        {
            index += 1;
        }
        let name = input[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if name.is_empty() || index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let value = if bytes[index] == b'"' || bytes[index] == b'\'' {
            let quote = bytes[index];
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = &input[value_start..index];
            if index < bytes.len() {
                index += 1;
            }
            value
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
            &input[value_start..index]
        };
        attrs
            .entry(name)
            .or_insert_with(|| decode_html_entities(value));
    }
    attrs
}

fn decode_html_entities(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        let after = &rest[index..];
        let Some(semicolon) = after.find(';') else {
            output.push_str(after);
            return output;
        };
        let entity = &after[1..semicolon];
        let decoded = match entity {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(character) = decoded {
            output.push(character);
            rest = &after[semicolon + 1..];
        } else {
            output.push('&');
            rest = &after[1..];
        }
    }
    output.push_str(rest);
    output
}

fn find_ascii_case_insensitive(haystack: &str, start: usize, needle: &str) -> Option<usize> {
    let lower_haystack = haystack.to_ascii_lowercase();
    lower_haystack[start..]
        .find(needle)
        .map(|offset| start + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_citation_pdf_url_and_relative_links() {
        let html = r#"
            <html><head>
              <meta name="citation_pdf_url" content="/files/paper.pdf?download=1&amp;token=abc">
            </head><body><a href="/ignore">Read</a></body></html>
        "#;
        let parsed = parse_html_links(html, "https://journal.example/articles/1");
        assert_eq!(
            parsed.pdf_urls.first().map(String::as_str),
            Some("https://journal.example/files/paper.pdf?download=1&token=abc")
        );
    }

    #[test]
    fn prefers_nature_download_anchor_over_citation_url() {
        let html = r#"
            <html><head>
              <meta name="citation_pdf_url" content="/articles/s41586-026-0001-1">
            </head><body>
              <a data-track-action="download pdf" href="/articles/s41586-026-0001-1.pdf">Download PDF</a>
            </body></html>
        "#;
        let parsed = parse_html_links(html, "https://www.nature.com/articles/s41586-026-0001-1");
        assert_eq!(
            parsed.pdf_urls.first().map(String::as_str),
            Some("https://www.nature.com/articles/s41586-026-0001-1.pdf")
        );
    }

    #[test]
    fn builds_science_direct_canonical_pdf_url() {
        let html = r#"
            <html><head>
              <link rel="canonical" href="https://www.sciencedirect.com/science/article/pii/S0092867426000001">
            </head></html>
        "#;
        let parsed = parse_html_links(
            html,
            "https://www.sciencedirect.com/science/article/pii/S0092867426000001",
        );
        assert_eq!(
            parsed.pdf_urls.first().map(String::as_str),
            Some(
                "https://www.sciencedirect.com/science/article/pii/S0092867426000001/pdfft?download=true"
            )
        );
    }

    #[test]
    fn follows_meta_refresh_targets() {
        let html = r#"
            <html><head>
              <meta http-equiv="Refresh" content="0; URL='/redirect/target?x=1&amp;y=2'">
            </head></html>
        "#;
        let parsed = parse_html_links(html, "https://publisher.example/article");
        assert_eq!(
            parsed.pdf_urls.first().map(String::as_str),
            Some("https://publisher.example/redirect/target?x=1&y=2")
        );
    }
}
