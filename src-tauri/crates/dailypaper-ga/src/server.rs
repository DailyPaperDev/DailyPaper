use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::{JoinHandle, JoinSet},
    time,
};
use url::Url;

use crate::{GaConfig, GaError, client_id::validate_client_id, util::new_session_token};

const ANALYTICS_HTML: &str = include_str!("assets/analytics.html");
const BOOTSTRAP_TEMPLATE: &str = include_str!("assets/bootstrap.js");
const MEASUREMENT_ID_PLACEHOLDER: &str = "__DAILYPAPER_GA_MEASUREMENT_ID__";
const DEBUG_MODE_PLACEHOLDER: &str = "__DAILYPAPER_GA_DEBUG_MODE__";
const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_CALLBACK_BODY_BYTES: usize = 64;
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);
const EVENT_CHANNEL_CAPACITY: usize = 16;
const REQUEST_ID_HEX_LENGTH: usize = 32;

pub const ANALYTICS_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self' https://www.googletagmanager.com https://*.googletagmanager.com; connect-src 'self' https://www.google-analytics.com https://*.google-analytics.com https://*.analytics.google.com https://*.googletagmanager.com; img-src data: https://www.google-analytics.com https://*.google-analytics.com; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; object-src 'none'";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerEvent {
    Ready,
    LoadFailed,
    Acknowledged(String),
}

struct ServerState {
    token: String,
    bootstrap: Arc<str>,
    events: mpsc::Sender<ServerEvent>,
}

pub struct LoopbackServer {
    page_url: Url,
    events: mpsc::Receiver<ServerEvent>,
    task: JoinHandle<()>,
}

impl LoopbackServer {
    pub async fn start(config: &GaConfig) -> Result<Self, GaError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| GaError::Server(format!("无法绑定回环端口：{error}")))?;
        let address = listener
            .local_addr()
            .map_err(|error| GaError::Server(format!("无法读取回环地址：{error}")))?;
        let token = new_session_token();
        let bootstrap = BOOTSTRAP_TEMPLATE
            .replace(MEASUREMENT_ID_PLACEHOLDER, config.measurement_id())
            .replace(
                DEBUG_MODE_PLACEHOLDER,
                if config.debug_mode() { "true" } else { "false" },
            );
        if bootstrap.contains(MEASUREMENT_ID_PLACEHOLDER)
            || bootstrap.contains(DEBUG_MODE_PLACEHOLDER)
        {
            return Err(GaError::Server("Analytics bootstrap 模板无效".to_owned()));
        }
        let (event_tx, event_rx) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
        let state = Arc::new(ServerState {
            token: token.clone(),
            bootstrap: bootstrap.into(),
            events: event_tx,
        });
        let task = tokio::spawn(run_server(listener, state));
        let page_url = Url::parse(&format!("http://{address}/a/{token}/"))?;
        Ok(Self {
            page_url,
            events: event_rx,
            task,
        })
    }

    pub fn page_url(&self) -> &Url {
        &self.page_url
    }

    pub fn page_url_for_client(&self, client_id: &str) -> Result<Url, GaError> {
        validate_client_id(client_id)?;
        let mut url = self.page_url.clone();
        url.query_pairs_mut().append_pair("cid", client_id);
        Ok(url)
    }

    pub fn events_mut(&mut self) -> &mut mpsc::Receiver<ServerEvent> {
        &mut self.events
    }

    pub fn abort(&self) {
        self.task.abort();
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn run_server(listener: TcpListener, state: Arc<ServerState>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        connections.spawn(handle_connection(stream, Arc::clone(&state)));
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Analytics loopback accept failed");
                        time::sleep(Duration::from_millis(25)).await;
                    }
                }
            }
            joined = connections.join_next(), if !connections.is_empty() => {
                if let Some(Err(error)) = joined
                    && !error.is_cancelled()
                {
                    tracing::debug!(%error, "Analytics loopback connection failed");
                }
            }
        }
    }
}

