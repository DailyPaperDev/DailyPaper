mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use dailypaper_pdf::{
    EuropePmcEndpoints, FULL_TEXT_UNAVAILABLE_MESSAGE, FullTextService, MIN_FULL_TEXT_CHARS,
    OpenAccessEndpoints, PdfService, extract_jats_text, safe_file_name,
};
use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus,
    LocalPdfUpdate, Storage,
};
use serde_json::json;
use support::{MockResponse, MockServer};
use tempfile::tempdir;

const SENTENCE: &str =
    "Synthetic full text methods and results demonstrate alignment accuracy across benchmarks. ";

fn minimal_pdf(text: &str) -> Vec<u8> {
    // Split text into short lines so simple PDF text extraction reads every word.
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.len() + word.len() + 1 > 60 && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    let mut content = String::from("BT /F1 12 Tf 72 720 Td\n");
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            content.push_str("0 -18 Td\n");
        }
        content.push_str(&format!("({line}) Tj\n"));
    }
    content.push_str("ET\n");
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
    }
    let xref_offset = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

fn jats_xml(body: &str) -> String {
    format!(
        "<article><front><abstract><p>ABSTRACT SENTINEL</p></abstract></front>\
         <body>{body}</body><back><ref-list><ref><mixed-citation>REFERENCE SENTINEL</mixed-citation></ref></ref-list></back></article>"
    )
}

async fn setup(ids: &[&str]) -> (tempfile::TempDir, Arc<Storage>, Arc<PdfService>) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Arc::new(Storage::open(&database).await.unwrap());
    let candidates = ids
        .iter()
        .map(|id| CollectionCandidate {
            id: (*id).to_owned(),
            title: format!("Paper {id}"),
            short_title: None,
            doi: format!("10.1000/{id}"),
            journal: "Nature".to_owned(),
            journal_group: "core".to_owned(),
            published: "2026-12-19".to_owned(),
            abstract_text: "Abstract".to_owned(),
            tags: Vec::new(),
            links: Vec::new(),
            source: "europepmc".to_owned(),
            source_id: format!("PPR-{id}"),
            source_url: format!("https://example.org/{id}"),
            authors: Vec::new(),
            issn: "0028-0836".to_owned(),
            extra: json!({}),
        })
        .collect::<Vec<_>>();
    if !candidates.is_empty() {
        storage
            .apply_collection_batch(&CollectionBatch {
                collected_date: "2026-12-20".to_owned(),
                window_start: "2026-12-13".to_owned(),
                window_end: "2026-12-20".to_owned(),
                raw_hits: candidates.len() as i64,
                sources: vec![CollectionSourceStatus {
                    source: "europepmc".to_owned(),
                    raw_hits: candidates.len() as i64,
                    error: None,
                }],
                checked_journals: vec![CheckedJournalRecord {
                    name: "Nature".to_owned(),
                    group: "core".to_owned(),
                    records: candidates.len() as i64,
                    new: candidates.len() as i64,
                }],
                candidates,
                fetched_at: "2026-12-20T06:00:00Z".to_owned(),
            })
            .await
            .unwrap();
    }
    let pdf_dir = temp.path().join("pdfs");
    let pdf_service = Arc::new(PdfService::new_with_policy(
        storage.clone(),
        &pdf_dir,
        false,
    ));
    (temp, storage, pdf_service)
}

async fn install_local_pdf(
    storage: &Storage,
    pdf_service: &PdfService,
    paper_id: &str,
    bytes: &[u8],
) {
    let pdf_dir = pdf_service.pdf_dir().to_path_buf();
    fs::create_dir_all(&pdf_dir).unwrap();
    let file_name = safe_file_name(paper_id);
    fs::write(pdf_dir.join(&file_name), bytes).unwrap();
    storage
        .upsert_local_pdf(LocalPdfUpdate {
            paper_id: paper_id.to_owned(),
            file_name,
            source_url: "https://example.org/local.pdf".to_owned(),
            size_bytes: bytes.len() as i64,
            status: "ready".to_owned(),
            error: None,
        })
        .await
        .unwrap();
}

fn unreachable_endpoints() -> (OpenAccessEndpoints, EuropePmcEndpoints) {
    (
        OpenAccessEndpoints {
            openalex: "http://127.0.0.1:9/works/https://doi.org/".to_owned(),
            unpaywall: "http://127.0.0.1:9/v2/".to_owned(),
            mailto: "research@example.org".to_owned(),
        },
        EuropePmcEndpoints {
            search: "http://127.0.0.1:9/search".to_owned(),
            full_text_xml: "http://127.0.0.1:9/{pmcid}/fullTextXML".to_owned(),
        },
    )
}

