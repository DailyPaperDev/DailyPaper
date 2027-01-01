use std::{
    collections::VecDeque,
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use dailypaper_pdf::{PdfService, PdfServiceError};
use rand::Rng;
use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
    time,
};

use crate::{library::clean_library_id, validation::clean_paper_id};

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_SOURCE_ENTRIES: usize = 128;
const SOURCE_TOKEN_BYTES: usize = 32;
const SOURCE_TOKEN_HEX_LEN: usize = SOURCE_TOKEN_BYTES * 2;
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfSourceUrlResponse {
    pub ok: bool,
    pub url: String,
}

#[derive(Clone, Debug)]
enum PdfSourceTarget {
    Paper(String),
    Attachment(String),
}

struct ServerState {
    service: Arc<PdfService>,
    sources: Mutex<VecDeque<(String, PdfSourceTarget)>>,
}

impl ServerState {
    fn lookup(&self, token: &str) -> Option<PdfSourceTarget> {
        let sources = self
            .sources
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        sources
            .iter()
            .find(|(candidate, _)| candidate == token)
            .map(|(_, target)| target.clone())
    }

    async fn resolve_path(&self, target: &PdfSourceTarget) -> Result<PathBuf, PdfServiceError> {
        match target {
            PdfSourceTarget::Paper(paper_id) => {
                self.service.verified_local_pdf_path(paper_id).await
            }
            PdfSourceTarget::Attachment(attachment_id) => {
                self.service
                    .verified_library_attachment_path(attachment_id)
                    .await
            }
        }
    }
}

pub struct PdfSourceServer {
    base_url: String,
    state: Arc<ServerState>,
    task: JoinHandle<()>,
}

impl PdfSourceServer {
    pub async fn start(service: Arc<PdfService>) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| format!("无法绑定 PDF 本地回环端口：{error}"))?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("无法读取 PDF 回环地址：{error}"))?;
        let state = Arc::new(ServerState {
            service,
            sources: Mutex::new(VecDeque::new()),
        });
        let task = tokio::spawn(run_server(listener, Arc::clone(&state)));
        Ok(Self {
            base_url: format!("http://{address}"),
            state,
            task,
        })
    }

    pub async fn source_url(
        &self,
        paper_id: Option<&str>,
        attachment_id: Option<&str>,
    ) -> Result<String, String> {
        let attachment_id = attachment_id
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(attachment_id) = attachment_id {
            return self.attachment_url(attachment_id).await;
        }
        let paper_id = paper_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "缺少论文或附件 ID".to_owned())?;
        self.paper_url(paper_id).await
    }

    pub async fn paper_url(&self, paper_id: &str) -> Result<String, String> {
        let paper_id = clean_paper_id(paper_id)?;
        self.state
            .service
            .verified_local_pdf_path(&paper_id)
            .await
            .map_err(|error| error.to_string())?;
        Ok(self.issue_url(PdfSourceTarget::Paper(paper_id)))
    }

    pub async fn attachment_url(&self, attachment_id: &str) -> Result<String, String> {
        let attachment_id = clean_library_id(attachment_id, "附件 ID")?;
        self.state
            .service
            .verified_library_attachment_path(&attachment_id)
            .await
            .map_err(|error| error.to_string())?;
        Ok(self.issue_url(PdfSourceTarget::Attachment(attachment_id)))
    }

    fn issue_url(&self, target: PdfSourceTarget) -> String {
        let token = new_source_token();
        {
            let mut sources = self
                .state
                .sources
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if sources.len() >= MAX_SOURCE_ENTRIES {
                sources.pop_front();
            }
            sources.push_back((token.clone(), target));
        }
        format!("{}/pdf/{token}", self.base_url)
    }
}

impl Drop for PdfSourceServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[tauri::command]
pub async fn resolve_pdf_source_url(
    server: State<'_, Arc<PdfSourceServer>>,
    paper_id: Option<String>,
    attachment_id: Option<String>,
) -> Result<PdfSourceUrlResponse, String> {
    let url = server
        .inner()
        .as_ref()
        .source_url(paper_id.as_deref(), attachment_id.as_deref())
        .await?;
    Ok(PdfSourceUrlResponse { ok: true, url })
}

fn new_source_token() -> String {
    let mut bytes = [0_u8; SOURCE_TOKEN_BYTES];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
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
                        eprintln!("PDF loopback accept failed: {error}");
                        time::sleep(Duration::from_millis(25)).await;
                    }
                }
            }
            joined = connections.join_next(), if !connections.is_empty() => {
                if let Some(Err(error)) = joined
                    && !error.is_cancelled()
                {
                    eprintln!("PDF loopback connection failed: {error}");
                }
            }
        }
    }
}

async fn handle_connection(mut stream: TcpStream, state: Arc<ServerState>) {
    let _ = stream.set_nodelay(true);
    if time::timeout(CONNECTION_TIMEOUT, serve_connection(&mut stream, &state))
        .await
        .is_err()
    {
        eprintln!("PDF loopback connection timed out");
    }
    let _ = stream.shutdown().await;
}

async fn serve_connection(stream: &mut TcpStream, state: &ServerState) -> std::io::Result<()> {
    let request = match read_request(stream).await {
        Ok(request) => request,
        Err(RequestReadError::HeaderTooLarge) => {
            return write_response(
                stream,
                HttpResponse::text(431, "Request Header Fields Too Large", "请求头过大"),
            )
            .await;
        }
        Err(RequestReadError::BadRequest) => {
            return write_response(stream, HttpResponse::text(400, "Bad Request", "请求无效"))
                .await;
        }
        Err(RequestReadError::Io(error)) => return Err(error),
    };
    let response = route_request(&request, state).await;
    write_response(stream, response).await
}

