use std::collections::BTreeMap;

use dailypaper_recommend::{IntentProfile, RecommendationModel};
use dailypaper_storage::PaperRecord;

fn paper(
    id: &str,
    title: &str,
    tags: &[&str],
    journal: &str,
    published: &str,
    method: &str,
) -> PaperRecord {
    PaperRecord {
        id: id.to_owned(),
        run_date: "2026-12-20".to_owned(),
        published: published.to_owned(),
        journal: journal.to_owned(),
        journal_group: "core".to_owned(),
        title: title.to_owned(),
        doi: format!("10.1000/{id}"),
        method: method.to_owned(),
        contribution: String::new(),
        data_code: String::new(),
        availability: "verified".to_owned(),
        links: Vec::new(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        short_title: None,
        abstract_text: None,
        pdf_url: None,
        oa_url: None,
        pdf_checked_at: None,
        abstract_zh: None,
        translated_at: None,
        translation_model: None,
        title_zh: None,
        title_translated_at: None,
        title_translation_model: None,
        method_generated_at: None,
        contribution_generated_at: None,
        insight_model: None,
        supplementary_url: None,
        pool_only: false,
        pool_added_at: None,
        collected_date: "2026-12-20".to_owned(),
        library_member: false,
    }
}

fn sample_papers() -> Vec<PaperRecord> {
    vec![
        paper(
            "p1",
            "Single-cell long-read sequencing of cancer genomes",
            &["long-read sequencing", "cancer genomics"],
            "Nature",
            "2026-12-19",
            "Nanopore sequencing assembles cancer genomes.",
        ),
        paper(
            "p2",
            "CRISPR screening reveals immune evasion mechanisms",
            &["CRISPR", "immunology"],
            "Science",
            "2026-11-01",
            "Genome-wide CRISPR screen in immune cells.",
        ),
        paper(
            "p3",
            "Bayesian models for single-cell RNA velocity",
            &["single-cell", "statistics"],
            "Cell",
            "2025-01-05",
            "Bayesian hierarchical model for RNA velocity.",
        ),
        paper(
            "p4",
            "Long-read metagenomics of the human gut microbiome",
            &["long-read sequencing", "microbiome"],
            "Nature",
            "2026-10-10",
            "Nanopore long-read metagenomic sequencing.",
        ),
    ]
}

#[test]
fn ranks_matches_dimensions_and_sources_from_ratings_and_intent() {
    let papers = sample_papers();
    let ratings = BTreeMap::from([
        ("p1".to_owned(), 5),
        ("p2".to_owned(), 4),
        ("p3".to_owned(), 3),
        ("p4".to_owned(), 1),
    ]);
    let profile = IntentProfile {
        keywords: vec!["long-read".to_owned(), "cancer".to_owned()],
        description: "single-cell genomics".to_owned(),
        ai_enabled: true,
        ai_keywords: vec!["nanopore".to_owned()],
    };
    let result = RecommendationModel::new(&papers).recommend(&ratings, &profile);

    assert!(result.has_signal);
    assert_eq!(result.stats.total, 4);
    assert_eq!(result.stats.rated, 4);
    assert_eq!(result.stats.positive, 2);
    assert_eq!(result.stats.negative, 1);
    assert_eq!(result.stats.neutral, 1);
    assert!(result.signals.ratings);
    assert!(result.signals.intent);
    assert!(result.signals.ai);
    assert!(result.positive_tags.contains(&"cancer genomics".to_owned()));
    assert!(result.negative_tags.contains(&"microbiome".to_owned()));

    let top = result.scores["p1"].clone();
    assert!(top.score > result.scores["p4"].score);
    assert_eq!(top.tone, "positive");
    assert!(top.signal);
    let keyword = top
        .dimensions
        .iter()
        .find(|dimension| dimension.key == "keyword")
        .unwrap();
    assert_eq!(keyword.percent, 97);
    assert_eq!(keyword.tone, "positive");
    assert_eq!(keyword.note.as_deref(), Some("命中：long-read、cancer"));
    let description = top
        .dimensions
        .iter()
        .find(|dimension| dimension.key == "description")
        .unwrap();
    assert!(description.percent > 0);
    assert!(
        top.reasons
            .iter()
            .any(|reason| reason.contains("long-read"))
    );
    assert!(top.top_positive.is_some());
    assert!((top.score - 0.5).abs() < 0.8);

    let gap = result.scores["p3"].clone();
    assert!(
        gap.dimensions
            .iter()
            .any(|dimension| dimension.key == "topic")
    );
    assert!(gap.score < top.score);
    assert!(result.scores["p4"].signal);
}

#[test]
fn no_rating_or_intent_returns_neutral_unsignaled_scores() {
    let papers = sample_papers();
    let profile = IntentProfile {
        keywords: Vec::new(),
        description: String::new(),
        ai_enabled: false,
        ai_keywords: Vec::new(),
    };
    let result = RecommendationModel::new(&papers).recommend(&BTreeMap::new(), &profile);
    assert!(!result.has_signal);
    assert_eq!(result.stats.rated, 0);
    for id in ["p1", "p2", "p3", "p4"] {
        let score = &result.scores[id];
        assert_eq!(score.score, 0.0);
        assert_eq!(score.match_score, 50);
        assert_eq!(score.tone, "neutral");
        assert!(!score.signal);
        assert!(score.dimensions.is_empty());
        assert!(score.reasons.is_empty());
    }
}

#[test]
fn keyword_only_signal_uses_keywords_without_rating_terms() {
    let papers = sample_papers();
    let profile = IntentProfile {
        keywords: vec!["crispr".to_owned()],
        description: String::new(),
        ai_enabled: false,
        ai_keywords: Vec::new(),
    };
    let result = RecommendationModel::new(&papers).recommend(&BTreeMap::new(), &profile);
    assert!(result.has_signal);
    assert!(!result.signals.ratings);
    assert!(result.signals.intent);
    assert!(!result.signals.ai);
    assert!(result.scores["p2"].score > result.scores["p1"].score);
    let match_dimension = result.scores["p2"]
        .dimensions
        .iter()
        .find(|dimension| dimension.key == "keyword")
        .unwrap();
    assert_eq!(match_dimension.percent, 100);
    assert!(result.scores["p2"].signal);
}

#[test]
fn biorxiv_preprints_receive_normal_topic_and_intent_recommendation_scores() {
    let mut papers = sample_papers();
    let mut preprint = paper(
        "b1",
        "Single-cell long-read sequencing of cancer genomes",
        &["long-read sequencing", "cancer genomics"],
        "bioRxiv",
        "2026-12-21",
        "Nanopore sequencing assembles cancer genomes.",
    );
    preprint.journal_group = "extended".to_owned();
    papers.push(preprint);
    let ratings = BTreeMap::from([
        ("p1".to_owned(), 5),
        ("p2".to_owned(), 4),
        ("p3".to_owned(), 3),
        ("p4".to_owned(), 1),
    ]);
    let profile = IntentProfile {
        keywords: vec!["long-read".to_owned()],
        description: "single-cell cancer genomics".to_owned(),
        ai_enabled: false,
        ai_keywords: Vec::new(),
    };
    let result = RecommendationModel::new(&papers).recommend(&ratings, &profile);
    let score = &result.scores["b1"];
    assert!(score.signal);
    assert!(score.score > 0.2, "bioRxiv score was {}", score.score);
    assert!(
        score
            .dimensions
            .iter()
            .any(|dimension| dimension.key == "keyword" && dimension.percent > 0),
        "bioRxiv should match the configured keyword dimension"
    );
    assert!(result.scores["b1"].score >= result.scores["p2"].score);
}