#[test]
fn extracts_jats_body_only_and_ignores_front_and_back_matter() {
    let xml = jats_xml(
        "<sec><title>Methods</title><p>We used a synthetic algorithm.</p></sec>\
         <sec><title>Results</title><p>The method improved accuracy.</p></sec>",
    );
    let text = extract_jats_text(&xml);
    assert!(text.contains("Methods"));
    assert!(text.contains("We used a synthetic algorithm."));
    assert!(text.contains("The method improved accuracy."));
    assert!(!text.contains("ABSTRACT SENTINEL"));
    assert!(!text.contains("REFERENCE SENTINEL"));
    assert!(extract_jats_text("<not xml").is_empty());
    assert!(extract_jats_text("<article><front>only abstract</front></article>").is_empty());
    assert!(
        extract_jats_text("<article><body>plain body text</body></article>")
            .contains("plain body text")
    );
}

#[tokio::test]
async fn fetches_europepmc_full_text_by_doi_search_and_xml() {
    let (_temp, _storage, pdf_service) = setup(&[]).await;
    let body = "Europe PMC body evidence. ".repeat(20);
    let server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"resultList": {"result": [{"pmcid": "PMC123456"}]}}).to_string(),
        ),
        MockResponse::text(
            200,
            "application/xml",
            jats_xml(&format!("<sec><p>{body}</p></sec>")),
        ),
    ])
    .await;
    let open_access = OpenAccessEndpoints {
        openalex: "http://127.0.0.1:9/works/".to_owned(),
        unpaywall: "http://127.0.0.1:9/v2/".to_owned(),
        mailto: "research@example.org".to_owned(),
    };
    let service = FullTextService::with_endpoints(
        pdf_service,
        open_access,
        EuropePmcEndpoints {
            search: format!("{}/search", server.base_url),
            full_text_xml: format!("{}/{{pmcid}}/fullTextXML", server.base_url),
        },
    );
    let text = service
        .fetch_europepmc_full_text("10.1000/example")
        .await
        .expect("JATS body should be extracted");
    assert!(text.contains("Europe PMC body evidence."));
    assert!(text.chars().count() >= MIN_FULL_TEXT_CHARS);
    assert!(service.fetch_europepmc_full_text("").await.is_none());
    assert!(
        service
            .fetch_europepmc_full_text("10.1000/missing")
            .await
            .is_none()
    );

    let invalid = MockServer::start(vec![MockResponse::json(
        200,
        json!({"resultList": {"result": [{"pmcid": "BAD"}]}}).to_string(),
    )])
    .await;
    let invalid_service = FullTextService::with_endpoints(
        service.pdf_service().clone(),
        unreachable_endpoints().0,
        EuropePmcEndpoints {
            search: format!("{}/search", invalid.base_url),
            full_text_xml: format!("{}/{{pmcid}}/fullTextXML", invalid.base_url),
        },
    );
    assert!(
        invalid_service
            .fetch_europepmc_full_text("10.1000/bad")
            .await
            .is_none()
    );
}

#[tokio::test]
async fn loads_local_pdf_markdown_and_reuses_validated_cache() {
    let (_temp, storage, pdf_service) = setup(&["paper-1", "paper-empty"]).await;
    let pdf_bytes = minimal_pdf(&SENTENCE.repeat(3));
    install_local_pdf(&storage, &pdf_service, "paper-1", &pdf_bytes).await;
    let (open_access, europepmc) = unreachable_endpoints();
    let service = FullTextService::with_endpoints(pdf_service.clone(), open_access, europepmc);

    let first = service.load_full_text("paper-1").await.unwrap();
    assert_eq!(first.source, "local_pdf");
    assert!(!first.cache_hit);
    assert!(first.text.contains("Synthetic full text methods"));
    assert_eq!(first.local_pdf.unwrap().paper_id, "paper-1");
    let cache_dir = service.cache_dir_for("paper-1");
    assert!(cache_dir.is_dir());
    assert!(cache_dir.starts_with(storage.data_dir().join("fulltext-cache")));
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cache_dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["schemaVersion"], 1);
    assert_eq!(meta["parser"], "pdf4rag");
    assert_eq!(meta["parserVersion"], "0.5.1");
    assert_eq!(meta["pdfSize"], pdf_bytes.len() as u64);
    assert_eq!(
        meta["markdownFile"],
        format!("{}.md", safe_file_name("paper-1").trim_end_matches(".pdf"))
    );
    let markdown_path: PathBuf = cache_dir.join(meta["markdownFile"].as_str().unwrap());
    assert!(markdown_path.is_file());

    let second = service.load_full_text("paper-1").await.unwrap();
    assert_eq!(second.source, "local_pdf");
    assert!(second.cache_hit);
    assert_eq!(second.text, first.text);

    fs::remove_file(&markdown_path).unwrap();
    let rebuilt = service.load_full_text("paper-1").await.unwrap();
    assert!(!rebuilt.cache_hit);
    assert!(markdown_path.is_file());

    let changed = minimal_pdf(&SENTENCE.repeat(4));
    assert_ne!(changed.len(), pdf_bytes.len());
    fs::write(
        pdf_service.pdf_dir().join(safe_file_name("paper-1")),
        &changed,
    )
    .unwrap();
    let refreshed = service.load_full_text("paper-1").await.unwrap();
    assert!(!refreshed.cache_hit);
    assert_ne!(refreshed.text.len(), rebuilt.text.len());

    let missing = service.load_full_text("missing").await.unwrap_err();
    assert_eq!(missing.category, "not-found");
    assert_eq!(missing.message, "论文不存在");

    let unavailable = service.load_full_text("paper-empty").await.unwrap_err();
    assert_eq!(unavailable.category, "unavailable");
    assert_eq!(unavailable.message, FULL_TEXT_UNAVAILABLE_MESSAGE);
}

