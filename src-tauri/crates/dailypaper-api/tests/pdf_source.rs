mod support;

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};

use dailypaper_api::PdfSourceServer;
use dailypaper_pdf::{PdfService, safe_file_name};
use dailypaper_storage::{
    LibraryAttachmentInput, LibraryPaperInput, LibraryPaperMetadata, LocalPdfUpdate, Storage,
};
use tempfile::tempdir;
use tokio::fs;
use url::Url;

use support::{http_request, raw_http_request};

const PDF_BODY: &[u8] = b"%PDF-1.4\nlocal paper fixture\n%%EOF\n";
const ATTACHMENT_PDF_BODY: &[u8] = b"%PDF-1.4\nlibrary attachment fixture\n%%EOF\n";

struct Fixture {
    _temp: tempfile::TempDir,
    pdf_dir: PathBuf,
    paper_id: String,
    server: PdfSourceServer,
}

async fn setup() -> Fixture {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let pdf_dir = temp.path().join("pdfs");
    fs::create_dir_all(pdf_dir.join("library")).await.unwrap();
    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: LibraryPaperMetadata {
                doi: "10.1000/pdf-source".to_owned(),
                title: "Cell PDF source fixture".to_owned(),
                journal: "Cell".to_owned(),
                published: "2026-12-30".to_owned(),
                ..Default::default()
            },
            source: "test".to_owned(),
            source_id: "pdf-source".to_owned(),
            source_url: "https://example.org/pdf-source".to_owned(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id;
    let paper_file_name = safe_file_name(&paper_id);
    fs::write(pdf_dir.join(&paper_file_name), PDF_BODY)
        .await
        .unwrap();
    storage
        .upsert_local_pdf(LocalPdfUpdate {
            paper_id: paper_id.clone(),
            file_name: paper_file_name,
            source_url: "https://example.org/pdf-source.pdf".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            status: "ready".to_owned(),
            error: None,
        })
        .await
        .unwrap();
    let attachment_file_name = safe_file_name("att-1");
    fs::write(
        pdf_dir.join("library").join(&attachment_file_name),
        ATTACHMENT_PDF_BODY,
    )
    .await
    .unwrap();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-1".to_owned(),
            paper_id: paper_id.clone(),
            file_name: attachment_file_name,
            display_name: "Attachment.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: ATTACHMENT_PDF_BODY.len() as i64,
            page_count: Some(1),
        })
        .await
        .unwrap();
    let service = Arc::new(PdfService::new_with_policy(
        storage.clone(),
        &pdf_dir,
        false,
    ));
    let server = PdfSourceServer::start(service).await.unwrap();
    Fixture {
        _temp: temp,
        pdf_dir,
        paper_id,
        server,
    }
}

fn loopback_target(url: &str) -> (SocketAddr, String) {
    let parsed = Url::parse(url).unwrap();
    let port = parsed.port().expect("loopback port");
    (
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        parsed.path().to_owned(),
    )
}

