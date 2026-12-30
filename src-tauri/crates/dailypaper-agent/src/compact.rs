use std::{future::Future, time::Duration};

use dailypaper_ai::{AiProviderConfig, complete};
use rig::completion::Message;
use rig_memory::HeuristicTokenCounter;
use tokio::sync::watch;

use crate::{conversation::AgentStoredMessage, prompt::summary_text, util::truncate_chars};

const LEGACY_COMPACT_THRESHOLD_TOKENS: u64 = 48_000;
const LEGACY_HISTORY_TOKEN_BUDGET: u64 = 32_000;
const LEGACY_COMPACT_RETAIN_TOKENS: u64 = 12_000;
const COMPACTION_SUMMARY_MAX_CHARS: usize = 8_000;
const PREVIOUS_SUMMARY_MAX_CHARS: usize = 3_000;
const COMPACTION_SUMMARY_TIMEOUT_SECONDS: u64 = 60;
const COMPACTION_SUMMARY_SERVICE: &str = "agent-compaction";
const DEFAULT_OUTPUT_MAX_TOKENS: u64 = 8_192;
const HEADROOM_MAX_TOKENS: u64 = 32_768;
const REQUEST_SAFETY_MARGIN_MIN_TOKENS: u64 = 256;
const REQUEST_SAFETY_MARGIN_MAX_TOKENS: u64 = 4_096;
const SUMMARY_SAFETY_MARGIN_MIN_TOKENS: u64 = 128;
const SUMMARY_SAFETY_MARGIN_MAX_TOKENS: u64 = 4_096;

const COMPACTION_SUMMARY_SYSTEM_PROMPT: &str = "\
You are performing a context checkpoint compaction. Create a handoff summary for another LLM that will resume this task.

Include:
- Current progress and key decisions already made
- Important context, constraints, or user preferences
- What remains to be done, with clear next steps
- Critical data, examples, references, or tool results needed to continue

Rules:
- If an earlier compacted summary is provided, merge its still-true facts with the new conversation segment instead of dropping them.
- Be concise, structured, and focused on letting the next LLM continue seamlessly.
- Do not include hidden reasoning, invented facts, or tool calls.
- Do not call any tools.
- Output only the checkpoint text.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompactPolicy {
    pub context_window: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub threshold_tokens: u64,
    pub input_budget: u64,
    pub history_budget: u64,
    pub retain_tail: u64,
}

impl CompactPolicy {
    pub(crate) fn from_config(config: &AiProviderConfig) -> Self {
        Self::from_limits(config.context_window, config.max_output_tokens)
    }

    pub(crate) fn from_limits(context_window: Option<u32>, max_output_tokens: Option<u32>) -> Self {
        let Some(window) = context_window.filter(|value| *value > 0) else {
            return Self::legacy();
        };
        let window = u64::from(window);
        let default_output = if window > 1 {
            clamp(window / 8, 1, DEFAULT_OUTPUT_MAX_TOKENS)
        } else {
            0
        };
        let mut output = max_output_tokens
            .filter(|value| *value > 0)
            .map(u64::from)
            .unwrap_or(default_output);
        if output >= window {
            output = if window > 1 {
                (window / 4).clamp(1, window - 1)
            } else {
                0
            };
        }
        let headroom = clamp(window / 4, 0, HEADROOM_MAX_TOKENS);
        let threshold = (window * 9 / 10)
            .min(window.saturating_sub(headroom))
            .max(1);
        let input_budget = threshold
            .min(window.saturating_sub(output))
            .max(1)
            .min(window);
        let history_budget = input_budget
            .saturating_sub((input_budget / 4).min(8_192))
            .max(1)
            .min(input_budget);
        let retain_upper = (threshold / 2).max(1);
        let retain_tail =
            clamp(window.saturating_sub(output) * 16 / 100, 0, retain_upper).min(history_budget);
        Self {
            context_window: Some(u32::try_from(window).unwrap_or(u32::MAX)),
            max_output_tokens: (output > 0).then(|| u32::try_from(output).unwrap_or(u32::MAX)),
            threshold_tokens: threshold,
            input_budget,
            history_budget,
            retain_tail,
        }
    }

