use super::CollectorConfig;
use crate::models::TagRule;

const MINIMAL: &str = r#"{
    "keywords": [" genome sequencing "],
    "journals": {"core": ["Nature"], "extended": ["Cell"]},
    "journalIssns": {"Nature": ["0028-0836"], "Cell": ["0092-8674"]},
    "tagRules": [{"tag": " 长读长 ", "keywords": ["nanopore", " "]}, {"tag": " ", "keywords": ["x"]}],
    "sources": {"europepmc": {"enabled": true, "baseUrl": "https://epmc.example/search"}, "pubmed": {"enabled": true}}
}"#;

#[test]
fn parses_and_normalizes_collector_config() {
    let config = CollectorConfig::from_json_str(MINIMAL).unwrap();
    assert_eq!(config.keywords, vec!["genome sequencing"]);
    assert_eq!(config.all_journals(), vec!["Nature", "Cell"]);
    assert_eq!(
        config.tracked_journals().get("Nature").copied(),
        Some("core")
    );
    assert_eq!(
        config.tracked_journals().get("Cell").copied(),
        Some("extended")
    );
    assert_eq!(
        config.tag_rules,
        vec![TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        }]
    );
    assert_eq!(config.issn_query(), "\"0028-0836\" OR \"0092-8674\"");
    assert!(config.source_enabled("europepmc"));
    assert_eq!(config.europepmc_base_url(), "https://epmc.example/search");
    assert_eq!(
        config.pubmed_base_url(),
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils"
    );
    assert_eq!(
        config.journal_from_issn(&["0092-8674".to_owned()]),
        Some("Cell".to_owned())
    );
    assert_eq!(config.user_agent, "DailyPaper-collector");

    let filtered = config.with_journals(Some(&["Cell".to_owned()]));
    assert_eq!(filtered.all_journals(), vec!["Cell"]);
    assert_eq!(config.all_journals(), vec!["Nature", "Cell"]);
}

#[test]
fn rejects_invalid_configs() {
    for invalid in [
        "[]",
        "{",
        r#"{"keywords": [], "sources": {"pubmed": {"enabled": true}}}"#,
        r#"{"keywords": ["x"], "sources": {}}"#,
        r#"{"keywords": "x", "sources": {"pubmed": {"enabled": true}}}"#,
    ] {
        assert!(
            CollectorConfig::from_json_str(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn parses_bundled_default_config() {
    let bundled = include_str!("../../../../../../config/collector.json");
    let config = CollectorConfig::from_json_str(bundled).unwrap();
    assert!(config.keywords.len() >= 1);
    assert!(config.all_journals().len() >= 10);
    assert!(config.source_enabled("europepmc"));
    assert!(config.source_enabled("pubmed"));
    assert_eq!(config.max_per_source, 25);
    assert_eq!(config.window_days, 7);
}
