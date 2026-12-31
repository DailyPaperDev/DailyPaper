use std::{collections::BTreeSet, time::Duration};

use dailypaper_ai::{AiProviderConfig, complete};
use rig::completion::Message;
use rig_memory::HeuristicTokenCounter;
use serde_json::{Value, json};

use crate::{
    conversation::{AgentConversationDetail, AgentStoredMessage, latest_compaction},
    util::truncate_chars,
};

pub const MAX_FOLLOW_UP_QUESTIONS: usize = 3;
const MAX_FOLLOW_UP_QUESTION_CHARS: usize = 180;
const MAX_FOLLOW_UP_MESSAGE_CHARS: usize = 6_000;
const MIN_FOLLOW_UP_MESSAGE_CHARS: usize = 90;
const MAX_FOLLOW_UP_MESSAGES: usize = 16;
const MAX_FOLLOW_UP_INPUT_TOKENS: u64 = 6_000;
const FOLLOW_UP_OUTPUT_TOKENS: u32 = 768;
const FOLLOW_UP_TIMEOUT_SECONDS: u64 = 20;
const FOLLOW_UP_INPUT_MARGIN_TOKENS: u64 = 256;
const FOLLOW_UP_SERVICE: &str = "agent-follow-up-questions";

const FOLLOW_UP_SYSTEM_PROMPT: &str = "\
You generate follow-up questions after a paper-reading conversation. \
Propose at most 3 concise, high-value questions that help the reader notice overlooked issues or new thinking angles.\n\n\
Rules:\n\
- Ground every question in the supplied paper metadata and conversation. Do not invent methods, results, numbers, limitations, or citations.\n\
- Prefer overlooked angles such as assumptions, controls and confounders, alternative explanations, strength of evidence, generalizability, reproducibility, limitations, or comparison with cited work.\n\
- Do not repeat a question that was already asked or answered in the conversation.\n\
- Each question must stand alone, be answerable by inspecting the current paper, and help discover a meaningful follow-up rather than asking for generic advice.\n\
- Output only strict JSON in the form {\"questions\":[\"question 1\",\"question 2\",\"question 3\"]}. No markdown or commentary.";

pub(crate) struct FollowUpPaperContext<'a> {
    pub title: &'a str,
    pub doi: Option<&'a str>,
    pub journal: Option<&'a str>,
}

pub(crate) fn follow_up_request_config(config: &AiProviderConfig) -> AiProviderConfig {
    let mut request = config.clone();
    let desired = config
        .max_output_tokens
        .filter(|value| *value > 0)
        .unwrap_or(FOLLOW_UP_OUTPUT_TOKENS)
        .min(FOLLOW_UP_OUTPUT_TOKENS);
    let cap = match config.context_window {
        Some(0 | 1) => 0,
        Some(window) => desired.min(window.saturating_sub(1)).max(1),
        None => desired.max(1),
    };
    request.max_output_tokens = (cap > 0).then_some(cap);
    request
}

pub(crate) async fn generate_follow_up_questions(
    config: &AiProviderConfig,
    detail: &AgentConversationDetail,
    target_index: usize,
    paper: FollowUpPaperContext<'_>,
    language: Option<&str>,
) -> Vec<String> {
    if config.api_key.trim().is_empty()
        || config.validate().is_err()
        || config.context_window.is_some_and(|window| window < 2)
    {
        return Vec::new();
    }
    let request_config = follow_up_request_config(config);
    let max_input_tokens = follow_up_input_budget(config, &request_config);
    let Some(prompt) =
        build_follow_up_prompt(detail, target_index, &paper, language, max_input_tokens)
    else {
        return Vec::new();
    };
    let response = tokio::time::timeout(
        Duration::from_secs(FOLLOW_UP_TIMEOUT_SECONDS),
        complete(
            &request_config,
            FOLLOW_UP_SYSTEM_PROMPT,
            &prompt,
            0.35,
            FOLLOW_UP_SERVICE,
        ),
    )
    .await;
    let Ok(Ok(response)) = response else {
        return Vec::new();
    };
    parse_follow_up_questions(&response)
}

