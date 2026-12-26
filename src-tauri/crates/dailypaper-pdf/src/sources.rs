//! Deterministic and ranked PDF source candidates for publishers, OA services,
//! cached links, and article landing pages.

use dailypaper_storage::{
    PaperPdfInfo, PaperSourceRecord, is_preprint_identifier, normalize_dedup_doi,
};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::lookup::OpenAccessLookup;

pub const MAX_PDF_CANDIDATES: usize = 12;

const PREPRINT_HOSTS: [&str; 12] = [
    "biorxiv.org",
    "medrxiv.org",
    "arxiv.org",
    "chemrxiv.org",
    "ssrn.com",
    "preprints.org",
    "researchsquare.com",
    "psyarxiv.com",
    "socarxiv.org",
    "eartharxiv.org",
    "techrxiv.org",
    "authorea.com",
];

const PUBLISHER_HOSTS: [&str; 27] = [
    "nature.com",
    "science.org",
    "sciencedirect.com",
    "cell.com",
    "springer.com",
    "wiley.com",
    "tandfonline.com",
    "taylorandfrancis.com",
    "sagepub.com",
    "oup.com",
    "cambridge.org",
    "jamanetwork.com",
    "nejm.org",
    "bmj.com",
    "plos.org",
    "frontiersin.org",
    "mdpi.com",
    "ieee.org",
    "acs.org",
    "rsc.org",
    "aip.org",
    "annualreviews.org",
    "elsevier.com",
    "biomedcentral.com",
    "springeropen.com",
    "jstor.org",
    "lww.com",
];

const OA_HOSTS: [&str; 10] = [
    "ncbi.nlm.nih.gov",
    "europepmc.org",
    "ebi.ac.uk",
    "doaj.org",
    "core.ac.uk",
    "zenodo.org",
    "figshare.com",
    "hal.science",
    "osf.io",
    "pmc.ncbi.nlm.nih.gov",
];

const API_HOSTS: [&str; 7] = [
    "api.crossref.org",
    "api.openalex.org",
    "api.unpaywall.org",
    "eutils.ncbi.nlm.nih.gov",
    "orcid.org",
    "pubmed.ncbi.nlm.nih.gov",
    "api.semanticscholar.org",
];

const PREPRINT_VENUE_TOKENS: [&str; 11] = [
    "biorxiv",
    "medrxiv",
    "arxiv",
    "chemrxiv",
    "research square",
    "preprint",
    "ssrn",
    "psyarxiv",
    "socarxiv",
    "eartharxiv",
    "techrxiv",
];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfSourceCandidate {
    pub url: String,
    #[serde(default)]
    pub label: String,
    /// One of `publisher`, `oa`, `preprint`, `cached`, `other`, or `landing`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub is_preprint: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing_page_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_type: Option<String>,
}

impl PdfSourceCandidate {
    pub fn is_landing(&self) -> bool {
        self.kind == "landing"
    }
}

fn normalized_url(value: &str) -> String {
    let trimmed = value.trim();
    match Url::parse(trimmed) {
        Ok(mut parsed) => {
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => trimmed.to_owned(),
    }
}

fn strip_prefix_ci<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

fn strip_suffix_ci<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let start = value.len().checked_sub(suffix.len())?;
    value
        .get(start..)
        .filter(|tail| tail.eq_ignore_ascii_case(suffix))
        .map(|_| &value[..start])
}

fn strip_version_suffix(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if end > 0
        && end < bytes.len()
        && matches!(bytes[end - 1], b'v' | b'V')
        && end >= 2
        && (bytes[end - 2].is_ascii_alphanumeric() || bytes[end - 2] == b'.')
    {
        return &value[..end - 1];
    }
    value
}

fn strip_pdf_extension(value: &str) -> String {
    let mut path = value.trim().trim_end_matches('/').to_owned();
    for suffix in [".full.pdf", ".full", ".pdf"] {
        if let Some(stripped) = strip_suffix_ci(&path, suffix).map(ToOwned::to_owned) {
            path = stripped;
            break;
        }
    }
    path.trim_end_matches('/').to_owned()
}

fn decode_path_separators(value: &str) -> String {
    value
        .replace("%2F", "/")
        .replace("%2f", "/")
        .replace("%3A", ":")
        .replace("%3a", ":")
}