    pub(crate) fn history_budget_usize(&self) -> usize {
        usize::try_from(self.history_budget).unwrap_or(usize::MAX)
    }

    pub(crate) fn history_budget_for_overhead(&self, overhead_tokens: u64) -> usize {
        if self.context_window.is_none() {
            return self.history_budget_usize();
        }
        let safety = clamp(
            self.input_budget / 10,
            REQUEST_SAFETY_MARGIN_MIN_TOKENS,
            REQUEST_SAFETY_MARGIN_MAX_TOKENS,
        )
        .min(self.input_budget / 4);
        let budget = self
            .input_budget
            .saturating_sub(overhead_tokens.saturating_add(safety));
        usize::try_from(budget).unwrap_or(usize::MAX)
    }

    fn legacy() -> Self {
        Self {
            context_window: None,
            max_output_tokens: None,
            threshold_tokens: LEGACY_COMPACT_THRESHOLD_TOKENS,
            input_budget: LEGACY_COMPACT_THRESHOLD_TOKENS,
            history_budget: LEGACY_HISTORY_TOKEN_BUDGET,
            retain_tail: LEGACY_COMPACT_RETAIN_TOKENS,
        }
    }
}

pub(crate) fn compaction_cutoff(
    messages: &[AgentStoredMessage],
    already_covered: usize,
    retain_tail_tokens: u64,
) -> usize {
    let covered = already_covered.min(messages.len());
    let Some(latest_index) = messages.len().checked_sub(1) else {
        return 0;
    };
    if latest_index < covered {
        return messages.len();
    }

    let latest_tokens = estimate_message_tokens(&messages[latest_index]);
    if latest_tokens > retain_tail_tokens {
        return messages.len();
    }

    let mut cutoff = latest_index;
    let mut kept_tokens = latest_tokens;
    while cutoff > covered {
        let candidate = cutoff - 1;
        let cost = estimate_message_tokens(&messages[candidate]);
        if kept_tokens.saturating_add(cost) > retain_tail_tokens {
            break;
        }
        kept_tokens = kept_tokens.saturating_add(cost);
        cutoff = candidate;
    }
    cutoff
}

pub(crate) fn range_has_assistant(
    messages: &[AgentStoredMessage],
    start: usize,
    end: usize,
) -> bool {
    messages
        .get(start..end)
        .is_some_and(|slice| slice.iter().any(|message| message.role == "assistant"))
}

pub(crate) async fn llm_compaction_summary_with_cancel(
    config: &AiProviderConfig,
    previous_summary: Option<&str>,
    messages: &[AgentStoredMessage],
    cancel: Option<watch::Receiver<bool>>,
) -> Option<String> {
    if config.api_key.trim().is_empty()
        || config.validate().is_err()
        || config.context_window.is_some_and(|window| window < 2)
    {
        return None;
    }
    let summary_config = summary_request_config(config);
    let max_input_tokens = summary_input_budget_tokens(config, &summary_config);
    let prompt = compaction_summary_prompt_budgeted(previous_summary, messages, max_input_tokens);
    if max_input_tokens.is_some() && prompt.is_empty() {
        return None;
    }
    let request = tokio::time::timeout(
        Duration::from_secs(COMPACTION_SUMMARY_TIMEOUT_SECONDS),
        complete(
            &summary_config,
            COMPACTION_SUMMARY_SYSTEM_PROMPT,
            &prompt,
            0.2,
            COMPACTION_SUMMARY_SERVICE,
        ),
    );
    let response = wait_or_cancel(request, cancel).await?.ok()?.ok()?;
    let trimmed = response.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(truncate_chars(trimmed, COMPACTION_SUMMARY_MAX_CHARS))
    }
}

async fn wait_or_cancel<F>(future: F, cancel: Option<watch::Receiver<bool>>) -> Option<F::Output>
where
    F: Future,
{
    let Some(mut cancel) = cancel else {
        return Some(future.await);
    };
    if *cancel.borrow() {
        return None;
    }
    tokio::select! {
        biased;
        _ = cancel.changed() => None,
        result = future => Some(result),
    }
}