fn follow_up_input_budget(config: &AiProviderConfig, request: &AiProviderConfig) -> Option<u64> {
    let window = match config.context_window {
        None => return Some(MAX_FOLLOW_UP_INPUT_TOKENS),
        Some(window) if window > 1 => window,
        Some(_) => return None,
    };
    let output = u64::from(request.max_output_tokens.unwrap_or(0));
    Some(
        u64::from(window)
            .saturating_sub(output)
            .saturating_sub(FOLLOW_UP_INPUT_MARGIN_TOKENS)
            .min(MAX_FOLLOW_UP_INPUT_TOKENS),
    )
}

pub(crate) fn build_follow_up_prompt(
    detail: &AgentConversationDetail,
    target_index: usize,
    paper: &FollowUpPaperContext<'_>,
    language: Option<&str>,
    max_input_tokens: Option<u64>,
) -> Option<String> {
    let target = detail.messages.get(target_index)?;
    if target.role != "assistant" || message_plain_text(target).trim().is_empty() {
        return None;
    }
    let mut entries = collect_follow_up_entries(detail, target_index);
    if entries.is_empty() {
        return None;
    }
    let counter = HeuristicTokenCounter::default();
    loop {
        let prompt = assemble_follow_up_prompt(&entries, paper, language);
        let Some(budget) = max_input_tokens else {
            return Some(prompt);
        };
        if prompt_tokens(&counter, &prompt) <= budget {
            return Some(prompt);
        }
        if entries.len() > 2 {
            entries.pop();
            continue;
        }
        let longest = entries
            .iter()
            .enumerate()
            .max_by_key(|(_, entry)| entry.text.chars().count())
            .map(|(index, _)| index)?;
        let current_chars = entries[longest].text.chars().count();
        if current_chars <= MIN_FOLLOW_UP_MESSAGE_CHARS {
            return None;
        }
        let next_chars = current_chars.saturating_mul(3) / 4;
        entries[longest].text = truncate_chars(
            &entries[longest].text,
            next_chars.max(MIN_FOLLOW_UP_MESSAGE_CHARS),
        );
    }
}

#[derive(Clone)]
struct FollowUpEntry {
    role: &'static str,
    text: String,
}

fn collect_follow_up_entries(
    detail: &AgentConversationDetail,
    target_index: usize,
) -> Vec<FollowUpEntry> {
    let mut entries = Vec::new();
    for message in detail.messages[..=target_index].iter().rev() {
        if message.role != "user" && message.role != "assistant" {
            continue;
        }
        let text = message_plain_text(message);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        entries.push(FollowUpEntry {
            role: if message.role == "assistant" {
                "Assistant"
            } else {
                "User"
            },
            text: truncate_chars(trimmed, MAX_FOLLOW_UP_MESSAGE_CHARS),
        });
        if entries.len() >= MAX_FOLLOW_UP_MESSAGES {
            break;
        }
    }
    if let Some(compaction) = latest_compaction(detail)
        && compaction.up_to_index <= target_index
    {
        let summary = compaction.summary.trim();
        if !summary.is_empty() {
            entries.push(FollowUpEntry {
                role: "Conversation summary",
                text: truncate_chars(summary, MAX_FOLLOW_UP_MESSAGE_CHARS),
            });
        }
    }
    entries
}

fn assemble_follow_up_prompt(
    entries: &[FollowUpEntry],
    paper: &FollowUpPaperContext<'_>,
    language: Option<&str>,
) -> String {
    let doi = paper
        .doi
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown");
    let journal = paper
        .journal
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown");
    let mut transcript = entries
        .iter()
        .rev()
        .map(|entry| format!("{}: {}", entry.role, entry.text))
        .collect::<Vec<_>>()
        .join("\n\n");
    if transcript.is_empty() {
        transcript = "(no conversation text)".to_owned();
    }
    format!(
        "[Paper]\nTitle: {title}\nDOI: {doi}\nJournal: {journal}\n\n\
[Recent conversation]\n{transcript}\n\n\
[Task]\nGenerate at most {MAX_FOLLOW_UP_QUESTIONS} paper-specific follow-up questions in {language}. \
Use the final assistant answer as the main anchor, avoid repeating questions already answered, \
and choose overlooked angles that can be verified against this paper.\n\
Return only strict JSON: {{\"questions\":[\"...\"]}}.",
        title = paper.title.trim(),
        language = follow_up_language(language),
    )
}

