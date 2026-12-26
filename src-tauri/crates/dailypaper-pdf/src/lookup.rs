//! Open-access PDF lookup through OpenAlex with Unpaywall as fallback.

use std::time::Duration;

use dailypaper_net::SharedClient;
use reqwest::{Client, StatusCode, header::ACCEPT};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sources::{
    PdfSourceCandidate, dedupe_pdf_candidates, host_label, is_known_publisher_host,
    is_preprint_url, is_preprint_venue, push_candidate, sort_pdf_candidates, url_host,
};

const USER_AGENT: &str = "DailyPaper/0.4.0 (mailto:research@example.org)";
const LOOKUP_MAILTO: &str = "research@example.org";
const LOOKUP_TIMEOUT_SECONDS: u64 = 12;
const UNAVAILABLE_MESSAGE: &str = "开放获取服务暂时不可用，请稍后重试";

#[derive(Clone, Debug)]
pub struct OpenAccessEndpoints {
    pub openalex: String,
    pub unpaywall: String,
    pub mailto: String,
}

impl Default for OpenAccessEndpoints {
    fn default() -> Self {
        Self {
            openalex: "https://api.openalex.org/works/https://doi.org/".to_owned(),
            unpaywall: "https://api.unpaywall.org/v2/".to_owned(),
            mailto: LOOKUP_MAILTO.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenAccessLookup {
    pub ok: bool,
    pub is_oa: bool,
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<PdfSourceCandidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn unavailable() -> OpenAccessLookup {
    OpenAccessLookup {
        ok: false,
        is_oa: false,
        pdf_url: None,
        oa_url: None,
        source: None,
        candidates: Vec::new(),
        error: Some(UNAVAILABLE_MESSAGE.to_owned()),
    }
}

fn encode_doi(doi: &str) -> String {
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

fn is_http_url(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.starts_with("https://") || text.starts_with("http://") {
        Some(text.to_owned())
    } else {
        None
    }
}

fn optional_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned)
}

fn location_candidate(
    pdf_url: Option<String>,
    landing_page_url: Option<String>,
    venue: Option<String>,
    host_type: Option<String>,
    version: Option<String>,
) -> Option<PdfSourceCandidate> {
    let is_preprint = venue.as_deref().is_some_and(is_preprint_venue)
        || pdf_url.as_deref().is_some_and(is_preprint_url)
        || landing_page_url.as_deref().is_some_and(is_preprint_url);
    if let Some(url) = pdf_url {
        let host = url_host(&url);
        let kind = if is_preprint {
            "preprint"
        } else if host_type.as_deref() == Some("publisher") || is_known_publisher_host(&host) {
            "publisher"
        } else {
            "oa"
        };
        let label = venue.unwrap_or_else(|| host_label(&host));
        Some(PdfSourceCandidate {
            url,
            label,
            kind: kind.to_owned(),
            is_preprint,
            landing_page_url,
            version,
            host_type,
        })
    } else if let Some(url) = landing_page_url {
        let host = url_host(&url);
        let label = venue.unwrap_or_else(|| host_label(&host));
        Some(PdfSourceCandidate {
            url,
            label,
            kind: "landing".to_owned(),
            is_preprint,
            landing_page_url: None,
            version,
            host_type,
        })
    } else {
        None
    }
}

fn openalex_candidate(location: &serde_json::Map<String, Value>) -> Option<PdfSourceCandidate> {
    let pdf_url = is_http_url(location.get("pdf_url"));
    let landing_page_url = is_http_url(location.get("landing_page_url"));
    let source = location.get("source").and_then(Value::as_object);
    let venue = source.and_then(|object| optional_string(object.get("display_name")));
    let host_type = source
        .and_then(|object| object.get("type"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| {
            if text.eq_ignore_ascii_case("repository") {
                "repository".to_owned()
            } else {
                "publisher".to_owned()
            }
        });
    let version = optional_string(location.get("version"));
    location_candidate(pdf_url, landing_page_url, venue, host_type, version)
}

fn unpaywall_candidate(location: &serde_json::Map<String, Value>) -> Option<PdfSourceCandidate> {
    let pdf_url = is_http_url(location.get("url_for_pdf"));
    let landing_page_url = is_http_url(location.get("url_for_landing_page"))
        .or_else(|| is_http_url(location.get("url")));
    let venue = optional_string(location.get("journal_name"))
        .or_else(|| optional_string(location.get("publisher")));
    let host_type = optional_string(location.get("host_type"));
    let version = optional_string(location.get("version"));
    location_candidate(pdf_url, landing_page_url, venue, host_type, version)
}

fn collect_openalex_candidates(work: &serde_json::Map<String, Value>) -> Vec<PdfSourceCandidate> {
    let mut candidates = Vec::new();
    if let Some(best) = work.get("best_oa_location").and_then(Value::as_object)
        && let Some(candidate) = openalex_candidate(best)
    {
        push_candidate(&mut candidates, candidate);
    }
    if let Some(locations) = work.get("locations").and_then(Value::as_array) {
        for location in locations {
            if let Some(object) = location.as_object()
                && let Some(candidate) = openalex_candidate(object)
            {
                push_candidate(&mut candidates, candidate);
            }
        }
    }
    sort_pdf_candidates(&mut candidates);
    dedupe_pdf_candidates(&candidates)
}

fn collect_unpaywall_candidates(work: &serde_json::Map<String, Value>) -> Vec<PdfSourceCandidate> {
    let mut candidates = Vec::new();
    if let Some(best) = work.get("best_oa_location").and_then(Value::as_object)
        && let Some(candidate) = unpaywall_candidate(best)
    {
        push_candidate(&mut candidates, candidate);
    }
    if let Some(locations) = work.get("oa_locations").and_then(Value::as_array) {
        for location in locations {
            if let Some(object) = location.as_object()
                && let Some(candidate) = unpaywall_candidate(object)
            {
                push_candidate(&mut candidates, candidate);
            }
        }
    }
    sort_pdf_candidates(&mut candidates);
    dedupe_pdf_candidates(&candidates)
}

async fn fetch_json(client: &Client, url: &str) -> Option<Result<Value, ()>> {
    let response = client
        .get(url)
        .header(ACCEPT, "application/json")
        .send()
        .await
        .ok()?;
    if response.status() == StatusCode::NOT_FOUND {
        return Some(Err(()));
    }
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().await.ok().map(Ok)
}

fn from_openalex(work: &Value) -> Option<OpenAccessLookup> {
    let work = work.as_object()?;
    let locations = work
        .get("locations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let best = work
        .get("best_oa_location")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut pdf_url = is_http_url(best.get("pdf_url"));
    if pdf_url.is_none() {
        pdf_url = locations
            .iter()
            .filter_map(Value::as_object)
            .find_map(|location| is_http_url(location.get("pdf_url")));
    }
    let best_present = !best.is_empty();
    let open_access_is_oa = work
        .get("open_access")
        .and_then(Value::as_object)
        .and_then(|open| open.get("is_oa"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut oa_url = is_http_url(best.get("landing_page_url"));
    if oa_url.is_none() && (best_present || open_access_is_oa) {
        oa_url = locations
            .iter()
            .filter_map(Value::as_object)
            .find_map(|location| is_http_url(location.get("landing_page_url")));
    }
    Some(OpenAccessLookup {
        ok: true,
        is_oa: open_access_is_oa || best_present,
        pdf_url,
        oa_url,
        source: Some("OpenAlex".to_owned()),
        candidates: collect_openalex_candidates(work),
        error: None,
    })
}

fn from_unpaywall(work: &Value) -> Option<OpenAccessLookup> {
    let work = work.as_object()?;
    let best = work
        .get("best_oa_location")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let pdf_url = is_http_url(best.get("url_for_pdf"));
    let mut oa_url = is_http_url(best.get("url_for_landing_page"));
    if oa_url.is_none() {
        oa_url = is_http_url(best.get("url"));
    }
    Some(OpenAccessLookup {
        ok: true,
        is_oa: work.get("is_oa").and_then(Value::as_bool).unwrap_or(false),
        pdf_url,
        oa_url,
        source: Some("Unpaywall".to_owned()),
        candidates: collect_unpaywall_candidates(work),
        error: None,
    })
}

async fn from_openalex_remote(
    client: &Client,
    doi: &str,
    endpoints: &OpenAccessEndpoints,
) -> Option<OpenAccessLookup> {
    let url = format!(
        "{}{}?mailto={}",
        endpoints.openalex,
        encode_doi(doi),
        encode_doi(&endpoints.mailto)
    );
    match fetch_json(client, &url).await {
        None => None,
        Some(Err(())) => Some(OpenAccessLookup {
            ok: true,
            is_oa: false,
            pdf_url: None,
            oa_url: None,
            source: Some("OpenAlex".to_owned()),
            candidates: Vec::new(),
            error: None,
        }),
        Some(Ok(work)) => from_openalex(&work),
    }
}

async fn from_unpaywall_remote(
    client: &Client,
    doi: &str,
    endpoints: &OpenAccessEndpoints,
) -> Option<OpenAccessLookup> {
    let encoded_mail = endpoints.mailto.replace('@', "%40");
    let url = format!(
        "{}{}?email={encoded_mail}",
        endpoints.unpaywall,
        encode_doi(doi)
    );
    match fetch_json(client, &url).await {
        None => None,
        Some(Err(())) => Some(OpenAccessLookup {
            ok: true,
            is_oa: false,
            pdf_url: None,
            oa_url: None,
            source: Some("Unpaywall".to_owned()),
            candidates: Vec::new(),
            error: None,
        }),
        Some(Ok(work)) => from_unpaywall(&work),
    }
}

fn has_pdf(result: &OpenAccessLookup) -> bool {
    result.ok && result.pdf_url.is_some()
}

fn has_link(result: &OpenAccessLookup) -> bool {
    result.ok && (result.pdf_url.is_some() || result.oa_url.is_some())
}

fn merge_lookup_results(
    primary: Option<OpenAccessLookup>,
    fallback: Option<OpenAccessLookup>,
) -> OpenAccessLookup {
    let mut candidates = Vec::new();
    for result in [primary.as_ref(), fallback.as_ref()].into_iter().flatten() {
        for candidate in &result.candidates {
            push_candidate(&mut candidates, candidate.clone());
        }
    }
    sort_pdf_candidates(&mut candidates);
    let candidates = dedupe_pdf_candidates(&candidates);

    let best_pdf = candidates
        .iter()
        .find(|candidate| candidate.kind != "landing")
        .cloned();
    let any_oa = primary.as_ref().is_some_and(|lookup| lookup.is_oa)
        || fallback.as_ref().is_some_and(|lookup| lookup.is_oa)
        || !candidates.is_empty();

    let chosen =
        if let Some(best_pdf) = best_pdf.as_ref() {
            let primary_matches = primary.as_ref().is_some_and(|result| {
                result.pdf_url.as_deref().map(str::trim) == Some(best_pdf.url.as_str())
                    || result.candidates.iter().any(|candidate| {
                        candidate.url == best_pdf.url && candidate.kind != "landing"
                    })
            });
            if primary_matches {
                primary
            } else if fallback.as_ref().is_some_and(|result| {
                result.pdf_url.as_deref().map(str::trim) == Some(best_pdf.url.as_str())
                    || result.candidates.iter().any(|candidate| {
                        candidate.url == best_pdf.url && candidate.kind != "landing"
                    })
            }) {
                fallback
            } else if primary.as_ref().is_some_and(|result| result.ok) {
                primary
            } else {
                fallback
            }
        } else if primary.as_ref().is_some_and(has_pdf) {
            primary
        } else if fallback.as_ref().is_some_and(has_pdf) {
            fallback
        } else if primary.as_ref().is_some_and(has_link) {
            primary
        } else if fallback.as_ref().is_some_and(has_link) {
            fallback
        } else if primary.as_ref().is_some_and(|result| result.ok) {
            primary
        } else if fallback.as_ref().is_some_and(|result| result.ok) {
            fallback
        } else {
            None
        };

    match chosen {
        Some(mut result) => {
            if let Some(best_pdf) = best_pdf.as_ref() {
                result.pdf_url = Some(best_pdf.url.clone());
                if result.oa_url.is_none() {
                    result.oa_url = candidates
                        .iter()
                        .find(|candidate| candidate.kind == "landing")
                        .map(|candidate| candidate.url.clone());
                }
            }
            result.is_oa = result.is_oa || any_oa;
            result.candidates = candidates;
            result
        }
        None => unavailable(),
    }
}

static LOOKUP_CLIENT: std::sync::OnceLock<SharedClient> = std::sync::OnceLock::new();

fn lookup_client() -> &'static SharedClient {
    LOOKUP_CLIENT.get_or_init(|| {
        SharedClient::new(|builder| {
            builder
                .timeout(Duration::from_secs(LOOKUP_TIMEOUT_SECONDS))
                .user_agent(USER_AGENT)
        })
    })
}

pub async fn lookup_open_access_with_endpoints(
    doi: &str,
    endpoints: &OpenAccessEndpoints,
) -> OpenAccessLookup {
    let trimmed = doi.trim();
    if trimmed.is_empty() {
        return unavailable();
    }
    let client = lookup_client().client();
    let (primary, fallback) = tokio::join!(
        from_openalex_remote(&client, trimmed, endpoints),
        from_unpaywall_remote(&client, trimmed, endpoints)
    );
    merge_lookup_results(primary, fallback)
}

pub async fn lookup_open_access(doi: &str) -> OpenAccessLookup {
    lookup_open_access_with_endpoints(doi, &OpenAccessEndpoints::default()).await
}