fn summary_input_budget_tokens(
    config: &AiProviderConfig,
    summary_config: &AiProviderConfig,
) -> Option<u64> {
    let window = config.context_window.filter(|value| *value > 1)?;
    let window = u64::from(window);
    let output = summary_config.max_output_tokens.map(u64::from).unwrap_or(0);
    let safety = clamp(
        window / 10,
        SUMMARY_SAFETY_MARGIN_MIN_TOKENS,
        SUMMARY_SAFETY_MARGIN_MAX_TOKENS,
    );
    Some(window.saturating_sub(output).saturating_sub(safety))
}

fn summary_request_config(config: &AiProviderConfig) -> AiProviderConfig {
    let mut summary_config = config.clone();
    let default_cap = config
        .context_window
        .filter(|value| *value > 0)
        .map(|window| {
            let window = u64::from(window);
            clamp(window / 8, 256, DEFAULT_OUTPUT_MAX_TOKENS).min((window / 4).max(1))
        })
        .unwrap_or(4_096);
    let cap = config
        .max_output_tokens
        .filter(|value| *value > 0)
        .map(|value| u64::from(value).min(default_cap))
        .unwrap_or(default_cap);
    let cap = if let Some(window) = config.context_window.filter(|window| *window > 1) {
        cap.max(1).min(u64::from(window) - 1)
    } else if config.context_window.is_some() {
        0
    } else {
        cap.max(1)
    };
    summary_config.max_output_tokens = (cap > 0).then(|| u32::try_from(cap).unwrap_or(u32::MAX));
    summary_config
}

pub(crate) fn merge_compaction_summary(
    previous_summary: Option<&str>,
    fresh_summary: &str,
) -> String {
    let previous = previous_summary
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let fresh = fresh_summary.trim();
    let fresh = truncate_chars(fresh, COMPACTION_SUMMARY_MAX_CHARS);
    let fresh_chars = fresh.chars().count();
    if fresh.is_empty() {
        return previous
            .map(|value| {
                truncate_chars(
                    value,
                    COMPACTION_SUMMARY_MAX_CHARS.min(PREVIOUS_SUMMARY_MAX_CHARS),
                )
            })
            .unwrap_or_default();
    }
    let previous_limit = COMPACTION_SUMMARY_MAX_CHARS
        .saturating_sub(fresh_chars.saturating_add(1))
        .min(PREVIOUS_SUMMARY_MAX_CHARS);
    let Some(previous) = previous.filter(|_| previous_limit > 0) else {
        return fresh;
    };
    format!("{fresh}\n{}", truncate_chars(previous, previous_limit))
}

fn compaction_summary_prompt_budgeted(
    previous_summary: Option<&str>,
    messages: &[AgentStoredMessage],
    max_input_tokens: Option<u64>,
) -> String {
    compaction_summary_prompt_within_budget(previous_summary, messages, max_input_tokens)
        .unwrap_or_default()
}