#[tokio::test]
async fn discovers_open_access_pdf_and_parses_it_then_reuses_local_cache() {
    let (_temp, storage, pdf_service) = setup(&["paper-1"]).await;
    let pdf_server = MockServer::start(vec![MockResponse::pdf(
        200,
        minimal_pdf(&SENTENCE.repeat(3)),
    )])
    .await;
    let pdf_url = format!("{}/paper.pdf", pdf_server.base_url);
    let openalex = MockServer::start(vec![MockResponse::json(
        200,
        json!({
            "open_access": {"is_oa": true},
            "best_oa_location": {"pdf_url": pdf_url, "landing_page_url": "https://example.org/landing"}
        })
        .to_string(),
    )])
    .await;
    let (_, europepmc) = unreachable_endpoints();
    let service = FullTextService::with_endpoints(
        pdf_service.clone(),
        OpenAccessEndpoints {
            openalex: format!("{}/works/https://doi.org/", openalex.base_url),
            unpaywall: "http://127.0.0.1:9/v2/".to_owned(),
            mailto: "research@example.org".to_owned(),
        },
        europepmc,
    );
    let first = service.load_full_text("paper-1").await.unwrap();
    assert_eq!(first.source, "open_access_pdf");
    assert!(!first.cache_hit);
    assert!(first.text.contains("Synthetic full text methods"));
    let local = first.local_pdf.expect("open access PDF should be stored");
    assert_eq!(local.status, "ready");
    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(info.pdf_url.as_deref(), Some(pdf_url.as_str()));
    assert!(info.pdf_checked_at.is_some());

    let second = service.load_full_text("paper-1").await.unwrap();
    assert_eq!(second.source, "local_pdf");
    assert!(second.cache_hit);
    assert_eq!(second.text, first.text);
}

#[tokio::test]
async fn falls_back_to_europepmc_xml_and_reports_unavailable_safely() {
    let (_temp, storage, pdf_service) = setup(&["paper-1", "paper-2"]).await;
    let open_access_server = MockServer::start(vec![
        MockResponse::text(404, "application/json", b"{}"),
        MockResponse::text(404, "application/json", b"{}"),
        MockResponse::text(404, "application/json", b"{}"),
        MockResponse::text(404, "application/json", b"{}"),
    ])
    .await;
    let body = "Fallback XML body evidence. ".repeat(20);
    let xml_server = MockServer::start(vec![
        MockResponse::json(
            200,
            json!({"resultList": {"result": [{"pmcid": "PMC999"}]}}).to_string(),
        ),
        MockResponse::text(
            200,
            "application/xml",
            jats_xml(&format!("<sec><p>{body}</p></sec>")),
        ),
    ])
    .await;
    let service = FullTextService::with_endpoints(
        pdf_service,
        OpenAccessEndpoints {
            openalex: format!("{}/works/https://doi.org/", open_access_server.base_url),
            unpaywall: format!("{}/v2/", open_access_server.base_url),
            mailto: "research@example.org".to_owned(),
        },
        EuropePmcEndpoints {
            search: format!("{}/search", xml_server.base_url),
            full_text_xml: format!("{}/{{pmcid}}/fullTextXML", xml_server.base_url),
        },
    );
    let result = service.load_full_text("paper-1").await.unwrap();
    assert_eq!(result.source, "europepmc_xml");
    assert!(result.local_pdf.is_none());
    assert!(!result.cache_hit);
    assert!(result.text.contains("Fallback XML body evidence."));
    let info = storage.paper_pdf_info("paper-1").await.unwrap();
    assert!(info.pdf_checked_at.is_some());
    assert!(info.pdf_url.is_none());

    let failure = service.load_full_text("paper-2").await.unwrap_err();
    assert_eq!(failure.category, "unavailable");
    assert_eq!(failure.message, FULL_TEXT_UNAVAILABLE_MESSAGE);
}