fn canonical_query_for_key(raw: Option<&str>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let name = name.to_ascii_lowercase();
        if name.starts_with("utm_")
            || matches!(
                name.as_str(),
                "ref"
                    | "referrer"
                    | "source"
                    | "fbclid"
                    | "gclid"
                    | "download"
                    | "pdf"
                    | "format"
                    | "type"
                    | "isallowed"
                    | "trackingid"
                    | "af"
            )
        {
            continue;
        }
        pairs.push((name, value.to_ascii_lowercase()));
    }
    pairs.sort();
    pairs
        .into_iter()
        .map(|(name, value)| {
            if value.is_empty() {
                name
            } else {
                format!("{name}={value}")
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn canonical_path_for_key(host: &str, raw_path: &str) -> String {
    let mut path = decode_path_separators(raw_path);
    while path.contains("//") {
        path = path.replace("//", "/");
    }
    while path.len() > 1 && path.ends_with('/') {
        path.pop();
    }

    if (host == "biorxiv.org" || host == "medrxiv.org")
        && let Some(rest) = strip_prefix_ci(&path, "/content/")
    {
        let rest = strip_pdf_extension(rest);
        return format!("/content/{}", strip_version_suffix(&rest));
    }
    if host == "arxiv.org"
        && let Some(rest) =
            strip_prefix_ci(&path, "/pdf/").or_else(|| strip_prefix_ci(&path, "/abs/"))
    {
        let rest = strip_pdf_extension(rest);
        return format!("/abs/{}", strip_version_suffix(&rest));
    }
    if (host == "pmc.ncbi.nlm.nih.gov" || host == "ncbi.nlm.nih.gov")
        && let Some(rest) = strip_prefix_ci(&path, "/pmc/articles/")
            .or_else(|| strip_prefix_ci(&path, "/articles/"))
    {
        let rest = strip_pdf_extension(rest);
        let rest = strip_suffix_ci(&rest, "/pdf").unwrap_or(&rest);
        return format!("/articles/{rest}");
    }
    if host == "europepmc.org"
        && let Some(rest) = strip_prefix_ci(&path, "/articles/")
    {
        return format!("/articles/{}", strip_pdf_extension(rest));
    }
    if (host == "sciencedirect.com" || host.ends_with(".sciencedirect.com"))
        && let Some(rest) = strip_prefix_ci(&path, "/science/article/pii/")
    {
        let rest = strip_pdf_extension(rest);
        let rest = strip_suffix_ci(&rest, "/pdfft").unwrap_or(&rest);
        return format!("/science/article/pii/{rest}");
    }
    if host == "link.springer.com"
        || host == "springer.com"
        || host.ends_with(".springer.com")
        || host == "springeropen.com"
        || host.ends_with(".springeropen.com")
    {
        if let Some(rest) = strip_prefix_ci(&path, "/content/pdf/") {
            return format!("/article/{}", strip_pdf_extension(rest));
        }
        if let Some(rest) = strip_prefix_ci(&path, "/article/") {
            return format!("/article/{}", strip_pdf_extension(rest));
        }
    }
    if (host.ends_with("wiley.com")
        || host == "tandfonline.com"
        || host.ends_with(".tandfonline.com")
        || host == "sagepub.com"
        || host.ends_with(".sagepub.com"))
        && let Some(rest) = strip_prefix_ci(&path, "/doi/")
    {
        for prefix in ["pdfdirect/", "pdf/", "epdf/", "full/", "abs/", "fulltext/"] {
            if let Some(stripped) = strip_prefix_ci(rest, prefix) {
                return format!("/doi/{}", strip_pdf_extension(stripped));
            }
        }
        return format!("/doi/{}", strip_pdf_extension(rest));
    }
    if host == "mdpi.com" || host.ends_with(".mdpi.com") {
        let path = strip_pdf_extension(&path);
        return strip_suffix_ci(&path, "/pdf").unwrap_or(&path).to_owned();
    }
    let path = strip_pdf_extension(&path);
    strip_suffix_ci(&path, "/pdf").unwrap_or(&path).to_owned()
}

fn extract_pmc_id(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for index in 0..bytes.len().saturating_sub(3) {
        if &bytes[index..index + 3] != b"pmc" {
            continue;
        }
        let mut end = index + 3;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end == index + 3 {
            continue;
        }
        if index > 0 && bytes[index - 1].is_ascii_alphanumeric() {
            continue;
        }
        return Some(lower[index..end].to_owned());
    }
    None
}

fn extract_pmid(host: &str, path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    if host == "pubmed.ncbi.nlm.nih.gov" {
        let trimmed = lower.trim_matches('/');
        if !trimmed.is_empty() && trimmed.chars().all(|ch| ch.is_ascii_digit()) {
            return Some(trimmed.to_owned());
        }
    }
    if host == "europepmc.org" {
        for prefix in ["/article/med/", "/abstract/med/"] {
            if let Some(rest) = strip_prefix_ci(&lower, prefix) {
                let id: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
                if !id.is_empty() {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn canonical_source_key(candidate: &PdfSourceCandidate) -> String {
    let raw = candidate.url.trim();
    let Ok(parsed) = Url::parse(raw) else {
        return raw.to_ascii_lowercase();
    };
    let mut host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    host = host.trim_start_matches("www.").to_owned();
    if host == "dx.doi.org" {
        host = "doi.org".to_owned();
    }
    let path = canonical_path_for_key(&host, parsed.path());

    if host == "doi.org" {
        let doi = path.trim_matches('/').to_ascii_lowercase();
        if !doi.is_empty() {
            return format!("doi:{doi}");
        }
    }
    if host == "ieeexplore.ieee.org" {
        if let Some(query) = parsed.query() {
            if let Some(arnumber) = query_param(query, "arnumber") {
                return format!("ieee:{arnumber}");
            }
            if let Some(docid) = query_param(query, "docid") {
                return format!("ieee:{docid}");
            }
        }
        if let Some(rest) = strip_prefix_ci(&path, "/document/") {
            let id = rest.trim_matches('/');
            if !id.is_empty() {
                return format!("ieee:{id}");
            }
        }
    }
    if let Some(pmcid) = extract_pmc_id(&path) {
        return pmcid;
    }
    if let Some(pmid) = extract_pmid(&host, &path) {
        return format!("pmid:{pmid}");
    }

    let known_host = is_known_publisher_host(&host)
        || is_known_oa_host(&host)
        || is_preprint_url(&candidate.url);
    let query = if known_host {
        String::new()
    } else {
        canonical_query_for_key(parsed.query())
    };
    if query.is_empty() {
        format!("{host}{path}")
    } else {
        format!("{host}{path}?{query}")
    }
}

/// Collapse URL variants and redundant landing pages so the Library details
/// panel lists each distinct downloadable source once. Candidates must already
/// be sorted with the preferred source first; the first candidate for each
/// canonical key wins.
pub fn dedupe_pdf_candidates(candidates: &[PdfSourceCandidate]) -> Vec<PdfSourceCandidate> {
    let mut seen_keys: Vec<String> = Vec::new();
    let mut direct_labels: Vec<String> = Vec::new();
    let mut direct_hosts: Vec<String> = Vec::new();
    let mut landing_labels: Vec<String> = Vec::new();
    let mut result: Vec<PdfSourceCandidate> = Vec::new();

    for candidate in candidates {
        let key = canonical_source_key(candidate);
        if seen_keys.iter().any(|seen| seen == &key) {
            continue;
        }
        let label = candidate.label.trim().to_ascii_lowercase();
        let host = url_host(&candidate.url);
        let canonical_host = host.trim_start_matches("www.").to_owned();
        if candidate.kind == "landing" {
            if !label.is_empty() && direct_labels.iter().any(|seen| seen == &label) {
                continue;
            }
            if !canonical_host.is_empty() && direct_hosts.iter().any(|seen| seen == &canonical_host)
            {
                continue;
            }
            if !label.is_empty() && landing_labels.iter().any(|seen| seen == &label) {
                continue;
            }
        } else {
            if !label.is_empty() && !direct_labels.iter().any(|seen| seen == &label) {
                direct_labels.push(label.clone());
            }
            if !canonical_host.is_empty()
                && !direct_hosts.iter().any(|seen| seen == &canonical_host)
            {
                direct_hosts.push(canonical_host);
            }
        }
        if candidate.kind == "landing" && !label.is_empty() {
            landing_labels.push(label);
        }
        seen_keys.push(key);
        result.push(candidate.clone());
    }

    let has_non_doi_landing = result.iter().any(|candidate| {
        let host = url_host(&candidate.url);
        candidate.kind == "landing" && host != "doi.org" && host != "dx.doi.org"
    });
    if has_non_doi_landing {
        result.retain(|candidate| {
            let host = url_host(&candidate.url);
            !(candidate.kind == "landing" && (host == "doi.org" || host == "dx.doi.org"))
        });
    }
    result
}

fn is_http_url(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn host_matches(host: &str, domains: &[&str]) -> bool {
    let host = host.trim().trim_start_matches("www.").to_ascii_lowercase();
    domains
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

pub fn url_host(value: &str) -> String {
    Url::parse(value.trim())
        .ok()
        .and_then(|parsed| parsed.host_str().map(ToOwned::to_owned))
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub fn host_label(value: &str) -> String {
    let host = if value.contains("://") {
        url_host(value)
    } else {
        value.trim().to_ascii_lowercase()
    };
    host.trim_start_matches("www.").to_owned()
}

pub fn is_preprint_url(value: &str) -> bool {
    let Ok(parsed) = Url::parse(value.trim()) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let host = host.trim_start_matches("www.");
    if host_matches(host, &PREPRINT_HOSTS) {
        if host == "osf.io" {
            return parsed.path().to_ascii_lowercase().contains("/preprints/");
        }
        return true;
    }
    parsed.path().to_ascii_lowercase().contains("/preprint")
}

pub fn is_preprint_venue(venue: &str) -> bool {
    let venue = venue.trim().to_ascii_lowercase();
    !venue.is_empty()
        && PREPRINT_VENUE_TOKENS
            .iter()
            .any(|token| venue.contains(token))
}

pub fn is_known_publisher_host(host: &str) -> bool {
    host_matches(host, &PUBLISHER_HOSTS)
}

pub fn is_known_oa_host(host: &str) -> bool {
    host_matches(host, &OA_HOSTS)
}

pub fn is_api_url(value: &str) -> bool {
    let Ok(parsed) = Url::parse(value.trim()) else {
        return true;
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    if host.starts_with("api.") || host.contains(".api.") {
        return true;
    }
    if API_HOSTS.contains(&host.as_str()) {
        return true;
    }
    let path = parsed.path().to_ascii_lowercase();
    path.starts_with("/api/") || path.contains("/webservices/rest/")
}

fn version_rank(version: Option<&str>) -> u8 {
    match version
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("publishedversion") | Some("published") => 0,
        Some("acceptedversion") | Some("accepted") => 1,
        Some("submittedversion") | Some("submitted") => 2,
        _ => 3,
    }
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "publisher" => 0,
        "oa" => 1,
        "cached" => 2,
        "other" => 3,
        "preprint" => 4,
        "landing" => 5,
        _ => 6,
    }
}

fn candidate_sort_key(candidate: &PdfSourceCandidate) -> (u8, u8, u8, u8) {
    let preprint = u8::from(candidate.is_preprint || candidate.kind == "preprint");
    let landing = u8::from(candidate.kind == "landing");
    (
        preprint,
        landing,
        version_rank(candidate.version.as_deref()),
        kind_rank(&candidate.kind),
    )
}

pub fn sort_pdf_candidates(candidates: &mut [PdfSourceCandidate]) {
    candidates.sort_by_key(candidate_sort_key);
}

fn merge_candidate(existing: &mut PdfSourceCandidate, incoming: PdfSourceCandidate) {
    if !incoming.label.trim().is_empty()
        && (existing.label.trim().is_empty()
            || (host_label(&existing.label) == existing.label
                && host_label(&incoming.label) != incoming.label))
    {
        existing.label = incoming.label.clone();
    }
    if existing.landing_page_url.is_none() {
        existing.landing_page_url = incoming.landing_page_url;
    }
    if existing.version.is_none() {
        existing.version = incoming.version;
    }
    if existing.host_type.is_none() {
        existing.host_type = incoming.host_type;
    }
    if existing.kind.is_empty()
        || kind_rank(&incoming.kind) < kind_rank(&existing.kind)
        || (existing.is_preprint && !incoming.is_preprint)
    {
        existing.kind = incoming.kind;
        existing.is_preprint = incoming.is_preprint;
    }
    if existing.label.trim().is_empty() {
        existing.label = host_label(&existing.url);
    }
}

pub fn push_candidate(candidates: &mut Vec<PdfSourceCandidate>, candidate: PdfSourceCandidate) {
    let url = candidate.url.trim();
    if url.is_empty() {
        return;
    }
    let key = normalized_url(url);
    if let Some(existing) = candidates
        .iter_mut()
        .find(|item| normalized_url(&item.url) == key)
    {
        merge_candidate(existing, candidate);
        return;
    }
    let mut candidate = candidate;
    candidate.url = key;
    if candidate.label.trim().is_empty() {
        candidate.label = host_label(&candidate.url);
    }
    if candidate.kind.trim().is_empty() {
        candidate.kind = "other".to_owned();
    }
    candidates.push(candidate);
}

pub fn classify_url_candidate(
    url: &str,
    venue: Option<&str>,
    fallback_preprint: bool,
    unknown_kind: &str,
) -> PdfSourceCandidate {
    let host = url_host(url);
    let venue = venue.map(str::trim).filter(|value| !value.is_empty());
    let label = venue
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| host_label(&host));
    let is_preprint = venue.is_some_and(is_preprint_venue)
        || is_preprint_url(url)
        || (fallback_preprint && venue.is_none());
    let kind = if is_preprint {
        "preprint"
    } else if is_known_publisher_host(&host) {
        "publisher"
    } else if is_known_oa_host(&host) {
        "oa"
    } else if fallback_preprint {
        "preprint"
    } else {
        unknown_kind
    };
    PdfSourceCandidate {
        url: normalized_url(url),
        label,
        kind: kind.to_owned(),
        is_preprint,
        landing_page_url: None,
        version: None,
        host_type: None,
    }
}

fn encode_doi_path(doi: &str) -> String {
    let mut encoded = String::new();
    for byte in doi.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/' | b':') {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn encode_doi_component(doi: &str) -> String {
    let mut encoded = String::new();
    for byte in doi.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'~' | b'!' | b'*' | b'\'' | b'(' | b')'
            )
        {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn is_direct_pdf_url(value: &str) -> bool {
    let Ok(parsed) = Url::parse(value.trim()) else {
        return false;
    };
    let path = parsed.path().to_ascii_lowercase();
    path.ends_with(".pdf")
        || path.contains(".full.pdf")
        || path.contains("/pdfdirect/")
        || path.contains("/pdfft")
        || path.ends_with("/pdf")
        || path.contains("/pdf/")
        || path.contains("getpdf.jsp")
        || path.contains("/stamp/")
        || path.contains("/stamppdf/")
}

fn is_likely_article_link(url: &str, label: &str) -> bool {
    let host = url_host(url);
    if host_matches(&host, &["doi.org"]) {
        return true;
    }
    if is_known_publisher_host(&host) || is_preprint_url(url) || is_known_oa_host(&host) {
        return true;
    }
    let label = label.trim().to_ascii_lowercase();
    [
        "article",
        "doi",
        "full text",
        "fulltext",
        "html",
        "journal",
        "pdf",
        "publisher",
        "全文",
        "原文",
        "文章",
        "期刊",
    ]
    .iter()
    .any(|token| label.contains(token))
}

fn is_biorxiv_source(source: &PaperSourceRecord) -> bool {
    let source_name = source.source.to_ascii_lowercase();
    let venue = source.journal.to_ascii_lowercase();
    let url = source.source_url.to_ascii_lowercase();
    source_name.contains("biorxiv")
        || source_name.contains("medrxiv")
        || venue.contains("biorxiv")
        || venue.contains("medrxiv")
        || url.contains("biorxiv.org/content/")
        || url.contains("medrxiv.org/content/")
}

fn source_uses_medrxiv(source: &PaperSourceRecord) -> bool {
    source.source.to_ascii_lowercase().contains("medrxiv")
        || source.journal.to_ascii_lowercase().contains("medrxiv")
        || source
            .source_url
            .to_ascii_lowercase()
            .contains("medrxiv.org")
}

fn biorxiv_pdf_from_source_url(source_url: &str) -> Option<String> {
    let trimmed = source_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.contains("biorxiv.org/content/") && !lower.contains("medrxiv.org/content/") {
        return None;
    }
    let base = trimmed
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    if base.to_ascii_lowercase().ends_with(".pdf") {
        return Some(base.to_owned());
    }
    if base.to_ascii_lowercase().ends_with(".full") {
        return Some(format!("{base}.pdf"));
    }
    Some(format!("{base}.full.pdf"))
}

fn source_version(source: &PaperSourceRecord) -> Option<String> {
    source
        .extra
        .get("version")
        .and_then(|value| {
            value
                .as_u64()
                .map(|number| number.to_string())
                .or_else(|| value.as_str().map(str::trim).map(ToOwned::to_owned))
        })
        .filter(|value| !value.is_empty())
}

fn normalize_pmcid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if let Some(index) = upper.find("PMC") {
        let rest = &upper[index + 3..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            return Some(format!("PMC{digits}"));
        }
    }
    let digits: String = upper.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() >= 4 && digits.len() == upper.len() {
        return Some(format!("PMC{digits}"));
    }
    None
}

fn extract_pmcid_from_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    for marker in [
        "pmc.ncbi.nlm.nih.gov/articles/",
        "europepmc.org/articles/",
        "europepmc.org/article/pmc/",
    ] {
        if let Some(index) = lower.find(marker) {
            let rest = &url[index + marker.len()..];
            let candidate = rest.split(['/', '?', '#']).next().unwrap_or(rest).trim();
            if let Some(pmcid) = normalize_pmcid(candidate) {
                return Some(pmcid);
            }
        }
    }
    None
}

fn extract_pmcid_from_sources(sources: &[PaperSourceRecord]) -> Option<String> {
    for source in sources {
        for key in ["pmcid", "pmc_id", "pmc"] {
            if let Some(value) = source.extra.get(key)
                && let Some(value) = value.as_str()
                && let Some(pmcid) = normalize_pmcid(value)
            {
                return Some(pmcid);
            }
        }
        if let Some(pmcid) = extract_pmcid_from_url(&source.source_url) {
            return Some(pmcid);
        }
    }
    None
}

fn extract_arxiv_id(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("10.48550/arxiv.") {
        let offset = trimmed.len() - rest.len();
        let id = trimmed[offset..].trim_end_matches(".pdf").trim();
        if !id.is_empty() {
            return Some(id.to_owned());
        }
    }
    for marker in ["arxiv.org/abs/", "arxiv.org/pdf/"] {
        if let Some(index) = lower.find(marker) {
            let rest = &trimmed[index + marker.len()..];
            let id = rest
                .split(['?', '#'])
                .next()
                .unwrap_or(rest)
                .trim_end_matches(".pdf")
                .trim_matches('/');
            if !id.is_empty() {
                return Some(id.to_owned());
            }
        }
    }
    None
}

fn source_label(source: &PaperSourceRecord) -> Option<String> {
    let journal = source.journal.trim();
    if !journal.is_empty() && journal != "Library" {
        return Some(journal.to_owned());
    }
    match source.source.trim().to_ascii_lowercase().as_str() {
        "europepmc" => Some("Europe PMC".to_owned()),
        "pubmed" => Some("PubMed".to_owned()),
        "biorxiv" => Some("bioRxiv".to_owned()),
        "medrxiv" => Some("medRxiv".to_owned()),
        _ => {
            let host = host_label(&source.source_url);
            (!host.is_empty()).then_some(host)
        }
    }
}

fn push_deterministic(
    candidates: &mut Vec<PdfSourceCandidate>,
    url: String,
    label: &str,
    kind: &str,
    is_preprint: bool,
) {
    push_candidate(
        candidates,
        PdfSourceCandidate {
            url,
            label: label.to_owned(),
            kind: kind.to_owned(),
            is_preprint,
            landing_page_url: None,
            version: None,
            host_type: None,
        },
    );
}

fn publisher_pdf_from_landing_url(value: &str) -> Option<String> {
    let parsed = Url::parse(value.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host = host.trim_start_matches("www.");
    let path = parsed.path().trim_end_matches('/');
    let lower_path = path.to_ascii_lowercase();
    if lower_path.ends_with(".pdf") {
        return Some(parsed.to_string());
    }
    if host_matches(host, &["nature.com"])
        && let Some(rest) = path.strip_prefix("/articles/")
        && !rest.is_empty()
        && !rest.contains('/')
    {
        return Some(format!("https://www.nature.com/articles/{rest}.pdf"));
    }
    if host_matches(host, &["sciencedirect.com"]) && lower_path.contains("/pii/") {
        let base = value
            .split(['?', '#'])
            .next()
            .unwrap_or(value)
            .trim_end_matches('/');
        return Some(format!("{base}/pdfft?download=true"));
    }
    if host_matches(host, &["ieeexplore.ieee.org"])
        && let Some(query) = parsed.query()
        && let Some(arnumber) = query_param(query, "arnumber")
    {
        return Some(format!(
            "https://ieeexplore.ieee.org/stampPDF/getPDF.jsp?tp=&arnumber={arnumber}"
        ));
    }
    if lower_path.ends_with(".full.pdf+html") {
        return Some(value.replace(".full.pdf+html", ".full.pdf"));
    }
    if lower_path.ends_with(".full+html") {
        return Some(value.replace(".full+html", ".full.pdf"));
    }
    if host_matches(host, &["mdpi.com"]) && !lower_path.ends_with("/pdf") {
        let base = value
            .split(['?', '#'])
            .next()
            .unwrap_or(value)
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

fn deterministic_candidates(
    info: &PaperPdfInfo,
    sources: &[PaperSourceRecord],
) -> Vec<PdfSourceCandidate> {
    let mut candidates = Vec::new();
    let doi = normalize_dedup_doi(&info.doi);
    let info_is_preprint = is_preprint_identifier(&doi, &info.journal);

    let biorxiv_like = doi.starts_with("10.1101/")
        || doi.starts_with("10.64898/")
        || sources.iter().any(is_biorxiv_source)
        || (info_is_preprint
            && (info.journal.to_ascii_lowercase().contains("biorxiv")
                || info.journal.to_ascii_lowercase().contains("medrxiv")));
    if biorxiv_like {
        let use_medrxiv = info.journal.to_ascii_lowercase().contains("medrxiv")
            || sources.iter().any(source_uses_medrxiv);
        let host = if use_medrxiv {
            "www.medrxiv.org"
        } else {
            "www.biorxiv.org"
        };
        let label = if use_medrxiv { "medRxiv" } else { "bioRxiv" };
        for source in sources {
            if !is_biorxiv_source(source) {
                continue;
            }
            if let Some(url) = biorxiv_pdf_from_source_url(&source.source_url) {
                push_deterministic(&mut candidates, url, label, "preprint", true);
            }
            if let Some(version) = source_version(source)
                && !doi.is_empty()
            {
                push_deterministic(
                    &mut candidates,
                    format!("https://{host}/content/{doi}v{version}.full.pdf"),
                    label,
                    "preprint",
                    true,
                );
            }
        }
        if !doi.is_empty() {
            push_deterministic(
                &mut candidates,
                format!("https://{host}/content/{doi}.full.pdf"),
                label,
                "preprint",
                true,
            );
        }
    }

    if let Some(suffix) = doi.strip_prefix("10.1038/") {
        let suffix = suffix.trim_end_matches(".pdf");
        if !suffix.is_empty() {
            push_deterministic(
                &mut candidates,
                format!("https://www.nature.com/articles/{suffix}.pdf"),
                "Nature",
                "publisher",
                false,
            );
        }
    }
    if doi.starts_with("10.1007/") {
        let encoded = encode_doi_component(&doi);
        push_deterministic(
            &mut candidates,
            format!("https://link.springer.com/content/pdf/{encoded}.pdf"),
            "Springer",
            "publisher",
            false,
        );
    }
    if doi.starts_with("10.1002/") || doi.starts_with("10.1111/") {
        let encoded = encode_doi_path(&doi);
        push_deterministic(
            &mut candidates,
            format!("https://onlinelibrary.wiley.com/doi/pdfdirect/{encoded}"),
            "Wiley",
            "publisher",
            false,
        );
    }
    if doi.starts_with("10.1080/") {
        let encoded = encode_doi_path(&doi);
        push_deterministic(
            &mut candidates,
            format!("https://www.tandfonline.com/doi/pdf/{encoded}"),
            "Taylor & Francis",
            "publisher",
            false,
        );
    }
    if doi.starts_with("10.1177/") {
        let encoded = encode_doi_path(&doi);
        push_deterministic(
            &mut candidates,
            format!("https://journals.sagepub.com/doi/pdf/{encoded}"),
            "SAGE",
            "publisher",
            false,
        );
    }

    let arxiv_id = extract_arxiv_id(&doi)
        .or_else(|| {
            info.links
                .iter()
                .find_map(|link| extract_arxiv_id(&link.url))
        })
        .or_else(|| {
            sources
                .iter()
                .find_map(|source| extract_arxiv_id(&source.source_url))
        });
    if let Some(arxiv_id) = arxiv_id {
        push_deterministic(
            &mut candidates,
            format!("https://arxiv.org/pdf/{arxiv_id}"),
            "arXiv",
            "preprint",
            true,
        );
    }

    let pmcid = extract_pmcid_from_sources(sources).or_else(|| {
        info.links
            .iter()
            .find_map(|link| extract_pmcid_from_url(&link.url))
    });
    if let Some(pmcid) = pmcid {
        push_deterministic(
            &mut candidates,
            format!("https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/pdf"),
            "PubMed Central",
            "oa",
            false,
        );
        push_deterministic(
            &mut candidates,
            format!("https://europepmc.org/articles/{pmcid}?pdf=render"),
            "Europe PMC",
            "oa",
            false,
        );
    }

    for source in sources {
        let url = source.source_url.trim();
        if url.is_empty() || !is_http_url(url) || is_api_url(url) {
            continue;
        }
        let label = source_label(source).unwrap_or_else(|| host_label(url));
        let venue_preprint = is_preprint_venue(&label) || is_preprint_url(url);
        if is_direct_pdf_url(url) {
            push_deterministic(
                &mut candidates,
                normalized_url(url),
                &label,
                if venue_preprint { "preprint" } else { "other" },
                venue_preprint,
            );
        } else if let Some(pdf) = publisher_pdf_from_landing_url(url) {
            push_deterministic(
                &mut candidates,
                pdf,
                &label,
                if venue_preprint {
                    "preprint"
                } else {
                    "publisher"
                },
                venue_preprint,
            );
        }
    }

    candidates
}

fn cached_candidate(info: &PaperPdfInfo) -> Option<PdfSourceCandidate> {
    let url = info
        .pdf_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    if !is_http_url(url) {
        return None;
    }
    let fallback_preprint = is_preprint_identifier(&info.doi, &info.journal);
    let journal = info.journal.trim();
    let venue = (!journal.is_empty() && journal != "Library").then_some(journal);
    Some(classify_url_candidate(
        url,
        venue,
        fallback_preprint,
        "cached",
    ))
}

fn landing_candidate(url: &str, label: &str, is_preprint: bool) -> Option<PdfSourceCandidate> {
    let url = url.trim();
    if !is_http_url(url) || is_api_url(url) {
        return None;
    }
    Some(PdfSourceCandidate {
        url: normalized_url(url),
        label: label.to_owned(),
        kind: "landing".to_owned(),
        is_preprint,
        landing_page_url: None,
        version: None,
        host_type: None,
    })
}

fn doi_landing_candidate(
    info: &PaperPdfInfo,
    existing: &[PdfSourceCandidate],
) -> Option<PdfSourceCandidate> {
    let doi = normalize_dedup_doi(&info.doi);
    if doi.is_empty() || doi.starts_with("local:") || !doi.contains('/') {
        return None;
    }
    let url = format!("https://doi.org/{doi}");
    if existing
        .iter()
        .any(|candidate| normalized_url(&candidate.url) == normalized_url(&url))
    {
        return None;
    }
    let journal = info.journal.trim();
    let label = if journal.is_empty() || journal == "Library" {
        "doi.org".to_owned()
    } else {
        journal.to_owned()
    };
    Some(PdfSourceCandidate {
        url,
        label,
        kind: "landing".to_owned(),
        is_preprint: is_preprint_identifier(&doi, &info.journal),
        landing_page_url: None,
        version: None,
        host_type: None,
    })
}

fn collect_pdf_candidates_raw(
    info: &PaperPdfInfo,
    sources: &[PaperSourceRecord],
    oa: &OpenAccessLookup,
) -> Vec<PdfSourceCandidate> {
    let mut candidates = Vec::new();
    let info_is_preprint = is_preprint_identifier(&info.doi, &info.journal);
    let journal = info.journal.trim();
    let venue = (!journal.is_empty() && journal != "Library").then_some(journal);

    for candidate in &oa.candidates {
        push_candidate(&mut candidates, candidate.clone());
    }

    if let Some(pdf_url) = oa
        .pdf_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let mut candidate = classify_url_candidate(
            pdf_url,
            venue,
            info_is_preprint,
            if info_is_preprint { "preprint" } else { "oa" },
        );
        candidate.landing_page_url = oa
            .oa_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .filter(|value| normalized_url(value) != normalized_url(pdf_url))
            .map(ToOwned::to_owned);
        push_candidate(&mut candidates, candidate);
    }
    if let Some(oa_url) = oa
        .oa_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let mut candidate = classify_url_candidate(oa_url, venue, info_is_preprint, "oa");
        candidate.kind = "landing".to_owned();
        candidate.is_preprint =
            is_preprint_venue(venue.unwrap_or("")) || is_preprint_url(oa_url) || info_is_preprint;
        push_candidate(&mut candidates, candidate);
    }

    for candidate in deterministic_candidates(info, sources) {
        push_candidate(&mut candidates, candidate);
    }
    if let Some(candidate) = cached_candidate(info) {
        push_candidate(&mut candidates, candidate);
    }
    if let Some(oa_url) = info
        .oa_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let label = venue
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| host_label(oa_url));
        if let Some(candidate) =
            landing_candidate(oa_url, &label, info_is_preprint || is_preprint_url(oa_url))
        {
            push_candidate(&mut candidates, candidate);
        }
    }
    if let Some(candidate) = doi_landing_candidate(info, &candidates) {
        push_candidate(&mut candidates, candidate);
    }

    for link in &info.links {
        let url = link.url.trim();
        if url.is_empty() || !is_http_url(url) || is_api_url(url) {
            continue;
        }
        if is_direct_pdf_url(url) {
            let candidate = classify_url_candidate(url, None, is_preprint_url(url), "other");
            push_candidate(&mut candidates, candidate);
        } else if is_likely_article_link(url, &link.label)
            && let Some(candidate) = landing_candidate(url, &host_label(url), is_preprint_url(url))
        {
            push_candidate(&mut candidates, candidate);
        }
    }

    for source in sources {
        let url = source.source_url.trim();
        if url.is_empty() || !is_http_url(url) || is_api_url(url) {
            continue;
        }
        let label = source_label(source).unwrap_or_else(|| host_label(url));
        let source_preprint = is_preprint_venue(&label) || is_preprint_url(url);
        if is_direct_pdf_url(url) {
            let candidate = classify_url_candidate(url, Some(&label), source_preprint, "other");
            push_candidate(&mut candidates, candidate);
        } else if let Some(candidate) = landing_candidate(url, &label, source_preprint) {
            push_candidate(&mut candidates, candidate);
        }
    }

    sort_pdf_candidates(&mut candidates);
    candidates
}

/// Collect every discoverable PDF source for a paper, sorted with journal
/// versions before preprints and direct PDF links before landing pages.
pub fn collect_pdf_candidates(
    info: &PaperPdfInfo,
    sources: &[PaperSourceRecord],
    oa: &OpenAccessLookup,
) -> Vec<PdfSourceCandidate> {
    let mut candidates = dedupe_pdf_candidates(&collect_pdf_candidates_raw(info, sources, oa));
    candidates.truncate(MAX_PDF_CANDIDATES);
    candidates
}

/// Candidates used by the automatic download chain. When direct PDF links
/// exist, only those plus landing pages supplied by OA services are tried so
/// offline/unit tests and ordinary downloads do not fetch arbitrary article
/// pages. When no direct PDF exists, article landing pages are used as
/// fallbacks (Zotero-style).
pub fn collect_auto_pdf_candidates(
    info: &PaperPdfInfo,
    sources: &[PaperSourceRecord],
    oa: &OpenAccessLookup,
) -> Vec<PdfSourceCandidate> {
    let all = collect_pdf_candidates_raw(info, sources, oa);
    let direct = dedupe_pdf_candidates(
        &all.iter()
            .filter(|candidate| candidate.kind != "landing")
            .cloned()
            .collect::<Vec<_>>(),
    );

    if !direct.is_empty() {
        let mut result = direct;
        let mut trusted_landings = Vec::new();
        for candidate in &all {
            if candidate.kind != "landing" {
                continue;
            }
            let from_oa = oa.candidates.iter().any(|oa_candidate| {
                oa_candidate.kind == "landing"
                    && normalized_url(&oa_candidate.url) == normalized_url(&candidate.url)
            }) || oa
                .oa_url
                .as_deref()
                .is_some_and(|url| normalized_url(url) == normalized_url(&candidate.url));
            if from_oa {
                push_candidate(&mut trusted_landings, candidate.clone());
            }
        }
        for candidate in &result {
            if let Some(landing) = candidate
                .landing_page_url
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                push_candidate(
                    &mut trusted_landings,
                    PdfSourceCandidate {
                        url: normalized_url(landing),
                        label: candidate.label.clone(),
                        kind: "landing".to_owned(),
                        is_preprint: candidate.is_preprint,
                        landing_page_url: None,
                        version: candidate.version.clone(),
                        host_type: candidate.host_type.clone(),
                    },
                );
            }
        }
        sort_pdf_candidates(&mut trusted_landings);
        let trusted_landings = dedupe_pdf_candidates(&trusted_landings);
        result.extend(trusted_landings);
        sort_pdf_candidates(&mut result);
        result.truncate(8);
        return result;
    }

    let landings: Vec<PdfSourceCandidate> = all
        .into_iter()
        .filter(|candidate| candidate.kind == "landing")
        .collect();
    let mut landings = dedupe_pdf_candidates(&landings);
    landings.truncate(6);
    landings
}

/// Build an ordered, deduplicated list of likely PDF URLs for callers that
/// only need URL strings (such as favorite-paper acquisition).
pub fn deterministic_pdf_urls(info: &PaperPdfInfo, sources: &[PaperSourceRecord]) -> Vec<String> {
    let mut candidates = deterministic_candidates(info, sources);
    if let Some(candidate) = cached_candidate(info) {
        push_candidate(&mut candidates, candidate);
    }
    sort_pdf_candidates(&mut candidates);
    candidates
        .into_iter()
        .map(|candidate| candidate.url)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info(doi: &str, pdf_url: Option<&str>) -> PaperPdfInfo {
        PaperPdfInfo {
            id: "paper-1".to_owned(),
            title: "Title".to_owned(),
            doi: doi.to_owned(),
            journal: String::new(),
            links: Vec::new(),
            pdf_url: pdf_url.map(ToOwned::to_owned),
            oa_url: None,
            pdf_checked_at: None,
        }
    }

    fn source(source: &str, source_url: &str, extra: serde_json::Value) -> PaperSourceRecord {
        PaperSourceRecord {
            paper_id: "paper-1".to_owned(),
            source: source.to_owned(),
            source_id: "id".to_owned(),
            source_url: source_url.to_owned(),
            published: String::new(),
            journal: String::new(),
            issn: String::new(),
            authors: Vec::new(),
            keywords: Vec::new(),
            extra,
            fetched_at: String::new(),
        }
    }

    fn journal_info(doi: &str, journal: &str) -> PaperPdfInfo {
        let mut value = info(doi, None);
        value.journal = journal.to_owned();
        value
    }

    fn candidate(url: &str, label: &str, kind: &str, is_preprint: bool) -> PdfSourceCandidate {
        PdfSourceCandidate {
            url: url.to_owned(),
            label: label.to_owned(),
            kind: kind.to_owned(),
            is_preprint,
            landing_page_url: None,
            version: None,
            host_type: None,
        }
    }

    fn sorted_unique(mut candidates: Vec<PdfSourceCandidate>) -> Vec<PdfSourceCandidate> {
        sort_pdf_candidates(&mut candidates);
        dedupe_pdf_candidates(&candidates)
    }

    #[test]
    fn biorxiv_candidates_prefer_versioned_source_url() {
        let urls = deterministic_pdf_urls(
            &info("10.1101/2025.03.20.644302", None),
            &[source(
                "biorxiv",
                "https://www.biorxiv.org/content/10.1101/2025.03.20.644302v3",
                json!({"version": 3}),
            )],
        );
        assert_eq!(
            urls[0],
            "https://www.biorxiv.org/content/10.1101/2025.03.20.644302v3.full.pdf"
        );
        assert!(urls.iter().any(|url| url.ends_with("644302.full.pdf")));
        assert!(urls.iter().any(|url| url.ends_with("644302v3.full.pdf")));
    }

    #[test]
    fn biorxiv_new_doi_prefix_and_nature_pattern() {
        let urls = deterministic_pdf_urls(&info("10.64898/2026.01.02.123456", None), &[]);
        assert!(
            urls.iter()
                .any(|url| url.contains("10.64898/2026.01.02.123456"))
        );
        let nature = deterministic_pdf_urls(
            &info(
                "10.1038/s41467-026-79597-0",
                Some("https://example.org/cached.pdf"),
            ),
            &[],
        );
        assert_eq!(
            nature[0],
            "https://www.nature.com/articles/s41467-026-79597-0.pdf"
        );
        assert_eq!(nature[1], "https://example.org/cached.pdf");
    }

    #[test]
    fn deduplicates_cached_url_matching_fixed_pattern() {
        let urls = deterministic_pdf_urls(
            &info(
                "10.1038/s41586-026-11422-6",
                Some("https://www.nature.com/articles/s41586-026-11422-6.pdf"),
            ),
            &[],
        );
        assert_eq!(urls.len(), 1);
    }

    #[test]
    fn builds_common_publisher_and_repository_patterns() {
        let springer = deterministic_pdf_urls(&info("10.1007/s12345-026-0001-2", None), &[]);
        assert_eq!(
            springer[0],
            "https://link.springer.com/content/pdf/10.1007%2Fs12345-026-0001-2.pdf"
        );

        let wiley = deterministic_pdf_urls(&info("10.1002/advs.202600001", None), &[]);
        assert_eq!(
            wiley[0],
            "https://onlinelibrary.wiley.com/doi/pdfdirect/10.1002/advs.202600001"
        );

        let taylor = deterministic_pdf_urls(&info("10.1080/00000000.2026.1234567", None), &[]);
        assert_eq!(
            taylor[0],
            "https://www.tandfonline.com/doi/pdf/10.1080/00000000.2026.1234567"
        );

        let sage = deterministic_pdf_urls(&info("10.1177/0000000000000001", None), &[]);
        assert_eq!(
            sage[0],
            "https://journals.sagepub.com/doi/pdf/10.1177/0000000000000001"
        );

        let arxiv = deterministic_pdf_urls(&info("10.48550/arXiv.2601.12345v2", None), &[]);
        assert_eq!(arxiv[0], "https://arxiv.org/pdf/2601.12345v2");
    }

    #[test]
    fn builds_pmc_candidates_from_source_extra() {
        let urls = deterministic_pdf_urls(
            &journal_info("10.1038/s41586-026-0001-1", "Nature"),
            &[source(
                "europepmc",
                "https://europepmc.org/article/MED/123",
                json!({"pmcid": "PMC1234567"}),
            )],
        );
        assert!(
            urls.iter()
                .any(|url| url == "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/pdf")
        );
        assert!(
            urls.iter()
                .any(|url| url == "https://europepmc.org/articles/PMC1234567?pdf=render")
        );
    }

    #[test]
    fn prefers_journal_candidates_over_preprints() {
        let mut oa = OpenAccessLookup {
            ok: true,
            is_oa: true,
            pdf_url: Some(
                "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf".to_owned(),
            ),
            oa_url: Some("https://www.biorxiv.org/content/10.1101/2026.01.01.1".to_owned()),
            source: Some("OpenAlex".to_owned()),
            error: None,
            candidates: vec![
                PdfSourceCandidate {
                    url: "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf".to_owned(),
                    label: "bioRxiv".to_owned(),
                    kind: "preprint".to_owned(),
                    is_preprint: true,
                    landing_page_url: None,
                    version: Some("submittedVersion".to_owned()),
                    host_type: None,
                },
                PdfSourceCandidate {
                    url: "https://www.nature.com/articles/s41586-026-0001-1.pdf".to_owned(),
                    label: "Nature".to_owned(),
                    kind: "publisher".to_owned(),
                    is_preprint: false,
                    landing_page_url: Some(
                        "https://www.nature.com/articles/s41586-026-0001-1".to_owned(),
                    ),
                    version: Some("publishedVersion".to_owned()),
                    host_type: Some("publisher".to_owned()),
                },
            ],
        };
        let candidates = collect_pdf_candidates(
            &journal_info("10.1038/s41586-026-0001-1", "Nature"),
            &[],
            &oa,
        );
        assert_eq!(
            candidates[0].url,
            "https://www.nature.com/articles/s41586-026-0001-1.pdf"
        );
        assert!(!candidates[0].is_preprint);
        let preprint_index = candidates
            .iter()
            .position(|candidate| candidate.is_preprint)
            .expect("preprint candidate");
        assert!(preprint_index > 0);

        // Automatic candidates must not try a publisher landing page before a
        // known preprint when the publisher has no direct PDF yet.
        oa.pdf_url = None;
        let auto =
            collect_auto_pdf_candidates(&journal_info("10.1101/2026.01.01.1", "bioRxiv"), &[], &oa);
        let nature_landing = auto
            .iter()
            .position(|candidate| candidate.kind == "landing" && candidate.label == "Nature");
        let preprint_direct = auto
            .iter()
            .position(|candidate| candidate.kind == "preprint");
        assert!(nature_landing.is_some());
        assert!(preprint_direct.is_some());
        assert!(nature_landing.unwrap() < preprint_direct.unwrap());
    }

    #[test]
    fn deduplicates_biorxiv_version_and_url_variants() {
        let result = sorted_unique(vec![
            candidate(
                "https://www.biorxiv.org/content/10.1101/2026.01.01.1v1.full.pdf",
                "bioRxiv",
                "preprint",
                true,
            ),
            candidate(
                "http://biorxiv.org/content/10.1101/2026.01.01.1.full.pdf?download=true",
                "bioRxiv",
                "preprint",
                true,
            ),
            candidate(
                "https://www.biorxiv.org/content/10.1101/2026.01.01.1v2.full",
                "bioRxiv",
                "preprint",
                true,
            ),
        ]);
        assert_eq!(result.len(), 1);
        assert_eq!(
            result[0].url,
            "https://www.biorxiv.org/content/10.1101/2026.01.01.1v1.full.pdf"
        );
    }

    #[test]
    fn deduplicates_arxiv_pdf_and_abs_variants() {
        let result = sorted_unique(vec![
            candidate(
                "https://arxiv.org/abs/2601.12345v2",
                "arXiv",
                "preprint",
                true,
            ),
            candidate(
                "http://arxiv.org/pdf/2601.12345.pdf",
                "arXiv",
                "preprint",
                true,
            ),
        ]);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn deduplicates_pmc_and_pubmed_identifiers_across_hosts() {
        let pmc = sorted_unique(vec![
            candidate(
                "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/pdf",
                "PMC",
                "oa",
                false,
            ),
            candidate(
                "https://europepmc.org/articles/PMC1234567?pdf=render",
                "Europe PMC",
                "oa",
                false,
            ),
        ]);
        assert_eq!(pmc.len(), 1);
        assert_eq!(
            pmc[0].url,
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/pdf"
        );

        let pmid = sorted_unique(vec![
            candidate(
                "https://pubmed.ncbi.nlm.nih.gov/12345678/",
                "PubMed",
                "landing",
                false,
            ),
            candidate(
                "https://europepmc.org/article/MED/12345678",
                "Europe PMC",
                "landing",
                false,
            ),
        ]);
        assert_eq!(pmid.len(), 1);
    }

    #[test]
    fn deduplicates_publisher_pdf_and_landing_page_pairs() {
        let pairs = [
            (
                "https://link.springer.com/content/pdf/10.1007%2Fs12345-026-0001-2.pdf",
                "https://link.springer.com/article/10.1007/s12345-026-0001-2",
            ),
            (
                "https://onlinelibrary.wiley.com/doi/pdfdirect/10.1002/advs.202600001",
                "https://onlinelibrary.wiley.com/doi/10.1002/advs.202600001",
            ),
            (
                "https://www.tandfonline.com/doi/pdf/10.1080/00000000.2026.1234567",
                "https://www.tandfonline.com/doi/full/10.1080/00000000.2026.1234567",
            ),
            (
                "https://journals.sagepub.com/doi/pdf/10.1177/0000000000000001",
                "https://journals.sagepub.com/doi/10.1177/0000000000000001",
            ),
            (
                "https://www.sciencedirect.com/science/article/pii/S1234567890/pdfft?download=true",
                "https://www.sciencedirect.com/science/article/pii/S1234567890",
            ),
            (
                "https://www.mdpi.com/1234-5678/12/1/123/pdf",
                "https://www.mdpi.com/1234-5678/12/1/123",
            ),
            (
                "https://ieeexplore.ieee.org/stampPDF/getPDF.jsp?tp=&arnumber=1234567",
                "https://ieeexplore.ieee.org/document/1234567",
            ),
        ];
        for (pdf_url, landing_url) in pairs {
            let result = sorted_unique(vec![
                candidate(landing_url, "Publisher", "landing", false),
                candidate(pdf_url, "Publisher", "publisher", false),
            ]);
            assert_eq!(result.len(), 1, "expected one source for {pdf_url}");
            assert_eq!(result[0].url, pdf_url);
        }
    }

    #[test]
    fn deduplicates_doi_landing_pages_and_drops_doi_when_other_landing_exists() {
        let doi_only = sorted_unique(vec![
            candidate("https://doi.org/10.1000/abc", "doi.org", "landing", false),
            candidate(
                "http://dx.doi.org/10.1000/ABC#section",
                "doi.org",
                "landing",
                false,
            ),
        ]);
        assert_eq!(doi_only.len(), 1);

        let with_landing = sorted_unique(vec![
            candidate("https://doi.org/10.1000/abc", "doi.org", "landing", false),
            candidate("https://example.org/article", "Example", "landing", false),
        ]);
        assert_eq!(with_landing.len(), 1);
        assert_eq!(with_landing[0].url, "https://example.org/article");
    }

    #[test]
    fn dedupe_keeps_distinct_journal_and_preprint_sources() {
        let publisher_url = "https://www.nature.com/articles/s41586-026-0001-1.pdf";
        let preprint_url = "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf";
        let result = sorted_unique(vec![
            candidate(preprint_url, "bioRxiv", "preprint", true),
            candidate(publisher_url, "Nature", "publisher", false),
        ]);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].url, publisher_url);
        assert_eq!(result[1].url, preprint_url);
    }

    #[test]
    fn collect_pdf_candidates_dedupes_equivalent_oa_sources() {
        let publisher_url = "https://www.nature.com/articles/s41586-026-0001-1.pdf";
        let oa = OpenAccessLookup {
            ok: true,
            is_oa: true,
            pdf_url: Some(publisher_url.to_owned()),
            oa_url: Some("https://www.nature.com/articles/s41586-026-0001-1".to_owned()),
            source: Some("OpenAlex".to_owned()),
            error: None,
            candidates: vec![
                candidate(
                    "https://www.nature.com/articles/s41586-026-0001-1.pdf?utm_source=openalex",
                    "Nature",
                    "publisher",
                    false,
                ),
                candidate(
                    "https://www.nature.com/articles/s41586-026-0001-1",
                    "Nature",
                    "landing",
                    false,
                ),
                candidate(
                    "http://nature.com/articles/s41586-026-0001-1.pdf",
                    "Nature",
                    "publisher",
                    false,
                ),
            ],
        };
        let paper = journal_info("10.1038/s41586-026-0001-1", "Nature");
        let candidates = collect_pdf_candidates(&paper, &[], &oa);
        let nature_direct: Vec<_> = candidates
            .iter()
            .filter(|item| item.kind != "landing" && item.url.contains("s41586-026-0001-1.pdf"))
            .collect();
        assert_eq!(nature_direct.len(), 1);
        assert!(nature_direct[0].url.contains("s41586-026-0001-1.pdf"));
        assert!(
            !candidates
                .iter()
                .any(|item| item.kind == "landing" && item.label == "Nature")
        );

        let auto = collect_auto_pdf_candidates(&paper, &[], &oa);
        let auto_direct: Vec<_> = auto
            .iter()
            .filter(|item| item.kind != "landing" && item.url.contains("s41586-026-0001-1.pdf"))
            .collect();
        assert_eq!(auto_direct.len(), 1);
    }
}