fn compaction_summary_prompt_within_budget(
    previous_summary: Option<&str>,
    messages: &[AgentStoredMessage],
    max_input_tokens: Option<u64>,
) -> Option<String> {
    let previous = previous_summary
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(max_input_tokens) = max_input_tokens else {
        let transcript = compaction_transcript_budgeted(messages, None);
        return Some(compaction_prompt(previous, &transcript));
    };

    let counter = HeuristicTokenCounter::default();
    let system_tokens = counter.count(&Message::System {
        content: COMPACTION_SUMMARY_SYSTEM_PROMPT.to_owned(),
    }) as u64;
    let user_budget = max_input_tokens.saturating_sub(system_tokens);
    if user_message_tokens(&counter, &compaction_prompt(None, "(empty segment)")) > user_budget {
        return None;
    }

    let lines = compaction_transcript_lines(messages);
    let full_transcript = transcript_from_lines(&lines);
    let full_prompt = compaction_prompt(previous, &full_transcript);
    if user_message_tokens(&counter, &full_prompt) <= user_budget {
        return Some(full_prompt);
    }

    let previous_target = previous.and_then(|previous_text| {
        let minimal_transcript = "(empty segment)";
        let scaffold_tokens =
            user_message_tokens(&counter, &compaction_prompt(Some("x"), minimal_transcript));
        let content_budget = user_budget.saturating_sub(scaffold_tokens);
        let previous_allowance = scaffold_tokens
            .saturating_add(content_budget / 3)
            .min(user_budget);
        fit_previous_summary(
            previous_text,
            minimal_transcript,
            previous_allowance,
            &counter,
        )
    });
    let transcript = select_transcript(&lines, previous_target.as_deref(), user_budget, &counter);
    let previous = previous.and_then(|previous_text| {
        fit_previous_summary(previous_text, &transcript, user_budget, &counter)
    });
    let prompt = compaction_prompt(previous.as_deref(), &transcript);
    (user_message_tokens(&counter, &prompt) <= user_budget).then_some(prompt)
}

fn compaction_prompt(previous: Option<&str>, transcript: &str) -> String {
    let mut sections = Vec::new();
    if let Some(previous) = previous.map(str::trim).filter(|value| !value.is_empty()) {
        sections.push(format!("Earlier compacted summary:\n{previous}"));
    }
    sections.push(format!("Conversation segment to compact:\n{transcript}"));
    sections.push("Return the complete updated checkpoint text.".to_owned());
    sections.join("\n\n")
}

fn user_message_tokens(counter: &HeuristicTokenCounter, prompt: &str) -> u64 {
    u64::try_from(counter.count(&Message::user(prompt))).unwrap_or(u64::MAX)
}

fn compaction_transcript_lines(messages: &[AgentStoredMessage]) -> Vec<String> {
    let mut lines = Vec::new();
    for message in messages {
        let text = summary_text(message);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let role = if message.role == "assistant" {
            "Assistant"
        } else {
            "User"
        };
        lines.push(format!("{role}: {text}"));
    }
    lines
}

fn transcript_from_lines(lines: &[String]) -> String {
    if lines.is_empty() {
        "(empty segment)".to_owned()
    } else {
        lines.join("\n")
    }
}

fn transcript_with_omitted(lines: &[String], kept: usize) -> String {
    let start = lines.len().saturating_sub(kept);
    let mut parts = Vec::with_capacity(kept.saturating_add(usize::from(start > 0)));
    if start > 0 {
        parts.push(format!(
            "[Earlier {start} messages omitted for context budget]"
        ));
    }
    parts.extend(lines[start..].iter().cloned());
    parts.join("\n")
}

fn select_transcript(
    lines: &[String],
    previous: Option<&str>,
    user_budget: u64,
    counter: &HeuristicTokenCounter,
) -> String {
    if lines.is_empty() {
        return "(empty segment)".to_owned();
    }
    let fits = |candidate: &str| {
        user_message_tokens(counter, &compaction_prompt(previous, candidate)) <= user_budget
    };
    let full = lines.join("\n");
    if fits(&full) {
        return full;
    }
    let marker_only = transcript_with_omitted(lines, 0);
    let mut selected = if fits(&marker_only) {
        marker_only
    } else {
        "(empty segment)".to_owned()
    };
    for kept in 1..lines.len() {
        let candidate = transcript_with_omitted(lines, kept);
        if !fits(&candidate) {
            break;
        }
        selected = candidate;
    }
    selected
}

fn fit_previous_summary(
    previous: &str,
    transcript: &str,
    user_budget: u64,
    counter: &HeuristicTokenCounter,
) -> Option<String> {
    let total_chars = previous.chars().count();
    if total_chars == 0 {
        return None;
    }
    let fits = |chars: usize| {
        let candidate = truncate_chars(previous, chars);
        user_message_tokens(counter, &compaction_prompt(Some(&candidate), transcript))
            <= user_budget
    };
    if !fits(1) {
        return None;
    }
    let mut low = 1usize;
    let mut high = total_chars;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if fits(mid) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    Some(if low >= total_chars {
        previous.to_owned()
    } else {
        truncate_chars(previous, low)
    })
}

