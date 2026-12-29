use serde_json::json;

use dailypaper_collector::{
    CandidateInput, CollectorConfig, JournalGroups, SourceConfig, TagRule, build_candidate,
    build_supplemental_candidate, extra_object, resolve_journal,
};

fn config() -> CollectorConfig {
    CollectorConfig {
        keywords: vec!["genome".to_owned()],
        journals: JournalGroups {
            core: vec!["Nature".to_owned()],
            extended: vec!["Cell".to_owned()],
        },
        journal_issns: std::collections::BTreeMap::from([
            ("Nature".to_owned(), vec!["0028-0836".to_owned()]),
            ("Cell".to_owned(), vec!["0092-8674".to_owned()]),
        ]),
        tag_rules: vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }],
        sources: std::collections::BTreeMap::from([(
            "europepmc".to_owned(),
            SourceConfig {
                enabled: true,
                base_url: String::new(),
                categories: Vec::new(),
                journals: Vec::new(),
            },
        )]),
        schedule: Default::default(),
        timeout_seconds: 5,
        retries: 1,
        backoff_seconds: 0.0,
        rate_limit_seconds: 0.0,
        max_per_source: 25,
        concurrency: 16,
        window_days: 7,
        min_abstract_chars: 40,
        contact_email: String::new(),
        user_agent: "DailyPaper-test".to_owned(),
    }
}

fn input() -> CandidateInput {
    CandidateInput {
        title: "  Nanopore  genome  study ".to_owned(),
        doi: "https://doi.org/10.1000/ABC".to_owned(),
        journal: "Nature".to_owned(),
        published: "2026-12-19".to_owned(),
        abstract_text: "<p>A sufficiently long abstract about nanopore genome sequencing and variant calling.</p>".to_owned(),
        source_id: "PPR1".to_owned(),
        source_url: "https://example.org/PPR1".to_owned(),
        authors: vec!["Ada".to_owned()],
        issn: "0028-0836".to_owned(),
        keywords: vec!["long-read".to_owned(), " ".to_owned()],
        extra: json!({"provider": "test"}),
    }
}

#[test]
fn resolves_journal_from_tracked_name_or_issn() {
    let config = config();
    assert_eq!(resolve_journal(&config, "Nature", &[]), "Nature");
    assert_eq!(
        resolve_journal(&config, "Unlisted", &["0092-8674".to_owned()]),
        "Cell"
    );
    assert_eq!(
        resolve_journal(&config, "Unlisted", &["0000-0000".to_owned()]),
        "Unlisted"
    );
}

#[test]
fn builds_validated_candidates_with_tags_and_metadata() {
    let config = config();
    let paper = build_candidate(&config, "europepmc", input(), "2026-12-21").unwrap();
    assert_eq!(paper.source, "europepmc");
    assert_eq!(paper.source_id, "PPR1");
    assert_eq!(paper.journal_group, "core");
    assert_eq!(paper.doi, "10.1000/abc");
    assert_eq!(paper.published, "2026-12-19");
    assert_eq!(paper.collected_date, "2026-12-21");
    assert!(paper.tags.contains(&"长读长".to_owned()));
    assert!(paper.tags.contains(&"long-read".to_owned()));
    assert_eq!(paper.extra["provider"], "test");

    let mut invalid = input();
    invalid.journal = "Unknown".to_owned();
    assert!(build_candidate(&config, "europepmc", invalid, "2026-12-21").is_none());

    let mut short_abstract = input();
    short_abstract.abstract_text = "short".to_owned();
    assert!(build_candidate(&config, "europepmc", short_abstract, "2026-12-21").is_none());

    let mut missing_doi = input();
    missing_doi.doi = "  ".to_owned();
    assert!(build_candidate(&config, "europepmc", missing_doi, "2026-12-21").is_none());

    let mut many_keywords = input();
    many_keywords.keywords = (0..12).map(|index| format!("kw-{index}")).collect();
    let paper = build_candidate(&config, "europepmc", many_keywords, "2026-12-21").unwrap();
    assert_eq!(paper.tags.len(), 8);
    assert_eq!(paper.tags[0], "长读长");
}

