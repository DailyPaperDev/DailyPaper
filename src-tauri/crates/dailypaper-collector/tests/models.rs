use serde_json::json;

use dailypaper_collector::{CollectedPaper, PaperLink, ProviderReport};

#[test]
fn serializes_models_and_maps_source_metadata_records() {
    let paper = CollectedPaper {
        id: "pool-abcdef123456".to_owned(),
        title: "Title".to_owned(),
        doi: "10.1000/x".to_owned(),
        journal: "Nature".to_owned(),
        journal_group: "core".to_owned(),
        published: "2026-12-19".to_owned(),
        abstract_text: "Abstract".to_owned(),
        tags: vec!["genome".to_owned()],
        collected_date: "2026-12-20".to_owned(),
        source: "europepmc".to_owned(),
        source_id: "PPR1".to_owned(),
        source_url: "https://example.org/ppr1".to_owned(),
        short_title: String::new(),
        authors: vec!["Ada".to_owned()],
        issn: "1234-5678".to_owned(),
        links: vec![PaperLink {
            label: "DOI".to_owned(),
            url: "https://doi.org/10.1000/x".to_owned(),
        }],
        extra: json!({"provider": "fixture"}),
    };
    let payload = serde_json::to_value(&paper).unwrap();
    assert_eq!(payload["abstractText"], "Abstract");
    assert_eq!(payload["sourceId"], "PPR1");
    assert_eq!(payload["extra"]["provider"], "fixture");

    let record = paper.to_source_record("2026-12-20T00:00:00Z");
    assert_eq!(record.paper_id, paper.id);
    assert_eq!(record.source, "europepmc");
    assert_eq!(record.source_id, "PPR1");
    assert_eq!(record.journal, "Nature");
    assert_eq!(record.authors, vec!["Ada"]);
    assert_eq!(record.keywords, vec!["genome"]);
    assert_eq!(record.fetched_at, "2026-12-20T00:00:00Z");

    let report = ProviderReport {
        source: "pubmed".to_owned(),
        requests: 2,
        raw_hits: 3,
        skipped_known: 0,
        candidates: vec![paper],
        error: None,
    };
    assert!(report.ok());
    let report_payload = serde_json::to_value(&report).unwrap();
    assert_eq!(report_payload["rawHits"], 3);
    assert_eq!(report_payload["candidates"][0]["source"], "europepmc");
}