fn compaction_transcript_budgeted(
    messages: &[AgentStoredMessage],
    token_budget: Option<u64>,
) -> String {
    let lines = compaction_transcript_lines(messages);
    let Some(budget) = token_budget else {
        return transcript_from_lines(&lines);
    };
    if lines.is_empty() {
        return "(empty segment)".to_owned();
    }
    let counter = HeuristicTokenCounter::default();
    let fits = |candidate: &str| {
        u64::try_from(counter.count(&Message::user(candidate))).unwrap_or(u64::MAX) <= budget
    };
    let full = lines.join("\n");
    if fits(&full) {
        return full;
    }
    let marker_only = transcript_with_omitted(&lines, 0);
    let mut selected = if fits(&marker_only) {
        marker_only
    } else {
        "(empty segment)".to_owned()
    };
    for kept in 1..lines.len() {
        let candidate = transcript_with_omitted(&lines, kept);
        if !fits(&candidate) {
            break;
        }
        selected = candidate;
    }
    selected
}

fn estimate_message_tokens(message: &AgentStoredMessage) -> u64 {
    crate::prompt::estimate_stored_message_tokens(message)
}

fn clamp(value: u64, min: u64, max: u64) -> u64 {
    value.max(min).min(max.max(min))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn config(context_window: Option<u32>, max_output_tokens: Option<u32>) -> AiProviderConfig {
        AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "test-key",
        )
        .with_limits(context_window, max_output_tokens)
    }

    fn message(index: usize, role: &str, text: &str) -> AgentStoredMessage {
        AgentStoredMessage {
            id: format!("m{index}"),
            role: role.to_owned(),
            parts: vec![json!({"type": "text", "text": text})],
            metadata: None,
            created_at: None,
        }
    }

    fn summary_request_token_count(prompt: &str) -> u64 {
        let counter = HeuristicTokenCounter::default();
        let system_tokens = counter.count(&Message::System {
            content: COMPACTION_SUMMARY_SYSTEM_PROMPT.to_owned(),
        }) as u64;
        let user_tokens = counter.count(&Message::user(prompt)) as u64;
        system_tokens.saturating_add(user_tokens)
    }

    #[test]
    fn legacy_provider_uses_safe_compact_fallbacks() {
        let policy = CompactPolicy::from_config(&config(None, None));
        assert_eq!(policy.context_window, None);
        assert_eq!(policy.max_output_tokens, None);
        assert_eq!(policy.threshold_tokens, 48_000);
        assert_eq!(policy.history_budget, 32_000);
        assert_eq!(policy.retain_tail, 12_000);
    }

    #[test]
    fn derives_policy_from_context_and_output_limits() {
        let policy = CompactPolicy::from_config(&config(Some(128_000), Some(8_192)));
        assert_eq!(policy.max_output_tokens, Some(8_192));
        assert_eq!(policy.threshold_tokens, 96_000);
        assert_eq!(policy.input_budget, 96_000);
        assert_eq!(policy.history_budget, 87_808);
        assert_eq!(policy.retain_tail, 19_169);

        let default_output = CompactPolicy::from_config(&config(Some(32_000), None));
        assert_eq!(default_output.max_output_tokens, Some(4_000));
        assert_eq!(default_output.threshold_tokens, 24_000);
        assert_eq!(default_output.input_budget, 24_000);
        assert_eq!(default_output.history_budget, 18_000);
        assert_eq!(default_output.retain_tail, 4_480);

        let clamped_output = CompactPolicy::from_config(&config(Some(16_000), Some(20_000)));
        assert_eq!(clamped_output.max_output_tokens, Some(4_000));
        assert_eq!(clamped_output.threshold_tokens, 12_000);
        assert_eq!(clamped_output.input_budget, 12_000);
        assert_eq!(clamped_output.history_budget, 9_000);
        assert_eq!(clamped_output.retain_tail, 1_920);
    }

    #[test]
    fn model_switch_recomputes_threshold_and_history_budget() {
        let large = CompactPolicy::from_config(&config(Some(200_000), Some(8_192)));
        let small = CompactPolicy::from_config(&config(Some(32_000), Some(4_096)));
        assert!(large.threshold_tokens > small.threshold_tokens);
        assert!(large.history_budget > small.history_budget);
        assert!(large.retain_tail > small.retain_tail);
        assert_ne!(large, small);
    }

    #[test]
    fn cutoff_keeps_whole_tail_messages_and_never_splits_the_latest() {
        let messages = (0..6)
            .map(|index| {
                let role = if index % 2 == 0 { "user" } else { "assistant" };
                message(
                    index,
                    role,
                    &format!("message {index} {}", "detail ".repeat(200)),
                )
            })
            .collect::<Vec<_>>();
        let costs = messages
            .iter()
            .map(estimate_message_tokens)
            .collect::<Vec<_>>();
        let retain = costs[4] + costs[5];
        let cutoff = compaction_cutoff(&messages, 0, retain);
        assert_eq!(cutoff, 4);
        assert!(range_has_assistant(&messages, 0, cutoff));

        let only_latest = compaction_cutoff(&messages, 0, 0);
        assert_eq!(only_latest, messages.len());
        assert!(range_has_assistant(&messages, 0, only_latest));

        let no_new_messages = compaction_cutoff(&messages, messages.len(), retain);
        assert_eq!(no_new_messages, messages.len());
    }

    #[test]
    fn cutoff_includes_an_oversized_latest_assistant_message() {
        let messages = vec![
            message(0, "user", "earlier request"),
            message(1, "assistant", &format!("latest {}", "detail ".repeat(200))),
        ];
        let latest_tokens = estimate_message_tokens(&messages[1]);
        let cutoff = compaction_cutoff(&messages, 0, latest_tokens - 1);

        assert_eq!(cutoff, messages.len());
        assert!(range_has_assistant(&messages, 0, cutoff));
    }

    #[test]
    fn cutoff_stops_at_already_covered_boundary() {
        let messages = (0..4)
            .map(|index| message(index, "user", "tiny"))
            .collect::<Vec<_>>();
        let cutoff = compaction_cutoff(&messages, 2, 1_000_000);
        assert_eq!(cutoff, 2);
        assert!(!range_has_assistant(&messages, 2, cutoff));
    }

    #[test]
    fn merge_preserves_previous_summary_and_caps_output() {
        let previous = format!("earlier {}", "a".repeat(4_000));
        let fresh = "new checkpoint";
        let merged = merge_compaction_summary(Some(&previous), fresh);
        assert!(merged.contains("earlier"));
        assert!(merged.contains(fresh));
        assert!(merged.chars().count() <= COMPACTION_SUMMARY_MAX_CHARS + 1);
    }

    #[test]
    fn merge_prioritizes_fresh_summary_over_previous_truncation() {
        let fresh = format!("fresh {}", "f".repeat(7_000));
        let previous = format!("previous {}", "p".repeat(5_000));
        let merged = merge_compaction_summary(Some(&previous), &fresh);
        assert!(merged.starts_with(&fresh));
        assert!(merged.contains("previous "));
        assert!(merged.chars().count() <= COMPACTION_SUMMARY_MAX_CHARS + 1);
        let previous_part = merged
            .strip_prefix(&fresh)
            .expect("fresh summary prefix")
            .trim_start();
        assert!(previous_part.chars().count() <= PREVIOUS_SUMMARY_MAX_CHARS + 1);

        let oversized_fresh = "x".repeat(COMPACTION_SUMMARY_MAX_CHARS + 500);
        let merged = merge_compaction_summary(Some(&previous), &oversized_fresh);
        assert!(merged.starts_with(&"x".repeat(COMPACTION_SUMMARY_MAX_CHARS)));
        assert!(!merged.contains("previous"));
        assert!(merged.chars().count() <= COMPACTION_SUMMARY_MAX_CHARS + 1);
    }

    #[test]
    fn compaction_prompt_includes_previous_summary_and_sanitized_transcript() {
        let tool_message = AgentStoredMessage {
            id: "assistant-tool".to_owned(),
            role: "assistant".to_owned(),
            parts: vec![
                json!({"type": "reasoning", "text": "hidden reasoning"}),
                json!({
                    "type": "dynamic-tool",
                    "toolName": "read_page",
                    "toolCallId": "call-1",
                    "state": "output-available",
                    "input": {"pageIndex": 0, "rect": {"x": 1, "y": 2}},
                    "output": {
                        "markdown": "Original page text",
                        "elements": [{"kind": "text", "text": "Original page text", "bbox": [1,2,3,4]}]
                    }
                }),
            ],
            metadata: None,
            created_at: None,
        };
        let prompt = compaction_summary_prompt_budgeted(
            Some("Earlier decisions"),
            &[
                message(0, "user", "Explain the method"),
                tool_message.clone(),
            ],
            None,
        );
        assert!(prompt.contains("Earlier decisions"));
        assert!(prompt.contains("User: Explain the method"));
        assert!(prompt.contains("Original page text"));
        assert!(!prompt.contains("hidden reasoning"));
        assert!(!prompt.contains("bbox"));
        assert!(!prompt.contains("\"rect\""));

        let previous = format!("Earlier decisions {}", "detail ".repeat(1_000));
        let budgeted = compaction_summary_prompt_budgeted(
            Some(&previous),
            &[message(0, "user", "Explain the method"), tool_message],
            Some(1_024),
        );
        assert!(summary_request_token_count(&budgeted) <= 1_024);
        assert!(budgeted.contains("Original page text"));
        assert!(!budgeted.contains("hidden reasoning"));
        assert!(!budgeted.contains("bbox"));
        assert!(!budgeted.contains("\"rect\""));
    }

    #[tokio::test]
    async fn llm_summary_skips_config_without_api_key() {
        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "",
        )
        .with_limits(Some(128_000), Some(8_192));
        let summary = llm_compaction_summary_with_cancel(
            &config,
            Some("Earlier decisions"),
            &[message(0, "user", "Continue")],
            None,
        )
        .await;
        assert!(summary.is_none());
    }

    #[test]
    fn summary_request_caps_output_against_context_window() {
        let large = summary_request_config(&config(Some(128_000), Some(32_000)));
        assert_eq!(large.max_output_tokens, Some(8_192));

        let small = summary_request_config(&config(Some(8_192), Some(4_096)));
        assert_eq!(small.max_output_tokens, Some(1_024));

        let tiny = summary_request_config(&config(Some(1_024), None));
        assert_eq!(tiny.max_output_tokens, Some(256));

        let legacy = summary_request_config(&config(None, Some(2_048)));
        assert_eq!(legacy.max_output_tokens, Some(2_048));

        let single_token = summary_request_config(&config(Some(1), None));
        assert_eq!(single_token.max_output_tokens, None);
    }

    #[test]
    fn tiny_context_window_policy_never_exceeds_window() {
        for window in [1_u32, 2, 16, 1_024] {
            let policy = CompactPolicy::from_config(&config(Some(window), None));
            let window = u64::from(window);
            assert!(policy.threshold_tokens <= window);
            assert!(policy.input_budget <= window);
            assert!(policy.history_budget <= window);
            assert!(policy.retain_tail <= window);
        }
        assert_eq!(
            CompactPolicy::from_config(&config(Some(1), None)).max_output_tokens,
            None
        );
        assert_eq!(
            CompactPolicy::from_config(&config(Some(1), Some(4))).max_output_tokens,
            None
        );
    }

    #[test]
    fn history_budget_subtracts_request_overhead_and_safety_margin() {
        let policy = CompactPolicy::from_config(&config(Some(128_000), Some(8_192)));
        assert_eq!(policy.history_budget_for_overhead(0), 91_904);
        assert_eq!(policy.history_budget_for_overhead(10_000), 81_904);
        assert_eq!(policy.history_budget_for_overhead(100_000), 0);

        let legacy = CompactPolicy::from_config(&config(None, None));
        assert_eq!(legacy.history_budget_for_overhead(100_000), 32_000);
    }

    #[test]
    fn history_budget_keeps_positive_budget_for_tiny_windows() {
        for window in [1_u32, 16, 1_024] {
            let policy = CompactPolicy::from_config(&config(Some(window), None));
            assert!(policy.history_budget_for_overhead(0) > 0, "window {window}");
            for overhead in [0, 1, policy.input_budget, policy.input_budget * 2] {
                let budget = u64::try_from(policy.history_budget_for_overhead(overhead)).unwrap();
                assert!(budget <= policy.input_budget, "window {window}");
            }
            assert_eq!(policy.history_budget_for_overhead(policy.input_budget), 0);
        }
    }

    #[test]
    fn summary_prompt_truncates_transcript_to_input_budget() {
        let messages = (0..10)
            .map(|index| {
                message(
                    index,
                    if index % 2 == 0 { "user" } else { "assistant" },
                    &format!("message {index} {}", "detail ".repeat(200)),
                )
            })
            .collect::<Vec<_>>();
        let prompt = compaction_summary_prompt_budgeted(None, &messages, Some(400));
        assert!(prompt.contains("message 9"));
        assert!(!prompt.contains("message 0"));
        assert!(prompt.contains("omitted"));
    }

    #[test]
    fn summary_prompt_fits_budget_with_long_previous_summary() {
        let previous = format!("previous fact {}", "p".repeat(8_000));
        let messages = (0..10)
            .map(|index| {
                message(
                    index,
                    if index % 2 == 0 { "user" } else { "assistant" },
                    &format!("message {index} {}", "detail ".repeat(200)),
                )
            })
            .collect::<Vec<_>>();
        for budget in [256_u64, 512, 1_024, 2_048] {
            let prompt =
                compaction_summary_prompt_budgeted(Some(&previous), &messages, Some(budget));
            assert!(!prompt.is_empty(), "budget {budget}");
            assert!(
                summary_request_token_count(&prompt) <= budget,
                "prompt exceeded budget {budget}"
            );
            assert!(prompt.contains("Earlier compacted summary"));
            assert!(prompt.contains("Conversation segment to compact"));
            assert!(!prompt.contains(&previous));
        }
        let prompt = compaction_summary_prompt_budgeted(Some(&previous), &messages, Some(1_024));
        assert!(prompt.contains("message 9"));
        assert!(prompt.contains("omitted"));
        assert!(prompt.contains('…'));
    }

    #[test]
    fn summary_prompt_fits_tiny_context_window_budget() {
        let config = config(Some(1_024), None);
        let summary_config = summary_request_config(&config);
        let budget = summary_input_budget_tokens(&config, &summary_config).unwrap();
        assert!(budget > 0);
        let previous = format!("previous fact {}", "p".repeat(4_000));
        let messages = (0..6)
            .map(|index| {
                message(
                    index,
                    if index % 2 == 0 { "user" } else { "assistant" },
                    &format!("message {index} {}", "detail ".repeat(120)),
                )
            })
            .collect::<Vec<_>>();
        let prompt = compaction_summary_prompt_budgeted(Some(&previous), &messages, Some(budget));
        assert!(!prompt.is_empty());
        assert!(summary_request_token_count(&prompt) <= budget);
    }

    #[tokio::test]
    async fn llm_summary_returns_none_when_minimal_prompt_exceeds_budget() {
        for window in [16_u32, 128, 256] {
            let config = config(Some(window), None);
            let summary_config = summary_request_config(&config);
            let budget = summary_input_budget_tokens(&config, &summary_config).unwrap();
            let prompt = compaction_summary_prompt_budgeted(None, &[], Some(budget));
            assert!(prompt.is_empty(), "window {window}");
            let summary = llm_compaction_summary_with_cancel(
                &config,
                Some("Earlier decisions"),
                &[message(0, "user", "Continue")],
                None,
            )
            .await;
            assert!(summary.is_none(), "window {window}");
        }
    }
}
