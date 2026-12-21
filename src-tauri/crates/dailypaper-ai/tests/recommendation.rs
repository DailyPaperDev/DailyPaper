use dailypaper_ai::AiErrorCategory;
use dailypaper_ai::{MAX_SUGGESTION_KEYWORDS, parse_recommendation_suggestion};

#[test]
fn parses_fenced_json_and_deduplicates_keywords() {
    let reply = "```json\n{\"keywords\": [\" Genomic model \", \"genomic model\", \"long-read\", 42, \"\"], \"summary\": \"  Studies   genomes  \"}\n```";
    let suggestion = parse_recommendation_suggestion(reply).unwrap();
    assert_eq!(suggestion.keywords, vec!["Genomic model", "long-read"]);
    assert_eq!(suggestion.summary, "Studies genomes");
}

#[test]
fn caps_keywords_and_trims_long_summary() {
    let keywords = (0..20)
        .map(|index| format!("\"k{index}\""))
        .collect::<Vec<_>>()
        .join(",");
    let reply = format!(
        "prefix {{\"keywords\":[{keywords}],\"summary\":\"{}\"}} suffix",
        "字".repeat(300)
    );
    let suggestion = parse_recommendation_suggestion(&reply).unwrap();
    assert_eq!(suggestion.keywords.len(), MAX_SUGGESTION_KEYWORDS);
    assert_eq!(suggestion.summary.chars().count(), 240);
}

#[test]
fn rejects_invalid_or_empty_suggestions_with_safe_errors() {
    assert_eq!(
        parse_recommendation_suggestion("no json here")
            .unwrap_err()
            .category,
        AiErrorCategory::Format
    );
    assert_eq!(
        parse_recommendation_suggestion("{\"keywords\": [123, \"   \"]}")
            .unwrap_err()
            .category,
        AiErrorCategory::Empty
    );
    assert_eq!(
        parse_recommendation_suggestion("{\"keywords\": \"not-a-list\"}")
            .unwrap_err()
            .category,
        AiErrorCategory::Empty
    );
}
