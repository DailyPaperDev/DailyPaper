use dailypaper_collector::{
    TagRule, auto_tags, dedup_keys, make_paper_id, normalize_doi, normalize_title, parse_date,
    require_abstract,
};

#[test]
fn normalizes_doi_variants() {
    assert_eq!(
        normalize_doi("  https://doi.org/10.1000/ABC. "),
        "10.1000/abc"
    );
    assert_eq!(normalize_doi("doi: 10.1234/Test;"), "10.1234/test");
    assert_eq!(normalize_doi("http://dx.doi.org/10.1/x"), "10.1/x");
    assert_eq!(normalize_doi(""), "");
}

#[test]
fn normalizes_titles_case_punctuation_and_unicode() {
    assert_eq!(
        normalize_title("  Café — Genome: A  Study! "),
        "cafe genome a study"
    );
    assert_eq!(
        normalize_title("DNA-seq & Variant Calling"),
        "dna seq variant calling"
    );
    assert_eq!(normalize_title("   "), "");
}

#[test]
fn builds_sorted_unique_dedup_keys_and_stable_paper_ids() {
    let keys = dedup_keys("10.1000/ABC", "A Title");
    assert_eq!(keys, vec!["doi:10.1000/abc", "title:a title"]);
    assert!(dedup_keys("", "   ").is_empty());
    assert_eq!(
        make_paper_id("10.1000/abc", "Title", "europepmc", "src-1"),
        make_paper_id("https://doi.org/10.1000/ABC", "Other", "pubmed", "src-2")
    );
    assert_eq!(
        make_paper_id("", "Title", "source", "src-1"),
        make_paper_id("", "Other", "source", "src-1")
    );
    assert!(make_paper_id("", "Title", "source", "").starts_with("pool-"));
    assert_eq!(make_paper_id("", "Title", "source", "").len(), 17);
}

#[test]
fn parses_dates_like_python_fallback() {
    assert_eq!(parse_date("2026-12-19"), "2026-12-19");
    assert_eq!(parse_date("Published 2026/5/3"), "2026-05-03");
    assert_eq!(parse_date("20261219"), "2026-12-19");
    assert_eq!(parse_date("2026"), "2026-01-01");
    assert_eq!(parse_date("2026-02-30"), "");
    assert_eq!(parse_date("2024-02-29"), "2024-02-29");
    assert_eq!(parse_date("no date"), "");
    assert_eq!(parse_date(""), "");
}

#[test]
fn cleans_abstracts_and_assigns_rule_tags() {
    let cleaned = require_abstract("<p>Hello <b>genome</b> &amp; friends</p>", 10);
    assert_eq!(cleaned, "Hello genome & friends");
    assert_eq!(
        require_abstract(r"&lt;p&gt;Hello\nworld &amp; friends&lt;/p&gt;", 10),
        "Hello world & friends"
    );
    assert_eq!(require_abstract("<p>short</p>", 10), "");
    let rules = vec![
        TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        },
        TagRule {
            tag: "变异检测".to_owned(),
            keywords: vec!["variant calling".to_owned(), "".to_owned()],
        },
        TagRule {
            tag: "长读长".to_owned(),
            keywords: vec!["nanopore".to_owned()],
        },
    ];
    assert_eq!(
        auto_tags(
            "Nanopore long reads for variant calling",
            &rules,
            8,
            "fallback"
        ),
        vec!["长读长", "变异检测"]
    );
    assert_eq!(
        auto_tags("Nanopore reads", &rules, 1, "fallback"),
        vec!["长读长"]
    );
    assert_eq!(
        auto_tags("unmatched", &rules, 8, "fallback"),
        vec!["fallback"]
    );
    assert!(auto_tags("unmatched", &rules, 8, " ").is_empty());
}