fn follow_up_language(language: Option<&str>) -> &'static str {
    let normalized = language.unwrap_or("").trim().to_ascii_lowercase();
    if normalized.starts_with("zh") {
        "Simplified Chinese"
    } else if normalized.starts_with("en") {
        "English"
    } else {
        "the same language as the latest user message"
    }
}

fn prompt_tokens(counter: &HeuristicTokenCounter, prompt: &str) -> u64 {
    let system = u64::try_from(counter.count(&Message::System {
        content: FOLLOW_UP_SYSTEM_PROMPT.to_owned(),
    }))
    .unwrap_or(u64::MAX);
    let user = u64::try_from(counter.count(&Message::user(prompt))).unwrap_or(u64::MAX);
    system.saturating_add(user)
}

fn message_plain_text(message: &AgentStoredMessage) -> String {
    let mut chunks = Vec::new();
    for part in &message.parts {
        if part.get("type").and_then(Value::as_str) == Some("text")
            && let Some(text) = part.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            chunks.push(text.trim().to_owned());
        }
    }
    chunks.join("\n\n")
}

pub(crate) fn parse_follow_up_questions(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let text = strip_code_fence(trimmed);
    if let Ok(value) = serde_json::from_str::<Value>(text)
        && let Some(questions) = questions_from_json(&value)
    {
        return clean_questions(questions);
    }
    for (open, close) in [('{', '}'), ('[', ']')] {
        if let (Some(start), Some(end)) = (text.find(open), text.rfind(close))
            && end > start
            && let Ok(value) = serde_json::from_str::<Value>(&text[start..=end])
            && let Some(questions) = questions_from_json(&value)
        {
            return clean_questions(questions);
        }
    }
    let lines = text
        .lines()
        .filter_map(clean_follow_up_line)
        .collect::<Vec<_>>();
    clean_questions(lines)
}

fn strip_code_fence(value: &str) -> &str {
    let mut text = value.trim();
    if let Some(rest) = text.strip_prefix("```") {
        text = rest;
        if let Some(newline) = text.find('\n') {
            let (language, body) = text.split_at(newline);
            if matches!(language.trim().to_ascii_lowercase().as_str(), "json" | "") {
                text = &body[1..];
            }
        }
        if let Some(stripped) = text.trim_end().strip_suffix("```") {
            text = stripped.trim_end();
        }
    }
    text.trim()
}

fn questions_from_json(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Array(items) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        Value::Object(object) => object
            .get("questions")
            .or_else(|| object.get("items"))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            }),
        _ => None,
    }
}

fn clean_follow_up_line(line: &str) -> Option<String> {
    let mut value = line.trim();
    if value.is_empty()
        || value.starts_with("```")
        || value.starts_with('{')
        || value.starts_with('}')
        || value.starts_with('[')
        || value.starts_with(']')
        || value.starts_with("questions\":")
        || value.starts_with("\"questions\"")
    {
        return None;
    }
    for prefix in ["- ", "* ", "• ", "· "] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.trim_start();
            break;
        }
    }
    let mut chars = value.char_indices().peekable();
    let mut prefix_end = 0;
    while let Some((index, ch)) = chars.peek().copied() {
        if ch.is_ascii_digit() {
            prefix_end = index + ch.len_utf8();
            chars.next();
            continue;
        }
        if matches!(ch, '.' | ')' | '、') && prefix_end > 0 {
            prefix_end = index + ch.len_utf8();
            break;
        }
        prefix_end = 0;
        break;
    }
    if prefix_end > 0 && value[prefix_end..].trim_start().chars().count() >= 2 {
        value = value[prefix_end..].trim_start();
    }
    let value = value
        .trim_matches(|ch| matches!(ch, '"' | '\'' | '“' | '”' | '‘' | '’'))
        .trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

fn clean_questions<I>(items: I) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut questions = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in items {
        let collapsed = raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_matches(|ch| matches!(ch, '"' | '\'' | '“' | '”' | '‘' | '’'))
            .trim()
            .to_owned();
        if collapsed.chars().count() < 2 {
            continue;
        }
        let question = truncate_chars(&collapsed, MAX_FOLLOW_UP_QUESTION_CHARS);
        if !seen.insert(question.to_lowercase()) {
            continue;
        }
        questions.push(question);
        if questions.len() >= MAX_FOLLOW_UP_QUESTIONS {
            break;
        }
    }
    questions
}