#[tokio::test]
async fn serves_paper_and_attachment_bytes_with_private_loopback_headers() {
    let fixture = setup().await;
    let paper_url = fixture.server.paper_url(&fixture.paper_id).await.unwrap();
    assert!(!paper_url.contains(&fixture.paper_id));
    let (addr, path) = loopback_target(&paper_url);
    let paper = http_request(addr, "GET", &path).await;
    assert_eq!(paper.status, 200);
    assert_eq!(paper.header("content-type"), Some("application/pdf"));
    assert_eq!(
        paper
            .header("content-length")
            .and_then(|value| value.parse().ok()),
        Some(PDF_BODY.len())
    );
    assert_eq!(paper.header("cache-control"), Some("no-store"));
    assert_eq!(paper.header("access-control-allow-origin"), Some("*"));
    assert_eq!(
        paper.header("cross-origin-resource-policy"),
        Some("cross-origin")
    );
    assert_eq!(paper.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(paper.body, PDF_BODY);

    let attachment_url = fixture.server.attachment_url("att-1").await.unwrap();
    assert!(!attachment_url.contains("att-1"));
    let (addr, path) = loopback_target(&attachment_url);
    let attachment = http_request(addr, "GET", &path).await;
    assert_eq!(attachment.status, 200);
    assert_eq!(attachment.header("content-type"), Some("application/pdf"));
    assert_eq!(
        attachment
            .header("content-length")
            .and_then(|value| value.parse().ok()),
        Some(ATTACHMENT_PDF_BODY.len())
    );
    assert_eq!(attachment.body, ATTACHMENT_PDF_BODY);
}

#[tokio::test]
async fn rejects_unknown_tokens_wrong_methods_and_serves_cors_preflight() {
    let fixture = setup().await;
    let url = fixture.server.paper_url(&fixture.paper_id).await.unwrap();
    let (addr, path) = loopback_target(&url);

    let unknown = http_request(addr, "GET", &format!("/pdf/{}", "0".repeat(64))).await;
    assert_eq!(unknown.status, 404);
    assert_eq!(unknown.header("access-control-allow-origin"), Some("*"));
    assert_eq!(http_request(addr, "GET", "/pdf/short").await.status, 404);

    let wrong_method = http_request(addr, "POST", &path).await;
    assert_eq!(wrong_method.status, 405);
    assert_eq!(wrong_method.header("allow"), Some("GET, OPTIONS"));

    let preflight = http_request(addr, "OPTIONS", &path).await;
    assert_eq!(preflight.status, 204);
    assert_eq!(
        preflight.header("access-control-allow-methods"),
        Some("GET, OPTIONS")
    );
    assert_eq!(
        preflight.header("access-control-allow-private-network"),
        Some("true")
    );
    assert!(preflight.body.is_empty());

    let malformed = raw_http_request(addr, b"BROKEN\r\n\r\n").await;
    assert_eq!(malformed.status, 400);
}

#[tokio::test]
async fn streams_large_pdf_payloads_without_truncation() {
    let fixture = setup().await;
    let mut body = b"%PDF-1.4\n".to_vec();
    body.resize(2 * 1024 * 1024, b'x');
    body.extend_from_slice(b"\n%%EOF\n");
    let path = fixture.pdf_dir.join(safe_file_name(&fixture.paper_id));
    fs::write(&path, &body).await.unwrap();

    let url = fixture.server.paper_url(&fixture.paper_id).await.unwrap();
    let (addr, path) = loopback_target(&url);
    let response = http_request(addr, "GET", &path).await;

    assert_eq!(response.status, 200);
    assert_eq!(response.body.len(), body.len());
    assert_eq!(response.body, body);
}

#[tokio::test]
async fn validates_source_ids_missing_files_and_pdf_headers() {
    let fixture = setup().await;
    assert_eq!(
        fixture.server.source_url(None, None).await.unwrap_err(),
        "缺少论文或附件 ID"
    );
    assert_eq!(
        fixture.server.attachment_url("missing").await.unwrap_err(),
        "PDF 附件不存在"
    );
    assert_eq!(
        fixture.server.attachment_url("bad id").await.unwrap_err(),
        "附件 ID无效"
    );
    assert_eq!(
        fixture.server.paper_url("missing").await.unwrap_err(),
        "本地还没有这篇论文的 PDF"
    );

    let attachment_path = fixture
        .pdf_dir
        .join("library")
        .join(safe_file_name("att-1"));
    fs::write(&attachment_path, b"not a pdf").await.unwrap();
    assert_eq!(
        fixture.server.attachment_url("att-1").await.unwrap_err(),
        "附件不是有效 PDF"
    );

    let paper_path = fixture.pdf_dir.join(safe_file_name(&fixture.paper_id));
    fs::write(&paper_path, b"not a pdf").await.unwrap();
    assert_eq!(
        fixture
            .server
            .paper_url(&fixture.paper_id)
            .await
            .unwrap_err(),
        "本地文件不是有效 PDF"
    );
}