async fn route_request(request: &Request, state: &ServerState) -> HttpResponse {
    if request.method == "OPTIONS" {
        return HttpResponse::preflight();
    }
    if request.method != "GET" {
        return HttpResponse::method_not_allowed();
    }
    let path = request.target.split('?').next().unwrap_or_default();
    let Some(token) = path.strip_prefix("/pdf/") else {
        return HttpResponse::text(404, "Not Found", "PDF 资源不存在");
    };
    if token.len() != SOURCE_TOKEN_HEX_LEN || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return HttpResponse::text(404, "Not Found", "PDF 资源不存在");
    }
    let Some(target) = state.lookup(token) else {
        return HttpResponse::text(404, "Not Found", "PDF 资源不存在");
    };
    let Ok(path) = state.resolve_path(&target).await else {
        return HttpResponse::text(404, "Not Found", "PDF 文件不存在");
    };
    let Ok(file) = File::open(&path).await else {
        return HttpResponse::text(404, "Not Found", "PDF 文件无法读取");
    };
    let Ok(metadata) = file.metadata().await else {
        return HttpResponse::text(404, "Not Found", "PDF 文件无法读取");
    };
    if !metadata.is_file() {
        return HttpResponse::text(404, "Not Found", "PDF 文件无法读取");
    }
    match target {
        PdfSourceTarget::Paper(paper_id) => {
            crate::pdf::spawn_pdf_index_for_paper(&state.service, paper_id);
        }
        PdfSourceTarget::Attachment(attachment_id) => {
            crate::pdf::spawn_pdf_index_for_attachment(&state.service, attachment_id);
        }
    }
    HttpResponse::file(file, metadata.len())
}

struct Request {
    method: String,
    target: String,
}

enum RequestReadError {
    BadRequest,
    HeaderTooLarge,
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
    let mut parts = lines
        .next()
        .ok_or(RequestReadError::BadRequest)?
        .split_ascii_whitespace();
    let method = parts.next().ok_or(RequestReadError::BadRequest)?;
    let target = parts.next().ok_or(RequestReadError::BadRequest)?;
    let version = parts.next().ok_or(RequestReadError::BadRequest)?;
    if parts.next().is_some()
        || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
        || !method.bytes().all(|byte| byte.is_ascii_uppercase())
        || !target.starts_with('/')
    {
        return Err(RequestReadError::BadRequest);
    }
    let method = method.to_owned();
    let target = target.to_owned();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':').ok_or(RequestReadError::BadRequest)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(RequestReadError::BadRequest);
        }
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(RequestReadError::BadRequest);
        }
        if name.eq_ignore_ascii_case("content-length") {
            let length = value
                .trim()
                .parse::<usize>()
                .map_err(|_| RequestReadError::BadRequest)?;
            if length != 0 {
                return Err(RequestReadError::BadRequest);
            }
        }
    }
    Ok(Request { method, target })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

enum ResponseBody {
    Empty,
    Text(&'static str),
    File { file: File, len: u64 },
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: Option<&'static str>,
    allow: Option<&'static str>,
    cors_preflight: bool,
    body: ResponseBody,
}

impl HttpResponse {
    fn text(status: u16, reason: &'static str, message: &'static str) -> Self {
        Self {
            status,
            reason,
            content_type: Some("text/plain; charset=utf-8"),
            allow: None,
            cors_preflight: false,
            body: ResponseBody::Text(message),
        }
    }

    fn file(file: File, len: u64) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type: Some("application/pdf"),
            allow: None,
            cors_preflight: false,
            body: ResponseBody::File { file, len },
        }
    }

    fn preflight() -> Self {
        Self {
            status: 204,
            reason: "No Content",
            content_type: None,
            allow: None,
            cors_preflight: true,
            body: ResponseBody::Empty,
        }
    }

    fn method_not_allowed() -> Self {
        Self {
            status: 405,
            reason: "Method Not Allowed",
            content_type: None,
            allow: Some("GET, OPTIONS"),
            cors_preflight: false,
            body: ResponseBody::Empty,
        }
    }
}

async fn write_response(stream: &mut TcpStream, response: HttpResponse) -> std::io::Result<()> {
    let content_length = match &response.body {
        ResponseBody::Empty => 0,
        ResponseBody::Text(body) => body.len() as u64,
        ResponseBody::File { len, .. } => *len,
    };
    let mut head = format!("HTTP/1.1 {} {}\r\n", response.status, response.reason);
    head.push_str("Access-Control-Allow-Origin: *\r\n");
    head.push_str("Access-Control-Allow-Private-Network: true\r\n");
    head.push_str("Cross-Origin-Resource-Policy: cross-origin\r\n");
    head.push_str("Cache-Control: no-store\r\n");
    head.push_str("Referrer-Policy: no-referrer\r\n");
    head.push_str("X-Content-Type-Options: nosniff\r\n");
    if let Some(allow) = response.allow {
        head.push_str("Allow: ");
        head.push_str(allow);
        head.push_str("\r\n");
    }
    if response.cors_preflight {
        head.push_str("Access-Control-Allow-Methods: GET, OPTIONS\r\n");
        head.push_str("Access-Control-Allow-Headers: *\r\n");
        head.push_str("Access-Control-Max-Age: 600\r\n");
    }
    if let Some(content_type) = response.content_type {
        head.push_str("Content-Type: ");
        head.push_str(content_type);
        head.push_str("\r\n");
    }
    if response.status != 204 {
        head.push_str(&format!("Content-Length: {content_length}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await?;
    match response.body {
        ResponseBody::Empty => {}
        ResponseBody::Text(body) => stream.write_all(body.as_bytes()).await?,
        ResponseBody::File { mut file, .. } => {
            tokio::io::copy(&mut file, stream).await?;
        }
    }
    stream.flush().await
}
