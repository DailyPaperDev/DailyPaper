//! Open-access PDF lookup through OpenAlex with Unpaywall as fallback.

use std::time::Duration;

use dailypaper_net::SharedClient;
use reqwest::{Client, StatusCode, header::ACCEPT};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenAccessLookup {
    pub ok: bool,
    pub is_oa: bool,
    pub pdf_url: Option<String>,
    pub oa_url: Option<String>,
    pub source: Option<String>,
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
    let text = value?.as_str()?;
    if text.starts_with("https://") || text.starts_with("http://") {
        Some(text.to_owned())
    } else {
        None
    }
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
            error: None,
        }),
        Some(Ok(work)) => from_unpaywall(&work),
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
    let client = lookup_client().client();
    let primary = from_openalex_remote(&client, doi, endpoints).await;
    if primary
        .as_ref()
        .is_some_and(|result| result.pdf_url.is_some() || result.oa_url.is_some())
    {
        return primary.expect("checked above");
    }
    let fallback = from_unpaywall_remote(&client, doi, endpoints).await;
    if fallback
        .as_ref()
        .is_some_and(|result| result.pdf_url.is_some() || result.oa_url.is_some())
    {
        return fallback.expect("checked above");
    }
    if let Some(primary) = primary.filter(|result| result.ok) {
        return primary;
    }
    if let Some(fallback) = fallback.filter(|result| result.ok) {
        return fallback;
    }
    unavailable()
}

pub async fn lookup_open_access(doi: &str) -> OpenAccessLookup {
    lookup_open_access_with_endpoints(doi, &OpenAccessEndpoints::default()).await
}
