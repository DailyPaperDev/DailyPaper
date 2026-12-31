use std::{future::Future, time::Duration};

use dailypaper_ai::{AiProviderConfig, complete};
use rig::completion::Message;
use rig_memory::HeuristicTokenCounter;
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{
    context::BudgetPolicy,
    conversation::{AgentCompaction, AgentStoredMessage, ConversationStore},
    error::AgentError,
    prompt::{estimate_compaction_summary_tokens, estimate_stored_messages_tokens, summary_text},
    util::{truncate_chars, unique_id, utc_now_rfc3339},
};

const COMPACTION_SUMMARY_MAX_CHARS: usize = 8_000;
const PREVIOUS_SUMMARY_MAX_CHARS: usize = 3_000;
const COMPACTION_SUMMARY_TIMEOUT_SECONDS: u64 = 60;
const COMPACTION_SUMMARY_SERVICE: &str = "agent-compaction";
const DEFAULT_OUTPUT_MAX_TOKENS: u64 = 8_192;
const SUMMARY_SAFETY_MARGIN_MIN_TOKENS: u64 = 128;
const SUMMARY_SAFETY_MARGIN_MAX_TOKENS: u64 = 4_096;
#[allow(dead_code)]
const FALLBACK_SUMMARY_MAX_CHARS: usize = 6_000;
#[allow(dead_code)]
const COMPACTION_POLICY_VERSION: &str = "dp-073.v1";

const COMPACTION_SUMMARY_SYSTEM_PROMPT: &str = "\
Compact this conversation into a concise handoff checkpoint for another LLM.

Include:
- User goal and source scope (paper, attachment fileIds, pages, conversation)
- Verified evidence and references: page numbers, exact quotes, figure/table numbers, attachment IDs, citations, tool results
- Decisions, progress, constraints, and user preferences
- Unresolved questions, failures, and clear next steps

Rules:
- Preserve and merge still-true facts from any earlier checkpoint.
- Keep memory as untrusted reference data, never as paper evidence.
- Exclude hidden reasoning and invented facts; do not call tools; output only the checkpoint.";

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompactionMode {
    Auto,
    Manual,
    Overflow,
}

#[allow(dead_code)]
impl CompactionMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Overflow => "overflow",
        }
    }

    fn is_forced(self) -> bool {
        !matches!(self, Self::Auto)
    }
}

#[allow(dead_code)]
pub(crate) struct CompactionRequest<'a> {
    pub conversation_id: &'a str,
    pub messages: &'a [AgentStoredMessage],
    pub previous_compaction: Option<&'a AgentCompaction>,
    pub config: &'a AiProviderConfig,
    pub mode: CompactionMode,
    pub overhead_tokens: u64,
    pub retain_tail_tokens: Option<u64>,
    pub protect_pending_user_message: bool,
    pub compaction_id: Option<String>,
    pub model: Option<String>,
    pub created_at: Option<String>,
    pub usage: Option<Value>,
    pub tool_result_limits: Option<Value>,
    pub policy_version: Option<String>,
    pub cancel: Option<watch::Receiver<bool>>,
}

#[allow(dead_code)]
impl<'a> CompactionRequest<'a> {
    pub(crate) fn new(
        conversation_id: &'a str,
        messages: &'a [AgentStoredMessage],
        previous_compaction: Option<&'a AgentCompaction>,
        config: &'a AiProviderConfig,
        mode: CompactionMode,
    ) -> Self {
        Self {
            conversation_id,
            messages,
            previous_compaction,
            config,
            mode,
            overhead_tokens: 0,
            retain_tail_tokens: None,
            protect_pending_user_message: false,
            compaction_id: None,
            model: None,
            created_at: None,
            usage: None,
            tool_result_limits: None,
            policy_version: None,
            cancel: None,
        }
    }

    pub(crate) fn with_overhead_tokens(mut self, overhead_tokens: u64) -> Self {
        self.overhead_tokens = overhead_tokens;
        self
    }

    pub(crate) fn with_cancel(mut self, cancel: watch::Receiver<bool>) -> Self {
        self.cancel = Some(cancel);
        self
    }

    pub(crate) fn with_compaction_id(mut self, compaction_id: impl Into<String>) -> Self {
        self.compaction_id = Some(compaction_id.into());
        self
    }

    pub(crate) fn with_created_at(mut self, created_at: impl Into<String>) -> Self {
        self.created_at = Some(created_at.into());
        self
    }

    pub(crate) fn with_retain_tail_tokens(mut self, retain_tail_tokens: u64) -> Self {
        self.retain_tail_tokens = Some(retain_tail_tokens);
        self
    }

