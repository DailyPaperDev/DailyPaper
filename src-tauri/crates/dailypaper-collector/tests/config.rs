use dailypaper_collector::{CollectorConfig, TagRule};

const MINIMAL: &str = r#"{
    "keywords": [" genome sequencing "],
    "journals": {"core": ["Nature"], "extended": ["Cell"]},
    "journalIssns": {"Nature": ["0028-0836"], "Cell": ["0092-8674"]},
    "tagRules": [{"tag": " 长读长 ", "keywords": ["nanopore", " "]}, {"tag": " ", "keywords": ["x"]}],
    "sources": {
        "europepmc": {"enabled": true, "baseUrl": "https://epmc.example/search"},
        "pubmed": {"enabled": true},
        "biorxiv": {"enabled": true, "baseUrl": "https://biorxiv.example/details", "categories": [" genomics ", "Cell Biology", "GENOMICS"]},
        "arxiv": {"enabled": true, "baseUrl": "https://arxiv.example/query", "categories": [" cs.lg ", "q-bio.GN", "CS.LG"]}
    }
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
    assert_eq!(config.biorxiv_base_url(), "https://biorxiv.example/details");
    assert_eq!(config.biorxiv_categories(), ["Genomics", "Cell Biology"]);
    assert!(config.source_enabled("arxiv"));
    assert_eq!(config.arxiv_base_url(), "https://arxiv.example/query");
    assert_eq!(config.arxiv_categories(), ["cs.LG", "q-bio.GN"]);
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
        r#"{"keywords": ["x"], "sources": {"arxiv": {"enabled": true, "categories": ["cs.UNKNOWN"]}}}"#,
        r#"{"keywords": ["x"], "sources": {"biorxiv": {"enabled": true, "categories": ["Unknown Subject"]}}}"#,
    ] {
        assert!(
            CollectorConfig::from_json_str(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn parses_bundled_default_config() {
    let bundled = include_str!("../../../../config/collector.json");
    let config = CollectorConfig::from_json_str(bundled).unwrap();
    assert!(!config.keywords.is_empty());
    assert!(config.all_journals().len() >= 10);
    assert!(config.source_enabled("europepmc"));
    assert!(config.source_enabled("pubmed"));
    assert!(config.source_enabled("biorxiv"));
    assert!(config.source_enabled("arxiv"));
    assert!(config.source_enabled("frontiers"));
    assert!(config.source_enabled("mdpi"));
    assert_eq!(
        config.biorxiv_base_url(),
        "https://api.biorxiv.org/details/biorxiv"
    );
    assert_eq!(
        config.biorxiv_categories(),
        [
            "Bioinformatics",
            "Genomics",
            "Genetics",
            "Molecular Biology",
            "Cell Biology"
        ]
    );
    assert_eq!(
        config.arxiv_base_url(),
        "https://export.arxiv.org/api/query"
    );
    assert_eq!(
        config.arxiv_categories(),
        ["q-bio.GN", "q-bio.QM", "q-bio.BM", "cs.LG", "stat.ML"]
    );
    assert_eq!(config.max_per_source, 25);
    assert_eq!(config.window_days, 7);
    assert_eq!(
        config.sources["frontiers"]
            .journal_urls
            .get("Frontiers in Plant Science"),
        Some(&"https://www.frontiersin.org/journals/plant-science/articles".to_owned())
    );
    assert_eq!(config.sources["frontiers"].max_pages, 3);
    assert_eq!(
        config.sources["mdpi"].journal_urls.get("Remote Sensing"),
        Some(&"https://www.mdpi.com/journal/remotesensing/most-recent".to_owned())
    );
    assert_eq!(config.sources["mdpi"].max_pages, 2);
}

#[test]
fn arxiv_category_override_does_not_enable_an_unconfigured_source() {
    let pubmed_only = CollectorConfig::from_json_str(
        r#"{"keywords": ["genome"], "sources": {"pubmed": {"enabled": true}}}"#,
    )
    .unwrap();
    let overridden = pubmed_only.with_arxiv_categories(vec!["cs.LG".to_owned()]);
    assert!(!overridden.source_enabled("arxiv"));
    assert!(!overridden.sources.contains_key("arxiv"));

    let configured = CollectorConfig::from_json_str(MINIMAL).unwrap();
    let overridden = configured.with_arxiv_categories(vec!["stat.ML".to_owned()]);
    assert!(overridden.source_enabled("arxiv"));
    assert_eq!(overridden.arxiv_categories(), ["stat.ML"]);
    assert_eq!(configured.arxiv_categories(), ["cs.LG", "q-bio.GN"]);
}

#[test]
fn biorxiv_category_override_does_not_enable_an_unconfigured_source() {
    let pubmed_only = CollectorConfig::from_json_str(
        r#"{"keywords": ["genome"], "sources": {"pubmed": {"enabled": true}}}"#,
    )
    .unwrap();
    let overridden = pubmed_only.with_biorxiv_categories(vec!["Genomics".to_owned()]);
    assert!(!overridden.source_enabled("biorxiv"));
    assert!(!overridden.sources.contains_key("biorxiv"));

    let configured = CollectorConfig::from_json_str(MINIMAL).unwrap();
    let overridden = configured.with_biorxiv_categories(vec!["Neuroscience".to_owned()]);
    assert!(overridden.source_enabled("biorxiv"));
    assert_eq!(overridden.biorxiv_categories(), ["Neuroscience"]);
    assert_eq!(
        configured.biorxiv_categories(),
        ["Genomics", "Cell Biology"]
    );
}

#[test]
fn normalizes_and_falls_back_for_schedule_configuration() {
    use dailypaper_collector::{CollectorConfig, normalize_schedule_times};
    use serde_json::json;

    let config = CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {"pubmed": {"enabled": true}},
            "schedule": {"enabled": false, "times": ["7:05", "06:00", "06:00", " 23:59 "]}
        })
        .to_string(),
    )
    .unwrap();
    assert!(!config.schedule.enabled);
    assert_eq!(config.schedule.times, vec!["06:00", "07:05", "23:59"]);
    assert_eq!(config.schedule.hour, 6);
    assert_eq!(config.scheduled_hour(), 6);
    assert_eq!(config.schedule_times(), vec!["06:00", "07:05", "23:59"]);
    assert!(!config.schedule_enabled());

    let fallback = CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {"pubmed": {"enabled": true}},
            "schedule": {"enabled": false, "times": ["25:00"], "hour": "9"}
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(fallback.schedule.times, vec!["09:00"]);
    assert_eq!(fallback.schedule.hour, 9);
    assert!(!fallback.schedule.enabled);

    let clamped = CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "sources": {"pubmed": {"enabled": true}},
            "schedule": {"times": [], "hour": 99}
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(clamped.schedule.times, vec!["23:00"]);
    assert!(clamped.schedule_enabled());

    assert_eq!(
        normalize_schedule_times(&["6:05".to_owned(), "06:05".to_owned()]).unwrap(),
        vec!["06:05"]
    );
    assert!(normalize_schedule_times(&[]).is_err());
    assert!(normalize_schedule_times(&["24:00".to_owned()]).is_err());
    assert!(normalize_schedule_times(&["12:60".to_owned()]).is_err());
    assert!(normalize_schedule_times(&["ab:cd".to_owned()]).is_err());
    let too_many = (0..13)
        .map(|hour| format!("{hour:02}:00"))
        .collect::<Vec<_>>();
    assert!(normalize_schedule_times(&too_many).is_err());
}