async fn handle_connection(mut stream: TcpStream, state: Arc<ServerState>) {
    let result = time::timeout(CONNECTION_TIMEOUT, serve_connection(&mut stream, &state)).await;
    if result.is_err() {
        tracing::debug!("Analytics loopback connection timed out");
    }
    let _ = stream.shutdown().await;
}

async fn serve_connection(stream: &mut TcpStream, state: &ServerState) -> std::io::Result<()> {
    let response = match read_request(stream).await {
        Ok(request) => route_request(&request, state),
        Err(RequestReadError::BadRequest) => HttpResponse::status(400, "Bad Request"),
        Err(RequestReadError::HeaderTooLarge) => {
            HttpResponse::status(431, "Request Header Fields Too Large")
        }
        Err(RequestReadError::PayloadTooLarge) => HttpResponse::status(413, "Payload Too Large"),
        Err(RequestReadError::Io(error)) => return Err(error),
    };
    write_response(stream, &response).await
}

struct Request {
    method: String,
    target: String,
    body: Vec<u8>,
}

enum RequestReadError {
    BadRequest,
    HeaderTooLarge,
    PayloadTooLarge,
    Io(std::io::Error),
}

async fn read_request(stream: &mut TcpStream) -> Result<Request, RequestReadError> {
    let mut buffer = Vec::with_capacity(1024);
    let head_end = loop {
        if let Some(index) = find_bytes(&buffer, b"\r\n\r\n") {
            break index;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(RequestReadError::HeaderTooLarge);
        }
        let mut chunk = [0_u8; 1024];
        let count = stream
            .read(&mut chunk)
            .await
            .map_err(RequestReadError::Io)?;
        if count == 0 {
            return Err(RequestReadError::BadRequest);
        }
        buffer.extend_from_slice(&chunk[..count]);
    };
    if head_end > MAX_HEADER_BYTES {
        return Err(RequestReadError::HeaderTooLarge);
    }

    let head =
        std::str::from_utf8(&buffer[..head_end]).map_err(|_| RequestReadError::BadRequest)?;
    let mut lines = head.split("\r\n");
    let mut request_parts = lines
        .next()
        .ok_or(RequestReadError::BadRequest)?
        .split_ascii_whitespace();
    let method = request_parts.next().ok_or(RequestReadError::BadRequest)?;
    let target = request_parts.next().ok_or(RequestReadError::BadRequest)?;
    let version = request_parts.next().ok_or(RequestReadError::BadRequest)?;
    if request_parts.next().is_some()
        || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
        || !method.bytes().all(|byte| byte.is_ascii_uppercase())
        || !target.starts_with('/')
    {
        return Err(RequestReadError::BadRequest);
    }
    let method = method.to_owned();
    let target = target.to_owned();

    let mut content_length = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':').ok_or(RequestReadError::BadRequest)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(RequestReadError::BadRequest);
        }
        if name.eq_ignore_ascii_case("content-length") {
            let parsed = value
                .trim()
                .parse::<usize>()
                .map_err(|_| RequestReadError::BadRequest)?;
            if content_length.replace(parsed).is_some() {
                return Err(RequestReadError::BadRequest);
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(RequestReadError::BadRequest);
        }
    }
    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_CALLBACK_BODY_BYTES {
        return Err(RequestReadError::PayloadTooLarge);
    }

    let body_start = head_end + 4;
    let body_end = body_start + content_length;
    while buffer.len() < body_end {
        let remaining = body_end - buffer.len();
        let mut chunk = [0_u8; 1024];
        let read_len = remaining.min(chunk.len());
        let count = stream
            .read(&mut chunk[..read_len])
            .await
            .map_err(RequestReadError::Io)?;
        if count == 0 {
            return Err(RequestReadError::BadRequest);
        }
        buffer.extend_from_slice(&chunk[..count]);
    }

    Ok(Request {
        method,
        target,
        body: buffer[body_start..body_end].to_vec(),
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn route_request(request: &Request, state: &ServerState) -> HttpResponse {
    let path = request.target.split('?').next().unwrap_or_default();
    let base = format!("/a/{}", state.token);
    let page_path = format!("{base}/");
    let bootstrap_path = format!("{base}/bootstrap.js");
    let status_path = format!("{base}/status");
    let ack_prefix = format!("{base}/ack/");

    if path == page_path {
        if request.method != "GET" {
            return HttpResponse::method_not_allowed("GET");
        }
        return HttpResponse::new(
            200,
            "OK",
            Some("text/html; charset=utf-8"),
            ANALYTICS_HTML.as_bytes().to_vec(),
        );
    }

    if path == bootstrap_path {
        if request.method != "GET" {
            return HttpResponse::method_not_allowed("GET");
        }
        return HttpResponse::new(
            200,
            "OK",
            Some("application/javascript; charset=utf-8"),
            state.bootstrap.as_bytes().to_vec(),
        );
    }

    if path == status_path {
        if request.method != "POST" {
            return HttpResponse::method_not_allowed("POST");
        }
        let event = match request.body.as_slice() {
            b"ready" => ServerEvent::Ready,
            b"load_failed" => ServerEvent::LoadFailed,
            _ => return HttpResponse::status(400, "Bad Request"),
        };
        return send_event(state, event);
    }

    if let Some(request_id) = path.strip_prefix(&ack_prefix) {
        if request.method != "POST" {
            return HttpResponse::method_not_allowed("POST");
        }
        if request_id.len() != REQUEST_ID_HEX_LENGTH
            || !request_id.bytes().all(|byte| byte.is_ascii_hexdigit())
            || request.body.as_slice() != b"processed"
        {
            return HttpResponse::status(400, "Bad Request");
        }
        return send_event(
            state,
            ServerEvent::Acknowledged(request_id.to_ascii_lowercase()),
        );
    }

    HttpResponse::status(404, "Not Found")
}

fn send_event(state: &ServerState, event: ServerEvent) -> HttpResponse {
    match state.events.try_send(event) {
        Ok(()) => HttpResponse::status(204, "No Content"),
        Err(mpsc::error::TrySendError::Full(_)) => HttpResponse::status(429, "Too Many Requests"),
        Err(mpsc::error::TrySendError::Closed(_)) => HttpResponse::status(410, "Gone"),
    }
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: Option<&'static str>,
    allow: Option<&'static str>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn new(
        status: u16,
        reason: &'static str,
        content_type: Option<&'static str>,
        body: Vec<u8>,
    ) -> Self {
        Self {
            status,
            reason,
            content_type,
            allow: None,
            body,
        }
    }

    fn status(status: u16, reason: &'static str) -> Self {
        Self::new(status, reason, None, Vec::new())
    }

    fn method_not_allowed(allow: &'static str) -> Self {
        Self {
            status: 405,
            reason: "Method Not Allowed",
            content_type: None,
            allow: Some(allow),
            body: Vec::new(),
        }
    }
}

async fn write_response(stream: &mut TcpStream, response: &HttpResponse) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", response.status, response.reason);
    head.push_str("Cache-Control: no-store\r\n");
    head.push_str("Referrer-Policy: no-referrer\r\n");
    head.push_str("X-Content-Type-Options: nosniff\r\n");
    head.push_str("Content-Security-Policy: ");
    head.push_str(ANALYTICS_CONTENT_SECURITY_POLICY);
    head.push_str("\r\n");
    if let Some(content_type) = response.content_type {
        head.push_str("Content-Type: ");
        head.push_str(content_type);
        head.push_str("\r\n");
    }
    if let Some(allow) = response.allow {
        head.push_str("Allow: ");
        head.push_str(allow);
        head.push_str("\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await?;
    if !response.body.is_empty() {
        stream.write_all(&response.body).await?;
    }
    stream.flush().await
}