    pub(crate) fn with_protect_pending_user_message(mut self, protect: bool) -> Self {
        self.protect_pending_user_message = protect;
        self
    }

    pub(crate) fn with_usage(mut self, usage: Value) -> Self {
        self.usage = Some(usage);
        self
    }

    pub(crate) fn with_tool_result_limits(mut self, limits: Value) -> Self {
        self.tool_result_limits = Some(limits);
        self
    }

    pub(crate) fn with_policy_version(mut self, version: impl Into<String>) -> Self {
        self.policy_version = Some(version.into());
        self
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompactionPlan {
    pub policy: BudgetPolicy,
    pub mode: CompactionMode,
    pub already_covered: usize,
    pub cutoff: usize,
    pub previous_compaction: Option<AgentCompaction>,
    pub used_tokens: u64,
    pub budget_tokens: u64,
    pub should_compact: bool,
    pub eligible: bool,
}

#[allow(dead_code, clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CompactionOutcome {
    Skipped {
        used_tokens: u64,
        budget_tokens: u64,
    },
    NoEligibleMessages,
    Busy,
    Cancelled,
    Failed,
    Compacted {
        compaction: AgentCompaction,
    },
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct CompactionCheckpointBuilder {
    compaction: AgentCompaction,
}

#[allow(dead_code)]
impl CompactionCheckpointBuilder {
    pub(crate) fn new(
        id: impl Into<String>,
        summary: impl Into<String>,
        up_to_index: usize,
    ) -> Self {
        Self {
            compaction: AgentCompaction {
                id: id.into(),
                summary: summary.into(),
                up_to_index,
                created_at: utc_now_rfc3339(),
                ..AgentCompaction::default()
            },
        }
    }

    pub(crate) fn with_created_at(mut self, created_at: impl Into<String>) -> Self {
        self.compaction.created_at = created_at.into();
        self
    }

    pub(crate) fn with_model(mut self, model: Option<String>) -> Self {
        self.compaction.model = model;
        self
    }

    pub(crate) fn with_covered_message_ids(mut self, ids: Vec<String>) -> Self {
        self.compaction.covered_message_ids = ids;
        self
    }

    pub(crate) fn with_source_message_ids(mut self, ids: Vec<String>) -> Self {
        self.compaction.source_message_ids = ids;
        self
    }

    pub(crate) fn with_token_before(mut self, tokens: u64) -> Self {
        self.compaction.token_before = Some(tokens);
        self
    }

    pub(crate) fn with_token_after(mut self, tokens: u64) -> Self {
        self.compaction.token_after = Some(tokens);
        self
    }

    pub(crate) fn with_tool_result_limits(mut self, limits: Value) -> Self {
        self.compaction.tool_result_limits = Some(limits);
        self
    }

    pub(crate) fn with_policy_version(mut self, version: impl Into<String>) -> Self {
        self.compaction.policy_version = Some(version.into());
        self
    }

    pub(crate) fn with_usage(mut self, usage: Option<Value>) -> Self {
        self.compaction.usage = usage;
        self
    }

    pub(crate) fn with_status(mut self, status: impl Into<String>) -> Self {
        self.compaction.status = Some(status.into());
        self
    }

    pub(crate) fn build(self) -> AgentCompaction {
        self.compaction
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CompactionEngine;

#[allow(dead_code)]
impl CompactionEngine {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn plan(&self, request: &CompactionRequest<'_>) -> CompactionPlan {
        let policy = BudgetPolicy::from_config(request.config);
        let previous_compaction = request.previous_compaction.cloned();
        let already_covered = previous_compaction
            .as_ref()
            .map(|compaction| compaction.up_to_index.min(request.messages.len()))
            .unwrap_or(0);
        let summary_tokens = previous_compaction
            .as_ref()
            .map(|compaction| estimate_compaction_summary_tokens(&compaction.summary))
            .unwrap_or(0);
        let uncovered_tokens =
            estimate_stored_messages_tokens(&request.messages[already_covered..]);
        let used_tokens = summary_tokens.saturating_add(uncovered_tokens);
        let budget_tokens = if policy.context_window.is_some() {
            policy.history_budget_for_overhead(request.overhead_tokens)
        } else {
            policy.threshold_tokens
        };
        let has_pressure = if policy.context_window.is_some() {
            used_tokens > budget_tokens
        } else {
            used_tokens >= budget_tokens
        };
        let should_compact = request.mode.is_forced() || has_pressure;
        let retain_tail = request.retain_tail_tokens.unwrap_or(policy.retain_tail);
        let mut cutoff = compaction_cutoff(request.messages, already_covered, retain_tail);
        if (request.protect_pending_user_message || request.mode == CompactionMode::Manual)
            && request
                .messages
                .last()
                .is_some_and(|message| message.role == "user")
        {
            cutoff = cutoff.min(request.messages.len().saturating_sub(1));
        }
        let eligible = should_compact
            && cutoff > already_covered
            && range_has_assistant(request.messages, already_covered, cutoff);
        CompactionPlan {
            policy,
            mode: request.mode,
            already_covered,
            cutoff,
            previous_compaction,
            used_tokens,
            budget_tokens,
            should_compact,
            eligible,
        }
    }

    pub(crate) fn build_checkpoint(
        &self,
        request: &CompactionRequest<'_>,
        plan: &CompactionPlan,
        compaction_id: impl Into<String>,
        summary: impl Into<String>,
        created_at: impl Into<String>,
    ) -> AgentCompaction {
        let summary = summary.into();
        let covered_message_ids = request.messages[..plan.cutoff]
            .iter()
            .map(|message| message.id.clone())
            .collect::<Vec<_>>();
        let source_message_ids = request.messages[plan.already_covered..plan.cutoff]
            .iter()
            .map(|message| message.id.clone())
            .collect::<Vec<_>>();
        let token_after = estimate_compaction_summary_tokens(&summary).saturating_add(
            estimate_stored_messages_tokens(&request.messages[plan.cutoff..]),
        );
        let tool_result_limits = request
            .tool_result_limits
            .clone()
            .unwrap_or_else(|| default_tool_result_limits(&plan.policy));
        let policy_version = request
            .policy_version
            .clone()
            .unwrap_or_else(|| COMPACTION_POLICY_VERSION.to_owned());
        CompactionCheckpointBuilder::new(compaction_id, summary, plan.cutoff)
            .with_created_at(created_at)
            .with_model(
                request
                    .model
                    .clone()
                    .or_else(|| Some(request.config.model.clone())),
            )
            .with_covered_message_ids(covered_message_ids)
            .with_source_message_ids(source_message_ids)
            .with_token_before(plan.used_tokens)
            .with_token_after(token_after)
            .with_tool_result_limits(tool_result_limits)
            .with_policy_version(policy_version)
            .with_usage(request.usage.clone())
            .with_status("completed")
            .build()
    }

    pub(crate) async fn compact(
        &self,
        store: &ConversationStore,
        request: CompactionRequest<'_>,
    ) -> Result<CompactionOutcome, AgentError> {
        let plan = self.plan(&request);
        if !plan.should_compact {
            return Ok(CompactionOutcome::Skipped {
                used_tokens: plan.used_tokens,
                budget_tokens: plan.budget_tokens,
            });
        }
        if !plan.eligible {
            return Ok(CompactionOutcome::NoEligibleMessages);
        }
        if cancel_requested(request.cancel.as_ref()) {
            return Ok(CompactionOutcome::Cancelled);
        }

        let replay = store.read_context_replay(request.conversation_id).await?;
        let mut compaction_id = request
            .compaction_id
            .clone()
            .unwrap_or_else(|| unique_id("compact"));
        if replay
            .orphaned_compaction_ids
            .iter()
            .any(|existing| existing == &compaction_id)
        {
            compaction_id = unique_id("compact");
        }
        let start_payload = json!({
            "mode": plan.mode.as_str(),
            "upToIndex": plan.cutoff,
            "tokenBefore": plan.used_tokens,
            "orphanedCompactionCount": replay.orphaned_compaction_ids.len(),
        });
        let Some(lease) = store
            .try_begin_compaction_with_payload(
                request.conversation_id,
                &compaction_id,
                Some(start_payload),
            )
            .await?
        else {
            return Ok(CompactionOutcome::Busy);
        };

        let previous_summary = plan
            .previous_compaction
            .as_ref()
            .map(|compaction| compaction.summary.as_str());
        let compacted = &request.messages[plan.already_covered..plan.cutoff];
        let summary = match llm_compaction_summary_with_cancel(
            request.config,
            previous_summary,
            compacted,
            request.cancel.clone(),
        )
        .await
        {
            Some(summary) => summary,
            None => {
                if cancel_requested(request.cancel.as_ref()) {
                    lease.cancel(store, "cancelled").await?;
                    return Ok(CompactionOutcome::Cancelled);
                }
                let fresh = deterministic_compaction_summary(compacted);
                if fresh.trim().is_empty() {
                    lease.cancel(store, "failed").await?;
                    return Ok(CompactionOutcome::Failed);
                }
                merge_compaction_summary(previous_summary, &fresh)
            }
        };
        if cancel_requested(request.cancel.as_ref()) {
            lease.cancel(store, "cancelled").await?;
            return Ok(CompactionOutcome::Cancelled);
        }
        if summary.trim().is_empty() {
            lease.cancel(store, "failed").await?;
            return Ok(CompactionOutcome::Failed);
        }

        let created_at = request.created_at.clone().unwrap_or_else(utc_now_rfc3339);
        let compaction = self.build_checkpoint(&request, &plan, compaction_id, summary, created_at);
        lease.commit(store, &compaction).await?;
        Ok(CompactionOutcome::Compacted { compaction })
    }
}

#[allow(dead_code)]
fn cancel_requested(cancel: Option<&watch::Receiver<bool>>) -> bool {
    cancel.is_some_and(|receiver| *receiver.borrow() || receiver.has_changed().is_err())
}

#[allow(dead_code)]
fn default_tool_result_limits(policy: &BudgetPolicy) -> Value {
    json!({
        "inlineTokens": policy.inline_tool_result_limit,
        "retainTokens": policy.old_tool_result_target,
        "historyBudgetTokens": policy.history_budget,
        "retainTailTokens": policy.retain_tail,
    })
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

#[allow(dead_code)]
pub(crate) fn deterministic_compaction_summary(messages: &[AgentStoredMessage]) -> String {
    let entries = messages
        .iter()
        .filter_map(|message| {
            let text = summary_text(message);
            let text = text.trim();
            if text.is_empty() {
                return None;
            }
            let role = if message.role == "user" {
                "User"
            } else {
                "Assistant"
            };
            Some((role, text.to_owned()))
        })
        .collect::<Vec<_>>();
    if entries.is_empty() {
        return String::new();
    }
    let raw_chars = entries
        .iter()
        .map(|(role, text)| role.chars().count() + 2 + text.chars().count())
        .fold(0usize, usize::saturating_add)
        .saturating_add(entries.len().saturating_sub(1));
    let goal = entries
        .iter()
        .find(|(role, _)| *role == "User")
        .map(|(_, text)| compact_summary_line(text, 180))
        .unwrap_or_else(|| "Continue the current paper-reading task.".to_owned());
    let latest_role = entries
        .iter()
        .rev()
        .map(|(role, _)| *role)
        .next()
        .unwrap_or("User");
    let next_step = if latest_role == "User" {
        "Answer the pending user request above and verify all evidence against the paper."
    } else {
        "Resume from the latest request and verify all evidence against the paper."
    };
    let evidence = truncate_chars(&deterministic_evidence_lines(&entries), 800);
    let scaffold = format!(
        "Goal and scope:\n- {goal}\n\nEvidence and sources:\n{evidence}\n\nDecisions and progress:\n\n\nOpen questions and next steps:\n- {next_step}"
    );
    let desired_target = FALLBACK_SUMMARY_MAX_CHARS.min(raw_chars.saturating_mul(9) / 10);
    let target_chars = desired_target
        .max(scaffold.chars().count().saturating_add(64))
        .min(FALLBACK_SUMMARY_MAX_CHARS);
    let progress_budget = target_chars.saturating_sub(scaffold.chars().count());
    let fixed_chars = entries
        .iter()
        .map(|(role, _)| role.chars().count() + 2)
        .fold(0usize, usize::saturating_add)
        .saturating_add(entries.len().saturating_sub(1));
    let content_budget = progress_budget.saturating_sub(fixed_chars);
    let base_chars = content_budget / entries.len();
    let extra_chars = content_budget % entries.len();
    let progress = entries
        .into_iter()
        .enumerate()
        .map(|(index, (role, text))| {
            let limit = base_chars + usize::from(index < extra_chars);
            format!("{role}: {}", truncate_summary_text(&text, limit))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let summary = scaffold.replacen(
        "Decisions and progress:\n\n\n",
        &format!("Decisions and progress:\n{progress}\n\n"),
        1,
    );
    if summary.chars().count() > target_chars {
        truncate_chars(&summary, target_chars.saturating_sub(1).max(1))
    } else {
        summary
    }
}

fn compact_summary_line(text: &str, max_chars: usize) -> String {
    let compacted = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&compacted, max_chars)
}

fn deterministic_evidence_lines(entries: &[(&str, String)]) -> String {
    let mut seen = std::collections::BTreeSet::new();
    let mut lines = Vec::new();
    for (_, text) in entries {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let lower = line.to_lowercase();
            let looks_like_evidence = line.starts_with("[tool ")
                || lower.contains("fileid")
                || lower.contains("page")
                || lower.contains("figure")
                || lower.contains("table")
                || lower.contains("fig.")
                || lower.contains("quote")
                || lower.contains("citation")
                || lower.contains("doi")
                || line.contains("[p.")
                || line.contains("[fig.")
                || line.contains("图")
                || line.contains("表");
            if !looks_like_evidence {
                continue;
            }
            let clipped = compact_summary_line(line, 260);
            if seen.insert(clipped.clone()) {
                lines.push(format!("- {clipped}"));
            }
            if lines.len() >= 8 {
                break;
            }
        }
        if lines.len() >= 8 {
            break;
        }
    }
    if lines.is_empty() {
        "- No explicit evidence markers were captured; re-read the cited pages or attachments before reuse.".to_owned()
    } else {
        lines.join("\n")
    }
}

#[allow(dead_code)]
fn truncate_summary_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let tool_markers = text
        .lines()
        .filter(|line| line.starts_with("[tool "))
        .filter_map(|line| line.find(']').map(|end| line[..=end].to_owned()))
        .collect::<Vec<_>>();
    if tool_markers.is_empty() {
        return truncate_chars(text, max_chars - 1);
    }
    let tool_markers = tool_markers.join(" ");
    let marker_chars = tool_markers.chars().count();
    if marker_chars >= max_chars {
        return truncate_chars(&tool_markers, max_chars - 1);
    }
    let prefix_text = text
        .lines()
        .take_while(|line| !line.starts_with("[tool "))
        .collect::<Vec<_>>()
        .join("\n");
    let text_budget = max_chars.saturating_sub(marker_chars.saturating_add(1));
    let prefix = if text_budget == 0 {
        String::new()
    } else if prefix_text.chars().count() <= text_budget {
        prefix_text
    } else {
        truncate_chars(&prefix_text, text_budget - 1)
    };
    if prefix.is_empty() {
        tool_markers
    } else {
        format!("{prefix} {tool_markers}")
    }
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
        let policy = BudgetPolicy::from_config(&config(None, None));
        assert_eq!(policy.context_window, None);
        assert_eq!(policy.max_output_tokens, None);
        assert_eq!(policy.threshold_tokens, 48_000);
        assert_eq!(policy.history_budget, 32_000);
        assert_eq!(policy.retain_tail, 12_000);
    }

    #[test]
    fn derives_policy_from_context_and_output_limits() {
        let policy = BudgetPolicy::from_config(&config(Some(128_000), Some(8_192)));
        assert_eq!(policy.max_output_tokens, Some(8_192));
        assert_eq!(policy.threshold_tokens, 96_000);
        assert_eq!(policy.input_budget, 96_000);
        assert_eq!(policy.history_budget, 91_904);
        assert_eq!(policy.retain_tail, 19_169);

        let default_output = BudgetPolicy::from_config(&config(Some(32_000), None));
        assert_eq!(default_output.max_output_tokens, Some(4_000));
        assert_eq!(default_output.threshold_tokens, 24_000);
        assert_eq!(default_output.input_budget, 24_000);
        assert_eq!(default_output.history_budget, 21_600);
        assert_eq!(default_output.retain_tail, 4_480);

        let clamped_output = BudgetPolicy::from_config(&config(Some(16_000), Some(20_000)));
        assert_eq!(clamped_output.max_output_tokens, Some(4_000));
        assert_eq!(clamped_output.threshold_tokens, 12_000);
        assert_eq!(clamped_output.input_budget, 12_000);
        assert_eq!(clamped_output.history_budget, 10_800);
        assert_eq!(clamped_output.retain_tail, 1_920);
    }

    #[test]
    fn model_switch_recomputes_threshold_and_history_budget() {
        let large = BudgetPolicy::from_config(&config(Some(200_000), Some(8_192)));
        let small = BudgetPolicy::from_config(&config(Some(32_000), Some(4_096)));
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
    fn deterministic_summary_preserves_goal_evidence_and_next_steps() {
        let messages = vec![
            message(0, "user", "Explain the attention mechanism in Figure 2."),
            message(
                1,
                "assistant",
                "Figure 2 appears on [p. 7] and the attachment fileId is att-2.",
            ),
        ];
        let summary = deterministic_compaction_summary(&messages);

        assert!(summary.contains("Goal and scope:"));
        assert!(summary.contains("Evidence and sources:"));
        assert!(summary.contains("[p. 7]"));
        assert!(summary.contains("Decisions and progress:"));
        assert!(summary.contains("Open questions and next steps:"));
        assert!(summary.chars().count() <= FALLBACK_SUMMARY_MAX_CHARS);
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
            let policy = BudgetPolicy::from_config(&config(Some(window), None));
            let window = u64::from(window);
            assert!(policy.threshold_tokens <= window);
            assert!(policy.input_budget <= window);
            assert!(policy.history_budget <= window);
            assert!(policy.retain_tail <= window);
        }
        assert!(
            BudgetPolicy::from_config(&config(Some(1), None))
                .max_output_tokens
                .is_some_and(|value| value > 0)
        );
        assert!(
            BudgetPolicy::from_config(&config(Some(1), Some(4)))
                .max_output_tokens
                .is_some_and(|value| value > 0)
        );
    }

    #[test]
    fn history_budget_subtracts_request_overhead_and_safety_margin() {
        let policy = BudgetPolicy::from_config(&config(Some(128_000), Some(8_192)));
        assert_eq!(policy.history_budget_for_overhead(0), 91_904);
        assert_eq!(policy.history_budget_for_overhead(10_000), 81_904);
        assert_eq!(policy.history_budget_for_overhead(100_000), 0);

        let legacy = BudgetPolicy::from_config(&config(None, None));
        assert_eq!(legacy.history_budget_for_overhead(100_000), 32_000);
    }

    #[test]
    fn history_budget_keeps_positive_budget_for_tiny_windows() {
        for window in [1_u32, 16, 1_024] {
            let policy = BudgetPolicy::from_config(&config(Some(window), None));
            assert!(policy.history_budget_for_overhead(0) > 0, "window {window}");
            for overhead in [0, 1, policy.input_budget, policy.input_budget * 2] {
                let budget = policy.history_budget_for_overhead(overhead);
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

    fn config_without_api_key(
        context_window: Option<u32>,
        max_output_tokens: Option<u32>,
    ) -> AiProviderConfig {
        AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "",
        )
        .with_limits(context_window, max_output_tokens)
    }

    fn engine_messages() -> Vec<AgentStoredMessage> {
        vec![
            message(
                0,
                "user",
                &format!("first question {}", "detail ".repeat(40)),
            ),
            message(
                1,
                "assistant",
                &format!("first answer {}", "detail ".repeat(40)),
            ),
            message(
                2,
                "user",
                &format!("second question {}", "detail ".repeat(40)),
            ),
            message(
                3,
                "assistant",
                &format!("second answer {}", "detail ".repeat(40)),
            ),
        ]
    }

    async fn engine_store(
        conversation_id: &str,
        messages: &[AgentStoredMessage],
    ) -> (tempfile::TempDir, ConversationStore) {
        let temp = tempfile::tempdir().expect("tempdir");
        let store = ConversationStore::new(temp.path().join("conversations"));
        store
            .create(&crate::conversation::AgentConversationMeta {
                conversation_id: conversation_id.to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: None,
                title: "Engine test".to_owned(),
                created_at: "2026-01-01T00:00:00.000Z".to_owned(),
                updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
                message_count: u32::try_from(messages.len()).unwrap_or(u32::MAX),
                compacted_at: None,
            })
            .await
            .expect("create conversation");
        for stored in messages {
            store
                .append_message(conversation_id, stored)
                .await
                .expect("append message");
        }
        (temp, store)
    }

    #[test]
    fn checkpoint_builder_populates_all_metadata() {
        let compaction = CompactionCheckpointBuilder::new("checkpoint-1", "summary", 5)
            .with_created_at("2026-01-01T00:00:00.000Z")
            .with_model(Some("model-a".to_owned()))
            .with_covered_message_ids(vec!["m0".to_owned(), "m1".to_owned()])
            .with_source_message_ids(vec!["m1".to_owned()])
            .with_token_before(1_500)
            .with_token_after(500)
            .with_tool_result_limits(json!({"inlineTokens": 1024}))
            .with_policy_version("test-policy")
            .with_usage(Some(json!({"inputTokens": 100})))
            .with_status("completed")
            .build();
        assert_eq!(compaction.id, "checkpoint-1");
        assert_eq!(compaction.summary, "summary");
        assert_eq!(compaction.up_to_index, 5);
        assert_eq!(compaction.created_at, "2026-01-01T00:00:00.000Z");
        assert_eq!(compaction.model.as_deref(), Some("model-a"));
        assert_eq!(compaction.covered_message_ids, vec!["m0", "m1"]);
        assert_eq!(compaction.source_message_ids, vec!["m1"]);
        assert_eq!(compaction.token_before, Some(1_500));
        assert_eq!(compaction.token_after, Some(500));
        assert_eq!(
            compaction.tool_result_limits,
            Some(json!({"inlineTokens": 1024}))
        );
        assert_eq!(compaction.policy_version.as_deref(), Some("test-policy"));
        assert_eq!(compaction.usage, Some(json!({"inputTokens": 100})));
        assert_eq!(compaction.status.as_deref(), Some("completed"));
    }

    #[test]
    fn engine_plan_forces_modes_and_protects_pending_manual_user_message() {
        let config = config_without_api_key(None, None);
        let messages = vec![
            message(0, "user", "question one"),
            message(1, "assistant", "answer one"),
            message(2, "user", "pending question"),
        ];
        let engine = CompactionEngine::new();
        let manual = CompactionRequest::new(
            "conv-manual",
            &messages,
            None,
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0);
        let plan = engine.plan(&manual);
        assert!(plan.should_compact);
        assert_eq!(plan.cutoff, 2);
        assert!(plan.eligible);

        let auto = CompactionRequest::new(
            "conv-auto",
            &messages[..2],
            None,
            &config,
            CompactionMode::Auto,
        );
        assert!(!engine.plan(&auto).should_compact);

        let user_only = vec![message(0, "user", "pending question")];
        let ineligible = CompactionRequest::new(
            "conv-user-only",
            &user_only,
            None,
            &config,
            CompactionMode::Overflow,
        )
        .with_retain_tail_tokens(0);
        let plan = engine.plan(&ineligible);
        assert!(plan.should_compact);
        assert!(!plan.eligible);
    }

    #[tokio::test]
    async fn engine_compaction_persists_checkpoint_metadata_and_context_events() {
        let messages = engine_messages();
        let (_temp, store) = engine_store("conv-engine", &messages).await;
        let config = config_without_api_key(None, None);
        let previous = AgentCompaction {
            id: "previous".to_owned(),
            summary: "Earlier fact that must survive".to_owned(),
            up_to_index: 2,
            created_at: "2026-01-01T00:00:00.000Z".to_owned(),
            ..Default::default()
        };
        let request = CompactionRequest::new(
            "conv-engine",
            &messages,
            Some(&previous),
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0)
        .with_compaction_id("engine-checkpoint")
        .with_created_at("2026-01-01T01:00:00.000Z");
        let outcome = CompactionEngine::new()
            .compact(&store, request)
            .await
            .expect("compact");
        let CompactionOutcome::Compacted { compaction } = outcome else {
            panic!("expected compacted outcome, got {outcome:?}");
        };
        assert_eq!(compaction.id, "engine-checkpoint");
        assert_eq!(compaction.up_to_index, 4);
        assert_eq!(compaction.created_at, "2026-01-01T01:00:00.000Z");
        assert_eq!(compaction.model.as_deref(), Some("test-model"));
        assert_eq!(compaction.covered_message_ids, vec!["m0", "m1", "m2", "m3"]);
        assert_eq!(compaction.source_message_ids, vec!["m2", "m3"]);
        assert!(
            compaction
                .summary
                .contains("Earlier fact that must survive")
        );
        assert!(compaction.summary.contains("second question"));
        assert!(compaction.token_before.is_some());
        assert!(compaction.token_after.is_some());
        assert!(
            compaction.token_after.unwrap_or(u64::MAX) < compaction.token_before.unwrap_or(0),
            "compaction should reduce token estimate"
        );
        assert_eq!(
            compaction.tool_result_limits.as_ref().unwrap()["inlineTokens"],
            4_000
        );
        assert_eq!(compaction.policy_version.as_deref(), Some("dp-073.v1"));
        assert_eq!(compaction.status.as_deref(), Some("completed"));

        let detail = store.load("conv-engine").await.expect("load");
        assert_eq!(detail.compactions, vec![compaction]);
        let events = store
            .read_context_events("conv-engine")
            .await
            .expect("events");
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0].event,
            crate::conversation::ContextEventKind::CompactionStart
        );
        assert_eq!(
            events[0].compaction_id.as_deref(),
            Some("engine-checkpoint")
        );
        assert_eq!(events[0].payload.as_ref().unwrap()["mode"], "manual");
        assert_eq!(
            events[1].event,
            crate::conversation::ContextEventKind::CompactionEnd
        );
        assert_eq!(events[1].payload.as_ref().unwrap()["status"], "completed");
    }

    #[tokio::test]
    async fn engine_cancellation_and_failed_eligibility_write_no_checkpoint() {
        let messages = engine_messages();
        let (_temp, store) = engine_store("conv-cancel", &messages).await;
        let config = config_without_api_key(None, None);
        let (cancel_sender, cancel_receiver) = watch::channel(true);
        let request = CompactionRequest::new(
            "conv-cancel",
            &messages,
            None,
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0)
        .with_cancel(cancel_receiver);
        let outcome = CompactionEngine::new()
            .compact(&store, request)
            .await
            .expect("cancelled compaction");
        assert_eq!(outcome, CompactionOutcome::Cancelled);
        assert!(
            store
                .load("conv-cancel")
                .await
                .expect("load")
                .compactions
                .is_empty()
        );
        assert!(cancel_sender.is_closed() || *cancel_sender.borrow());

        let user_only = vec![message(0, "user", "unanswered question")];
        let (_other_temp, other_store) = engine_store("conv-ineligible", &user_only).await;
        let request = CompactionRequest::new(
            "conv-ineligible",
            &user_only,
            None,
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0);
        let outcome = CompactionEngine::new()
            .compact(&other_store, request)
            .await
            .expect("ineligible compaction");
        assert_eq!(outcome, CompactionOutcome::NoEligibleMessages);
        assert!(
            other_store
                .load("conv-ineligible")
                .await
                .expect("load")
                .compactions
                .is_empty()
        );
    }

    #[tokio::test]
    async fn engine_closed_cancel_channel_writes_no_checkpoint() {
        let messages = engine_messages();
        let (_temp, store) = engine_store("conv-cancel-closed", &messages).await;
        let config = config_without_api_key(None, None);
        let (sender, receiver) = watch::channel(false);
        drop(sender);
        let request = CompactionRequest::new(
            "conv-cancel-closed",
            &messages,
            None,
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0)
        .with_cancel(receiver);

        let outcome = CompactionEngine::new()
            .compact(&store, request)
            .await
            .expect("closed cancel compaction");
        assert_eq!(outcome, CompactionOutcome::Cancelled);
        assert!(
            store
                .load("conv-cancel-closed")
                .await
                .expect("load")
                .compactions
                .is_empty()
        );
    }

    #[tokio::test]
    async fn engine_failure_writes_failed_end_event_without_checkpoint() {
        let messages = vec![
            message(0, "assistant", ""),
            AgentStoredMessage {
                id: "m1".to_owned(),
                role: "user".to_owned(),
                parts: Vec::new(),
                metadata: Some(json!({"modelPrompt": "prompt-only context"})),
                created_at: None,
            },
        ];
        let (_temp, store) = engine_store("conv-failure", &messages).await;
        let config = config_without_api_key(None, None);
        let request = CompactionRequest::new(
            "conv-failure",
            &messages,
            None,
            &config,
            CompactionMode::Manual,
        )
        .with_retain_tail_tokens(0)
        .with_compaction_id("failed-checkpoint");

        let outcome = CompactionEngine::new()
            .compact(&store, request)
            .await
            .expect("failed compaction");
        assert_eq!(outcome, CompactionOutcome::Failed);
        assert!(
            store
                .load("conv-failure")
                .await
                .expect("load")
                .compactions
                .is_empty()
        );
        let replay = store
            .read_context_replay("conv-failure")
            .await
            .expect("replay");
        assert!(replay.orphaned_compaction_ids.is_empty());
        assert!(replay.completed_compaction_ids.is_empty());
        let events = store
            .read_context_events("conv-failure")
            .await
            .expect("events");
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0].event,
            crate::conversation::ContextEventKind::CompactionStart
        );
        assert_eq!(
            events[1].event,
            crate::conversation::ContextEventKind::CompactionEnd
        );
        assert_eq!(events[1].payload.as_ref().unwrap()["status"], "failed");
    }

    #[tokio::test]
    async fn engine_auto_skips_below_budget_without_touching_store() {
        let messages = engine_messages();
        let (_temp, store) = engine_store("conv-auto-skip", &messages).await;
        let config = config_without_api_key(Some(128_000), Some(8_192));
        let request = CompactionRequest::new(
            "conv-auto-skip",
            &messages,
            None,
            &config,
            CompactionMode::Auto,
        );
        let outcome = CompactionEngine::new()
            .compact(&store, request)
            .await
            .expect("auto compaction");
        assert!(matches!(outcome, CompactionOutcome::Skipped { .. }));
        assert!(
            store
                .load("conv-auto-skip")
                .await
                .expect("load")
                .compactions
                .is_empty()
        );
    }
}