pub fn follow_up_questions_from_metadata(metadata: Option<&Value>) -> Vec<String> {
    let Some(items) = metadata
        .and_then(|value| value.get("followUpQuestions"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    clean_questions(items.iter().filter_map(Value::as_str).map(str::to_owned))
}

pub(crate) fn set_follow_up_questions(
    message: &mut AgentStoredMessage,
    questions: &[String],
) -> bool {
    let questions = clean_questions(questions.iter().cloned());
    if questions.is_empty() {
        return false;
    }
    if follow_up_questions_from_metadata(message.metadata.as_ref()) == questions {
        return false;
    }
    let metadata = message.metadata.get_or_insert_with(|| json!({}));
    let Some(object) = metadata.as_object_mut() else {
        message.metadata = Some(json!({ "followUpQuestions": questions }));
        return true;
    };
    object.insert("followUpQuestions".to_owned(), json!(questions));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversation::AgentConversationMeta;

    fn detail_with(messages: Vec<AgentStoredMessage>) -> AgentConversationDetail {
        AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: "conv-1".to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: None,
                title: "Discussion".to_owned(),
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                updated_at: "2026-01-01T00:00:00Z".to_owned(),
                message_count: u32::try_from(messages.len()).unwrap_or(u32::MAX),
                compacted_at: None,
            },
            messages,
            compactions: Vec::new(),
        }
    }

    fn message(id: &str, role: &str, text: &str) -> AgentStoredMessage {
        AgentStoredMessage {
            id: id.to_owned(),
            role: role.to_owned(),
            parts: vec![json!({"type": "text", "text": text})],
            metadata: None,
            created_at: None,
        }
    }

    #[test]
    fn parses_json_arrays_objects_and_numbered_lines_with_a_three_question_cap() {
        assert_eq!(
            parse_follow_up_questions(
                "```json\n{\"questions\":[\"First question?\",\"Second question?\",\"Third question?\",\"Fourth question?\"]}\n```",
            ),
            vec!["First question?", "Second question?", "Third question?"]
        );
        assert_eq!(
            parse_follow_up_questions("[\"First question?\", \"Second question?\"]"),
            vec!["First question?", "Second question?"]
        );
        assert_eq!(
            parse_follow_up_questions(
                "1. What controls were missing?\n2. How strong is the evidence?\n3. Does it generalize?",
            ),
            vec![
                "What controls were missing?",
                "How strong is the evidence?",
                "Does it generalize?",
            ]
        );
        assert_eq!(
            parse_follow_up_questions(
                "- Same question?\n- same question?\n- Another question?\n- Third question?\n- Fourth question?",
            ),
            vec!["Same question?", "Another question?", "Third question?"]
        );
    }

    #[test]
    fn builds_a_grounded_bounded_prompt_that_ignores_tools_and_reasoning() {
        let detail = detail_with(vec![
            message("u1", "user", "What did the experiment show?"),
            AgentStoredMessage {
                id: "a1".to_owned(),
                role: "assistant".to_owned(),
                parts: vec![
                    json!({"type": "reasoning", "text": "SECRET_REASONING"}),
                    json!({"type": "text", "text": "The treatment improved the endpoint."}),
                    json!({"type": "dynamic-tool", "toolName": "read_page", "output": {"secret": "TOOL"}}),
                ],
                metadata: None,
                created_at: None,
            },
        ]);
        let paper = FollowUpPaperContext {
            title: "Trial paper",
            doi: Some("10.1000/test"),
            journal: Some("Journal"),
        };
        let prompt =
            build_follow_up_prompt(&detail, 1, &paper, Some("zh-CN"), None).expect("prompt");
        assert!(prompt.contains("Trial paper"));
        assert!(prompt.contains("The treatment improved the endpoint."));
        assert!(prompt.contains("Simplified Chinese"));
        assert!(prompt.contains("at most 3"));
        assert!(!prompt.contains("SECRET_REASONING"));
        assert!(!prompt.contains("read_page"));
        assert!(!prompt.contains("TOOL"));
    }

    #[test]
    fn trims_oldest_context_and_latest_text_to_fit_tight_context_windows() {
        let mut messages = Vec::new();
        for index in 0..6 {
            messages.push(message(
                &format!("u-{index}"),
                "user",
                &format!("old question {index} {}", "x".repeat(500)),
            ));
            messages.push(message(
                &format!("a-{index}"),
                "assistant",
                &format!("latest answer {index} {}", "y".repeat(500)),
            ));
        }
        let detail = detail_with(messages);
        let paper = FollowUpPaperContext {
            title: "Tight paper",
            doi: None,
            journal: None,
        };
        let prompt = build_follow_up_prompt(&detail, 11, &paper, Some("en-US"), Some(400))
            .expect("bounded prompt");
        let counter = HeuristicTokenCounter::default();
        assert!(prompt_tokens(&counter, &prompt) <= 400);
        assert!(prompt.contains("latest answer 5"));
        assert!(!prompt.contains("old question 0"));
    }

    #[test]
    fn includes_the_latest_conversation_summary_when_available() {
        let mut detail = detail_with(vec![
            message("u1", "user", "Summarize the assay limitations."),
            message(
                "a1",
                "assistant",
                "The assay has a small sample and no blinding.",
            ),
        ]);
        detail
            .compactions
            .push(crate::conversation::AgentCompaction {
                id: "compact-1".to_owned(),
                summary: "Earlier discussion covered the cohort and assay design.".to_owned(),
                up_to_index: 0,
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                model: None,
            });
        let paper = FollowUpPaperContext {
            title: "Assay paper",
            doi: None,
            journal: None,
        };
        let prompt =
            build_follow_up_prompt(&detail, 1, &paper, Some("en-US"), None).expect("prompt");
        assert!(prompt.contains("Conversation summary: Earlier discussion covered the cohort"));
    }

    #[test]
    fn caps_request_output_and_respects_small_context_windows() {
        let base = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "key",
        );
        let capped = follow_up_request_config(&base);
        assert_eq!(capped.max_output_tokens, Some(FOLLOW_UP_OUTPUT_TOKENS));

        let configured = base.clone().with_limits(Some(1_000), Some(2_000));
        let small = follow_up_request_config(&configured);
        assert_eq!(small.max_output_tokens, Some(FOLLOW_UP_OUTPUT_TOKENS));

        let tiny = base.clone().with_limits(Some(400), None);
        assert_eq!(follow_up_request_config(&tiny).max_output_tokens, Some(399));
        assert_eq!(
            follow_up_request_config(&base.clone().with_limits(Some(1), None)).max_output_tokens,
            None
        );
    }

    #[test]
    fn input_budget_defaults_when_context_window_is_missing_and_caps_large_windows() {
        let base = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "key",
        );
        let request = follow_up_request_config(&base);
        assert_eq!(
            follow_up_input_budget(&base, &request),
            Some(MAX_FOLLOW_UP_INPUT_TOKENS)
        );

        let large = base.clone().with_limits(Some(128_000), Some(4_096));
        let large_request = follow_up_request_config(&large);
        assert_eq!(
            follow_up_input_budget(&large, &large_request),
            Some(MAX_FOLLOW_UP_INPUT_TOKENS)
        );

        let small = base.clone().with_limits(Some(2_000), None);
        let small_request = follow_up_request_config(&small);
        let expected = 2_000
            - u64::from(small_request.max_output_tokens.unwrap_or(0))
            - FOLLOW_UP_INPUT_MARGIN_TOKENS;
        assert_eq!(
            follow_up_input_budget(&small, &small_request),
            Some(expected)
        );
        assert_eq!(
            follow_up_input_budget(&base.with_limits(Some(1), None), &request),
            None
        );
    }

    #[test]
    fn metadata_helpers_cap_three_and_preserve_other_fields() {
        let mut assistant = message("a1", "assistant", "Answer");
        assistant.metadata = Some(json!({"runId": "run-1"}));
        assert!(set_follow_up_questions(
            &mut assistant,
            &[
                "One?".to_owned(),
                "Two?".to_owned(),
                "Three?".to_owned(),
                "Four?".to_owned(),
            ],
        ));
        let metadata = assistant.metadata.as_ref().expect("metadata");
        assert_eq!(metadata["runId"], "run-1");
        assert_eq!(
            follow_up_questions_from_metadata(Some(metadata)),
            vec!["One?", "Two?", "Three?"]
        );
        assert!(!set_follow_up_questions(
            &mut assistant,
            &["One?".to_owned(), "Two?".to_owned(), "Three?".to_owned()],
        ));
    }
}
