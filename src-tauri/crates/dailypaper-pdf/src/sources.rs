//! Deterministic PDF URLs for publishers with stable download patterns.

use dailypaper_storage::{PaperPdfInfo, PaperSourceRecord};
use url::Url;

/// Build an ordered, deduplicated list of likely PDF URLs: bioRxiv's
/// fixed `.full.pdf` content path, Nature's fixed article PDF path, then any
/// cached PDF URL from an earlier lookup.
pub fn deterministic_pdf_urls(info: &PaperPdfInfo, sources: &[PaperSourceRecord]) -> Vec<String> {
    let mut urls = Vec::new();
    let doi = normalize_doi(&info.doi);
    if is_biorxiv_doi(&doi)
        || sources.iter().any(|source| {
            source.source.to_ascii_lowercase().contains("biorxiv")
                || source
                    .source_url
                    .to_ascii_lowercase()
                    .contains("biorxiv.org")
        })
    {
        for source in sources {
            if !is_biorxiv_source(source) {
                continue;
            }
            if let Some(url) = biorxiv_pdf_from_source_url(&source.source_url) {
                push_unique(&mut urls, url);
            }
            if let Some(version) = source
                .extra
                .get("version")
                .and_then(|value| {
                    value
                        .as_u64()
                        .map(|number| number.to_string())
                        .or_else(|| value.as_str().map(str::trim).map(ToOwned::to_owned))
                })
                .filter(|value| !value.is_empty())
            {
                push_unique(
                    &mut urls,
                    format!("https://www.biorxiv.org/content/{doi}v{version}.full.pdf"),
                );
            }
        }
        if !doi.is_empty() {
            push_unique(
                &mut urls,
                format!("https://www.biorxiv.org/content/{doi}.full.pdf"),
            );
        }
    }
    if let Some(suffix) = doi.strip_prefix("10.1038/")
        && !suffix.is_empty()
    {
        let suffix = suffix.trim_end_matches(".pdf");
        push_unique(
            &mut urls,
            format!("https://www.nature.com/articles/{suffix}.pdf"),
        );
    }
    if let Some(pdf_url) = info
        .pdf_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        push_unique(&mut urls, pdf_url.to_owned());
    }
    urls
}

fn normalize_doi(doi: &str) -> String {
    let trimmed = doi.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ] {
        if lower.starts_with(prefix) {
            return trimmed[prefix.len()..].trim().to_ascii_lowercase();
        }
    }
    trimmed.to_ascii_lowercase()
}

fn is_biorxiv_doi(doi: &str) -> bool {
    let lower = doi.to_ascii_lowercase();
    lower.starts_with("10.1101/") || lower.starts_with("10.64898/")
}

fn is_biorxiv_source(source: &PaperSourceRecord) -> bool {
    source.source.to_ascii_lowercase().contains("biorxiv")
        || source
            .source_url
            .to_ascii_lowercase()
            .contains("biorxiv.org/content/")
}

fn biorxiv_pdf_from_source_url(source_url: &str) -> Option<String> {
    let trimmed = source_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.contains("biorxiv.org/content/") {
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

fn push_unique(urls: &mut Vec<String>, url: String) {
    let normalized = Url::parse(&url)
        .map(|parsed| parsed.to_string())
        .unwrap_or(url);
    if !urls.iter().any(|existing| existing == &normalized) {
        urls.push(normalized);
    }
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
}