#[test]
fn supplemental_candidates_allow_missing_abstracts_without_fabricating_text() {
    let config = config();
    let mut regular_missing = input();
    regular_missing.abstract_text = String::new();
    assert!(build_candidate(&config, "openalex", regular_missing, "2026-12-21").is_none());
    let mut missing = input();
    missing.abstract_text = String::new();
    let paper = build_supplemental_candidate(&config, "openalex", missing, "2026-12-21").unwrap();
    assert_eq!(paper.abstract_text, "");
    assert_eq!(paper.source, "openalex");

    let mut short_abstract = input();
    short_abstract.abstract_text = "too short".to_owned();
    let paper =
        build_supplemental_candidate(&config, "openalex", short_abstract, "2026-12-21").unwrap();
    assert_eq!(paper.abstract_text, "too short");
}

#[test]
fn builds_extra_objects_without_empty_values() {
    let extra = extra_object(&[
        ("pmid", json!("123")),
        ("empty", json!("  ")),
        ("null", json!(null)),
        ("flag", json!(false)),
    ]);
    assert_eq!(extra, json!({"pmid": "123", "flag": false}));
}

#[test]
fn cleans_escaped_text_and_extra_metadata_in_candidates() {
    let config = config();
    let mut escaped = input();
    escaped.title = r#"&lt;i&gt;Nanopore&lt;/i&gt;\nGenome &amp;amp; Study"#.to_owned();
    escaped.abstract_text = r#"&lt;p&gt;A sufficiently long abstract\nwith genome &amp;quot;quoted&amp;quot; \u0026 variants.\u003c/p\u003e"#.to_owned();
    escaped.authors = vec![
        r#"Ada &amp;quot;Lovelace&amp;quot;"#.to_owned(),
        r#"\u0047race Hopper"#.to_owned(),
        "   ".to_owned(),
    ];
    escaped.source_id = r#"PPR\u0031"#.to_owned();
    escaped.issn = r#"0028\u002d0836"#.to_owned();
    escaped.keywords = vec![
        r#"long\nread"#.to_owned(),
        r#"&amp;nbsp;"#.to_owned(),
        r#"&lt;b&gt;variant&lt;/b&gt; calling"#.to_owned(),
    ];
    escaped.extra = json!({
        "comment": r#"12 pages\n &lt;b&gt;draft&lt;/b&gt;"#,
        "url": "https://example.org/a?x=1&amp;y=2",
        "categories": [r#"q-bio\nGN"#],
        "count": 2,
    });

    let paper = build_candidate(&config, "europepmc", escaped, "2026-12-21").unwrap();
    assert_eq!(paper.title, "Nanopore Genome & Study");
    assert_eq!(
        paper.abstract_text,
        "A sufficiently long abstract with genome \"quoted\" & variants."
    );
    assert_eq!(
        paper.authors,
        vec!["Ada \"Lovelace\"".to_owned(), "Grace Hopper".to_owned()]
    );
    assert_eq!(paper.source_id, "PPR1");
    assert_eq!(paper.issn, "0028-0836");
    assert_eq!(paper.journal, "Nature");
    assert!(paper.tags.contains(&"long read".to_owned()));
    assert!(paper.tags.contains(&"variant calling".to_owned()));
    assert!(paper.tags.iter().all(|tag| !tag.is_empty()));
    assert_eq!(paper.extra["comment"], json!("12 pages draft"));
    assert_eq!(paper.extra["url"], json!("https://example.org/a?x=1&y=2"));
    assert_eq!(paper.extra["categories"], json!(["q-bio GN"]));
    assert_eq!(paper.extra["count"], json!(2));
}
