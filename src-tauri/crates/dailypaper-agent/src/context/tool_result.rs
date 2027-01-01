//! Deterministic governance for model-visible tool results.
//!
//! The module is self-contained so the context layer can declare it directly:
//! it describes per-tool budgets, spills oversized payloads through
//! [`ArtifactStore`] text artifacts, redacts inline image data while preserving
//! artifact references, and prunes old tool results without removing their
//! tool-call/result pairing.

use std::sync::Arc;

use rig::{
    completion::Message,
    message::{DocumentSourceKind, Image, MimeType, ToolResultContent, UserContent},
    tool::ToolOutput,
};
use serde_json::{Map, Value, json};

use crate::{artifacts::ArtifactStore, error::AgentError};

/// Names of the existing reading-agent tools covered by the default policy
/// registry.
#[cfg(test)]
pub const KNOWN_AGENT_TOOL_NAMES: &[&str] = &[
    "read_page",
    "search_paper",
    "analyze_paper_attachments",
    "search",
    "Read",
    "read_paper_sections",
    "get_figure",
    "locate_region",
    "get_references",
    "lookup_reference",
    "focus_pdf",
    "open_cited_paper",
    "request_snapshot",
    "list_paper_conversations",
    "read_paper_conversation",
    "highlight_passage",
    "list_annotations",
    "update_annotation",
    "delete_annotation",
];

const RESERVED_ENVELOPE_FIELDS: &[&str] = &[
    "truncated",
    "fileId",
    "characterCount",
    "lineCount",
    "tokenEstimate",
    "head",
    "tail",
    "omitted",
    "readHint",
    "sourceFileId",
];

const INLINE_BINARY_FIELDS: &[&str] = &[
    "data",
    "base64",
    "imageData",
    "image_data",
    "rawBytes",
    "raw_bytes",
    "blob",
];

const PATH_FIELDS: &[&str] = &[
    "path",
    "filePath",
    "file_path",
    "localPath",
    "local_path",
    "absolutePath",
    "absolute_path",
    "filesystemPath",
    "filesystem_path",
    "artifactPath",
    "artifact_path",
    "storagePath",
    "storage_path",
    "tempPath",
    "temp_path",
    "sourcePath",
    "source_path",
    "markdownFile",
    "markdown_file",
];

const READ_PAGE_CRITICAL_FIELDS: &[&str] = &[
    "pageIndex",
    "pageNumber",
    "pageCount",
    "figureLocations",
    "markdownTruncated",
    "elementCount",
    "cacheHit",
    "reuseHint",
];

const SEARCH_PAPER_CRITICAL_FIELDS: &[&str] = &[
    "query",
    "count",
    "pageCount",
    "figureLocations",
    "cacheHit",
    "reuseHint",
];

const READ_PAPER_SECTIONS_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "mode",
    "returnedCharacterCount",
    "truncated",
    "nextSectionId",
    "nextSectionName",
    "nextOffset",
    "missingSections",
    "continuationHint",
    "pageCount",
    "cacheHit",
    "reuseHint",
];

const ANALYZE_ATTACHMENTS_CRITICAL_FIELDS: &[&str] = &[
    "paperId",
    "mode",
    "query",
    "attachmentId",
    "displayName",
    "kind",
    "pageIndex",
    "pageNumber",
    "pageCount",
    "attachmentCount",
    "count",
    "indexedCount",
    "totalPageCount",
    "limit",
    "truncated",
    "cacheHit",
    "reuseHint",
];

const GET_FIGURE_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "pageIndex",
    "pageNumber",
    "figureNumber",
    "figureLabel",
    "artifactId",
    "fileName",
    "mediaType",
];

const LOCATE_REGION_CRITICAL_FIELDS: &[&str] = &["pageIndex", "pageNumber", "count"];

const REQUEST_SNAPSHOT_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "pageIndex",
    "pageNumber",
    "artifactId",
    "fileName",
    "mediaType",
    "reason",
];

const SEARCH_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "mode",
    "query",
    "requestedUrl",
    "finalUrl",
    "source",
    "requestedSource",
    "total",
    "count",
    "sourcesTried",
    "fileId",
    "cacheHit",
    "reuseHint",
];

const READ_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "fileId",
    "sizeBytes",
    "startLine",
    "startColumn",
    "endLine",
    "endColumn",
    "returnedLineCount",
    "contentCharacterCount",
    "lineTruncated",
    "nextStartLine",
    "nextStartColumn",
    "cacheHit",
    "reuseHint",
];

const GET_REFERENCES_CRITICAL_FIELDS: &[&str] = &["count", "total", "offset"];

const LOOKUP_REFERENCE_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "doi",
    "title",
    "year",
    "inLibrary",
    "libraryPaperId",
    "oaPdfAvailable",
];

const FOCUS_PDF_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "pageIndex",
    "pageNumber",
    "zoom",
    "figureNumber",
    "figureLabel",
    "kind",
];

const OPEN_CITED_PAPER_CRITICAL_FIELDS: &[&str] = &[
    "status",
    "title",
    "doi",
    "sourceId",
    "paperId",
    "attachmentId",
    "pageCount",
    "inLibrary",
    "excerptPage",
    "excerptPageNumber",
    "count",
    "url",
];

const LIST_CONVERSATIONS_CRITICAL_FIELDS: &[&str] =
    &["paperId", "currentConversationId", "count", "total"];

const READ_CONVERSATION_CRITICAL_FIELDS: &[&str] = &[
    "conversationId",
    "title",
    "paperId",
    "attachmentId",
    "messageCount",
    "returnedMessages",
    "truncated",
    "isCurrent",
];

const HIGHLIGHT_CRITICAL_FIELDS: &[&str] = &["status", "annotationId", "pageIndex", "pageNumber"];

const LIST_ANNOTATIONS_CRITICAL_FIELDS: &[&str] =
    &["status", "pageIndex", "pageNumber", "count", "total"];

const UPDATE_ANNOTATION_CRITICAL_FIELDS: &[&str] = &["status", "annotationId"];

const DELETE_ANNOTATION_CRITICAL_FIELDS: &[&str] = &["status", "annotationId"];

const DEFAULT_CRITICAL_FIELDS: &[&str] = &["status"];

/// Which older tool results should be reduced first when context pressure
/// requires deterministic pruning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrunePriority {
    First,
    Normal,
    Last,
    Never,
}

impl PrunePriority {
    #[allow(dead_code)]
    pub const fn is_prunable(self) -> bool {
        !matches!(self, Self::Never)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Normal => "normal",
            Self::Last => "last",
            Self::Never => "never",
        }
    }

    /// Maximum tokens retained for an oversized result with this priority.
    /// Higher prune-priority results are compressed more aggressively:
    /// `First` keeps at most one quarter, `Normal` one half, `Last` the full
    /// target, and `Never` is left untouched.
    pub fn target_tokens(self, base_target: usize) -> Option<usize> {
        let base = if base_target == 0 { 1 } else { base_target };
        match self {
            Self::First => Some((base / 4).max(1)),
            Self::Normal => Some((base / 2).max(1)),
            Self::Last => Some(base),
            Self::Never => None,
        }
    }
}

/// How image data is treated before a result can reach model context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImagePolicy {
    /// Remove inline base64/raw bytes and keep the existing artifact/fileId
    /// reference or an explicit `imageRefs` placeholder.
    ReferenceOnly,
    /// Remove inline image data without retaining artifact references.
    Omit,
}

/// Per-tool limits and retention rules for model-visible tool output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolResultPolicy {
    pub max_inline_tokens: usize,
    pub critical_fields: &'static [&'static str],
    pub spill_enabled: bool,
    pub prune_priority: PrunePriority,
    pub image_policy: ImagePolicy,
}

impl ToolResultPolicy {
    pub const fn new(
        max_inline_tokens: usize,
        critical_fields: &'static [&'static str],
        spill_enabled: bool,
        prune_priority: PrunePriority,
        image_policy: ImagePolicy,
    ) -> Self {
        Self {
            max_inline_tokens,
            critical_fields,
            spill_enabled,
            prune_priority,
            image_policy,
        }
    }
}

/// Return the policy for a known tool, or a safe spill-enabled fallback for a
/// newly added tool that has not declared its own policy yet.
pub fn policy_for_tool(tool_name: &str, inline_limit_tokens: usize) -> ToolResultPolicy {
    let limit = inline_limit_tokens.max(1);
    match tool_name {
        "read_page" => ToolResultPolicy::new(
            limit,
            READ_PAGE_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::Omit,
        ),
        "search_paper" => ToolResultPolicy::new(
            limit.min(4_000),
            SEARCH_PAPER_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "read_paper_sections" => ToolResultPolicy::new(
            limit,
            READ_PAPER_SECTIONS_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::Omit,
        ),
        "analyze_paper_attachments" => ToolResultPolicy::new(
            limit,
            ANALYZE_ATTACHMENTS_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "get_figure" => ToolResultPolicy::new(
            limit.min(2_000),
            GET_FIGURE_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::ReferenceOnly,
        ),
        "locate_region" => ToolResultPolicy::new(
            limit,
            LOCATE_REGION_CRITICAL_FIELDS,
            true,
            PrunePriority::Normal,
            ImagePolicy::Omit,
        ),
        "request_snapshot" => ToolResultPolicy::new(
            limit.min(2_000),
            REQUEST_SNAPSHOT_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::ReferenceOnly,
        ),
        "search" => ToolResultPolicy::new(
            limit,
            SEARCH_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "Read" => ToolResultPolicy::new(
            limit,
            READ_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::Omit,
        ),
        "get_references" => ToolResultPolicy::new(
            limit,
            GET_REFERENCES_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "lookup_reference" => ToolResultPolicy::new(
            limit.min(2_000),
            LOOKUP_REFERENCE_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "focus_pdf" => ToolResultPolicy::new(
            limit.min(1_200),
            FOCUS_PDF_CRITICAL_FIELDS,
            true,
            PrunePriority::Last,
            ImagePolicy::Omit,
        ),
        "open_cited_paper" => ToolResultPolicy::new(
            limit.min(4_000),
            OPEN_CITED_PAPER_CRITICAL_FIELDS,
            true,
            PrunePriority::Normal,
            ImagePolicy::Omit,
        ),
        "list_paper_conversations" => ToolResultPolicy::new(
            limit.min(2_000),
            LIST_CONVERSATIONS_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "read_paper_conversation" => ToolResultPolicy::new(
            limit.min(4_000),
            READ_CONVERSATION_CRITICAL_FIELDS,
            true,
            PrunePriority::First,
            ImagePolicy::Omit,
        ),
        "highlight_passage" => ToolResultPolicy::new(
            limit.min(1_200),
            HIGHLIGHT_CRITICAL_FIELDS,
            false,
            PrunePriority::Never,
            ImagePolicy::Omit,
        ),
        "list_annotations" => ToolResultPolicy::new(
            limit.min(4_000),
            LIST_ANNOTATIONS_CRITICAL_FIELDS,
            false,
            PrunePriority::Never,
            ImagePolicy::Omit,
        ),
        "update_annotation" => ToolResultPolicy::new(
            limit.min(1_200),
            UPDATE_ANNOTATION_CRITICAL_FIELDS,
            false,
            PrunePriority::Never,
            ImagePolicy::Omit,
        ),
        "delete_annotation" => ToolResultPolicy::new(
            limit.min(1_200),
            DELETE_ANNOTATION_CRITICAL_FIELDS,
            false,
            PrunePriority::Never,
            ImagePolicy::Omit,
        ),
        _ => ToolResultPolicy::new(
            limit,
            DEFAULT_CRITICAL_FIELDS,
            true,
            PrunePriority::Normal,
            ImagePolicy::ReferenceOnly,
        ),
    }
}

/// Return every known tool name paired with its policy for the supplied inline
/// budget.
#[cfg(test)]
pub fn known_tool_policies(inline_limit_tokens: usize) -> Vec<(&'static str, ToolResultPolicy)> {
    KNOWN_AGENT_TOOL_NAMES
        .iter()
        .map(|name| (*name, policy_for_tool(name, inline_limit_tokens)))
        .collect()
}

/// Metadata for a full tool result stored as a session text artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpillMetadata {
    pub file_id: String,
    pub character_count: usize,
    pub line_count: usize,
    pub token_estimate: usize,
    pub size_bytes: u64,
}

/// Model-visible tool output plus the spill and token accounting produced by
/// governance.
#[derive(Clone, Debug)]
pub struct GovernedToolResult {
    pub output: ToolOutput,
    pub spill: Option<SpillMetadata>,
    pub truncated: bool,
    pub original_tokens: usize,
}

impl GovernedToolResult {
    pub fn file_id(&self) -> Option<&str> {
        self.spill.as_ref().map(|spill| spill.file_id.as_str())
    }
}

/// Governor that spills oversized results into the active conversation's
/// private artifact directory.
#[derive(Clone, Copy, Debug)]
pub struct ToolResultGovernor<'a> {
    artifacts: &'a ArtifactStore,
    conversation_id: &'a str,
}

impl<'a> ToolResultGovernor<'a> {
    pub fn new(artifacts: &'a ArtifactStore, conversation_id: &'a str) -> Self {
        Self {
            artifacts,
            conversation_id,
        }
    }

    #[cfg(test)]
    pub async fn govern_json(
        &self,
        tool_name: &str,
        value: Value,
        inline_limit_tokens: usize,
    ) -> Result<GovernedToolResult, AgentError> {
        let policy = policy_for_tool(tool_name, inline_limit_tokens);
        self.govern_json_with_policy(&policy, value).await
    }

    pub async fn govern_output(
        &self,
        tool_name: &str,
        output: ToolOutput,
        inline_limit_tokens: usize,
    ) -> Result<GovernedToolResult, AgentError> {
        let policy = policy_for_tool(tool_name, inline_limit_tokens);
        self.govern_output_with_policy(&policy, output).await
    }

    #[cfg(test)]
    pub async fn govern_json_with_policy(
        &self,
        policy: &ToolResultPolicy,
        value: Value,
    ) -> Result<GovernedToolResult, AgentError> {
        let (sanitized, _) = sanitize_json_value_with_flag(&value, policy.image_policy);
        self.govern_prepared(policy, PreparedOutput::Json(sanitized))
            .await
    }

    pub async fn govern_output_with_policy(
        &self,
        policy: &ToolResultPolicy,
        output: ToolOutput,
    ) -> Result<GovernedToolResult, AgentError> {
        let (prepared, _) = prepare_output(output, policy.image_policy);
        self.govern_prepared(policy, prepared).await
    }

    async fn govern_prepared(
        &self,
        policy: &ToolResultPolicy,
        prepared: PreparedOutput,
    ) -> Result<GovernedToolResult, AgentError> {
        let full_text = prepared.serialize();
        let full_tokens = estimate_text_tokens(&full_text);
        if full_tokens <= policy.max_inline_tokens {
            let output = prepared.into_tool_output();
            return Ok(GovernedToolResult {
                output,
                spill: None,
                truncated: false,
                original_tokens: full_tokens,
            });
        }

        let source = prepared.json_value();
        if policy.spill_enabled {
            let saved = self
                .artifacts
                .save_text(self.conversation_id, &full_text)
                .await?;
            let envelope = build_truncated_envelope(
                source,
                policy,
                Some(&saved.file_id),
                &full_text,
                full_tokens,
            );
            let spill = Some(SpillMetadata {
                file_id: saved.file_id,
                character_count: saved.character_count,
                line_count: saved.line_count,
                token_estimate: full_tokens,
                size_bytes: saved.size_bytes,
            });
            Ok(GovernedToolResult {
                output: ToolOutput::json(envelope),
                spill,
                truncated: true,
                original_tokens: full_tokens,
            })
        } else {
            let envelope = build_truncated_envelope(source, policy, None, &full_text, full_tokens);
            Ok(GovernedToolResult {
                output: ToolOutput::json(envelope),
                spill: None,
                truncated: true,
                original_tokens: full_tokens,
            })
        }
    }
}

/// Remove inline image data and path-like fields from a JSON tool result while
/// retaining artifact/fileId references according to `image_policy`.
#[cfg(test)]
pub fn sanitize_json_value(value: &Value, image_policy: ImagePolicy) -> Value {
    sanitize_json_value_with_flag(value, image_policy).0
}

/// Sanitize a [`ToolOutput`] without applying spill or token limits.
#[cfg(test)]
pub fn sanitize_tool_output(output: ToolOutput, image_policy: ImagePolicy) -> ToolOutput {
    prepare_output(output, image_policy).0.into_tool_output()
}

/// Estimate tokens with a CJK-friendly deterministic heuristic: ASCII uses
/// four characters per token, CJK characters count individually, and other
/// non-ASCII characters use two characters per token.
pub fn estimate_text_tokens(text: &str) -> usize {
    let mut ascii = 0usize;
    let mut cjk = 0usize;
    let mut other = 0usize;
    for character in text.chars() {
        if character.is_ascii() {
            ascii += 1;
        } else if is_cjk_character(character) {
            cjk += 1;
        } else {
            other += 1;
        }
    }
    ascii.div_ceil(4) + cjk + other.div_ceil(2)
}

/// Estimate the compact JSON token cost of a value.
pub fn estimate_json_tokens(value: &Value) -> usize {
    serde_json::to_string(&canonical_json_value(value))
        .map(|text| estimate_text_tokens(&text))
        .unwrap_or(usize::MAX)
}

/// Result of deterministically pruning one text block to a token target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrunedText {
    pub text: String,
    pub original_tokens: usize,
    pub result_tokens: usize,
    pub omitted_characters: usize,
    pub omitted_lines: usize,
    pub pruned: bool,
}

/// Deterministically retain an ordered head/tail of `text` and insert an
/// explicit omission marker between them. The returned text fits
/// `target_tokens` whenever the marker itself fits; `target_tokens == 0`
/// returns the minimal ellipsis marker.
pub fn prune_text_to_tokens(text: &str, target_tokens: usize) -> PrunedText {
    let original_tokens = estimate_text_tokens(text);
    if original_tokens <= target_tokens {
        return PrunedText {
            text: text.to_owned(),
            original_tokens,
            result_tokens: original_tokens,
            omitted_characters: 0,
            omitted_lines: 0,
            pruned: false,
        };
    }

    let total_chars = text.chars().count();
    let total_lines = count_lines(text);
    if target_tokens == 0 {
        let marker = "…".to_owned();
        let result_tokens = estimate_text_tokens(&marker);
        return PrunedText {
            text: marker,
            original_tokens,
            result_tokens,
            omitted_characters: total_chars,
            omitted_lines: total_lines,
            pruned: true,
        };
    }

    let initial_marker = omission_marker(total_chars, total_lines);
    let initial_marker_tokens = estimate_text_tokens(&initial_marker);
    if initial_marker_tokens < target_tokens {
        let mut preview_budget = target_tokens.saturating_sub(initial_marker_tokens);
        for _ in 0..8 {
            let head_budget = preview_budget * 55 / 100;
            let tail_budget = preview_budget.saturating_sub(head_budget);
            let head = prefix_within_token_budget(text, head_budget);
            let head_chars = head.chars().count();
            let tail = suffix_after_within_token_budget(text, head_chars, tail_budget);
            let tail_chars = tail.chars().count();
            let omitted_characters = total_chars.saturating_sub(head_chars + tail_chars);
            let omitted_lines =
                total_lines.saturating_sub(count_lines(&head).saturating_add(count_lines(&tail)));
            let marker = omission_marker(omitted_characters, omitted_lines);
            let candidate = format!("{head}{marker}{tail}");
            let result_tokens = estimate_text_tokens(&candidate);
            if result_tokens <= target_tokens || preview_budget == 0 {
                return PrunedText {
                    text: candidate,
                    original_tokens,
                    result_tokens,
                    omitted_characters,
                    omitted_lines,
                    pruned: true,
                };
            }
            let over = result_tokens.saturating_sub(target_tokens).max(1);
            let next_budget = preview_budget.saturating_sub(over);
            preview_budget = if next_budget == preview_budget {
                preview_budget.saturating_sub(1)
            } else {
                next_budget
            };
        }
    }

    for marker in [
        format!("[… {total_chars} characters / {total_lines} lines omitted …]"),
        format!("…{total_chars}…"),
        "…".to_owned(),
    ] {
        let result_tokens = estimate_text_tokens(&marker);
        if result_tokens <= target_tokens {
            return PrunedText {
                text: marker,
                original_tokens,
                result_tokens,
                omitted_characters: total_chars,
                omitted_lines: total_lines,
                pruned: true,
            };
        }
    }

    let marker = "…".to_owned();
    PrunedText {
        text: marker,
        original_tokens,
        result_tokens: estimate_text_tokens("…"),
        omitted_characters: total_chars,
        omitted_lines: total_lines,
        pruned: true,
    }
}

/// Outcome of pruning the tool-result blocks in one message.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PruneOutcome {
    pub message: Message,
    pub pruned_tool_results: usize,
}

/// Audit metadata for one tool result reduced during context pruning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrunedToolResult {
    pub call_id: String,
    pub tool_name: String,
    pub priority: PrunePriority,
    pub original_tokens: usize,
    pub result_tokens: usize,
    pub omitted_characters: usize,
    pub omitted_lines: usize,
    pub file_id: Option<String>,
    pub source_file_id: Option<String>,
    pub artifact_id: Option<String>,
}

impl PrunedToolResult {
    pub const fn saved_tokens(&self) -> usize {
        self.original_tokens.saturating_sub(self.result_tokens)
    }
}

/// Pruned shared messages plus deterministic per-result audit metadata.
#[derive(Clone, Debug)]
pub struct PruneBatchOutcome {
    pub messages: Vec<Arc<Message>>,
    pub pruned: Vec<PrunedToolResult>,
}

#[derive(Clone, Debug)]
struct MessagePruneOutcome {
    message: Message,
    pruned: Vec<PrunedToolResult>,
}

/// Prune oversized text/JSON blocks in every tool result of `message`.
/// Tool-call/result pairing, tool names, call IDs, error flags, and non-text
/// blocks remain intact.
#[cfg(test)]
pub fn prune_tool_result_message(
    message: &Message,
    target_tokens_per_result: usize,
) -> PruneOutcome {
    let outcome =
        prune_tool_result_message_selected(message, target_tokens_per_result, |_name, _policy| {
            Some(target_tokens_per_result.max(1))
        });
    PruneOutcome {
        message: outcome.message,
        pruned_tool_results: outcome.pruned.len(),
    }
}

/// Deterministically prune tool results in messages older than the most recent
/// `keep_recent_messages` messages. Results are processed in strict
/// [`PrunePriority::First`], [`PrunePriority::Normal`], [`PrunePriority::Last`]
/// order, and policies marked [`PrunePriority::Never`] are left untouched.
#[cfg(test)]
pub fn prune_older_tool_results(
    messages: &[Message],
    target_tokens_per_result: usize,
    keep_recent_messages: usize,
) -> Vec<Message> {
    let arcs = messages.iter().cloned().map(Arc::new).collect::<Vec<_>>();
    prune_older_tool_results_with_report_arc(&arcs, target_tokens_per_result, keep_recent_messages)
        .messages
        .into_iter()
        .map(|message| message.as_ref().clone())
        .collect()
}

/// Shared-message variant of [`prune_older_tool_results`]. Messages that do
/// not need pruning retain their original allocation so cache-sensitive
/// history comparisons stay stable.
#[allow(dead_code)]
pub fn prune_older_tool_results_arc(
    messages: &[Arc<Message>],
    target_tokens_per_result: usize,
    keep_recent_messages: usize,
) -> Vec<Arc<Message>> {
    prune_older_tool_results_with_report_arc(
        messages,
        target_tokens_per_result,
        keep_recent_messages,
    )
    .messages
}

/// Shared-message variant that also returns per-result metadata for runtime
/// `tool-result/pruned` context events.
pub fn prune_older_tool_results_with_report_arc(
    messages: &[Arc<Message>],
    target_tokens_per_result: usize,
    keep_recent_messages: usize,
) -> PruneBatchOutcome {
    let cutoff = messages.len().saturating_sub(keep_recent_messages);
    let mut output = messages.to_vec();
    let mut pruned = Vec::new();
    for priority in [
        PrunePriority::First,
        PrunePriority::Normal,
        PrunePriority::Last,
    ] {
        for message in output.iter_mut().take(cutoff) {
            let outcome = prune_tool_result_message_selected(
                message,
                target_tokens_per_result,
                |_name, policy| {
                    (policy.prune_priority == priority)
                        .then(|| {
                            policy
                                .prune_priority
                                .target_tokens(target_tokens_per_result)
                        })
                        .flatten()
                },
            );
            if outcome.pruned.is_empty() {
                continue;
            }
            pruned.extend(outcome.pruned);
            *message = Arc::new(outcome.message);
        }
    }
    PruneBatchOutcome {
        messages: output,
        pruned,
    }
}

fn prune_tool_result_message_selected<F>(
    message: &Message,
    base_target_tokens: usize,
    select_target: F,
) -> MessagePruneOutcome
where
    F: Fn(&str, ToolResultPolicy) -> Option<usize>,
{
    let base_target_tokens = base_target_tokens.max(1);
    let Message::User { content } = message else {
        return MessagePruneOutcome {
            message: message.clone(),
            pruned: Vec::new(),
        };
    };

    let mut output = Vec::with_capacity(content.len());
    let mut pruned = Vec::new();
    for item in content {
        let UserContent::ToolResult(result) = item else {
            output.push(item.clone());
            continue;
        };
        let name = result.name.to_string();
        let policy = policy_for_tool(&name, base_target_tokens);
        let Some(effective_target) = select_target(&name, policy) else {
            output.push(item.clone());
            continue;
        };
        let original_tokens = tool_result_text_tokens(&result.content);
        if original_tokens <= base_target_tokens {
            output.push(item.clone());
            continue;
        }
        let (pruned_content, omitted_characters, omitted_lines) =
            prune_tool_result_content(&result.content, effective_target.max(1), &policy);
        if pruned_content == result.content {
            output.push(item.clone());
            continue;
        }
        let result_tokens = tool_result_text_tokens(&pruned_content);
        let (file_id, source_file_id, artifact_id) =
            extract_result_references(result.content.as_slice());
        let mut pruned_result = result.clone();
        pruned_result.content = pruned_content;
        output.push(UserContent::ToolResult(pruned_result));
        pruned.push(PrunedToolResult {
            call_id: result.call.to_string(),
            tool_name: name,
            priority: policy.prune_priority,
            original_tokens,
            result_tokens,
            omitted_characters,
            omitted_lines,
            file_id,
            source_file_id,
            artifact_id,
        });
    }

    MessagePruneOutcome {
        message: Message::User { content: output },
        pruned,
    }
}

fn prune_tool_result_content(
    content: &[ToolResultContent],
    target_tokens: usize,
    policy: &ToolResultPolicy,
) -> (Vec<ToolResultContent>, usize, usize) {
    let text_blocks = content
        .iter()
        .filter(|block| {
            matches!(
                block,
                ToolResultContent::Text(_) | ToolResultContent::Json { .. }
            )
        })
        .count();
    if text_blocks == 0 {
        return (content.to_vec(), 0, 0);
    }
    let total_tokens = tool_result_text_tokens(content);
    if total_tokens <= target_tokens {
        return (content.to_vec(), 0, 0);
    }

    let mut remaining_budget = target_tokens.max(1);
    let mut remaining_tokens = total_tokens;
    let mut remaining_blocks = text_blocks;
    let mut output = Vec::with_capacity(content.len());
    let mut omitted_characters = 0usize;
    let mut omitted_lines = 0usize;
    for block in content {
        match block {
            ToolResultContent::Text(text) => {
                let block_tokens = tool_result_block_tokens(block);
                let share = block_share(
                    remaining_budget,
                    remaining_tokens,
                    block_tokens,
                    remaining_blocks.saturating_sub(1),
                );
                remaining_blocks -= 1;
                let pruned = prune_text_to_tokens(&text.text, share);
                let pruned_tokens = estimate_text_tokens(&pruned.text);
                remaining_budget = remaining_budget.saturating_sub(pruned_tokens);
                remaining_tokens = remaining_tokens.saturating_sub(block_tokens);
                if pruned.pruned {
                    omitted_characters =
                        omitted_characters.saturating_add(pruned.omitted_characters);
                    omitted_lines = omitted_lines.saturating_add(pruned.omitted_lines);
                    output.push(ToolResultContent::text(pruned.text));
                } else {
                    output.push(block.clone());
                }
            }
            ToolResultContent::Json { value } => {
                let block_tokens = tool_result_block_tokens(block);
                let share = block_share(
                    remaining_budget,
                    remaining_tokens,
                    block_tokens,
                    remaining_blocks.saturating_sub(1),
                );
                remaining_blocks -= 1;
                let (pruned, block_omitted_characters, block_omitted_lines) =
                    prune_json_value_to_tokens(value, policy, share);
                let pruned_tokens = estimate_json_tokens(&pruned);
                remaining_budget = remaining_budget.saturating_sub(pruned_tokens);
                remaining_tokens = remaining_tokens.saturating_sub(block_tokens);
                if pruned != *value {
                    omitted_characters =
                        omitted_characters.saturating_add(block_omitted_characters);
                    omitted_lines = omitted_lines.saturating_add(block_omitted_lines);
                    output.push(ToolResultContent::Json { value: pruned });
                } else {
                    output.push(block.clone());
                }
            }
            other => output.push(other.clone()),
        }
    }
    (output, omitted_characters, omitted_lines)
}

fn block_share(
    remaining_budget: usize,
    remaining_tokens: usize,
    block_tokens: usize,
    remaining_after: usize,
) -> usize {
    if block_tokens == 0 || remaining_tokens == 0 {
        return 0;
    }
    if remaining_after == 0 {
        return remaining_budget;
    }
    let proportional =
        ((remaining_budget as u128 * block_tokens as u128) / remaining_tokens as u128) as usize;
    let max_now = remaining_budget.saturating_sub(remaining_after);
    proportional.max(1).min(max_now)
}

fn tool_result_text_tokens(content: &[ToolResultContent]) -> usize {
    content
        .iter()
        .map(tool_result_block_tokens)
        .fold(0usize, usize::saturating_add)
}

fn tool_result_block_tokens(block: &ToolResultContent) -> usize {
    match block {
        ToolResultContent::Text(text) => estimate_text_tokens(&text.text),
        ToolResultContent::Json { value } => estimate_json_tokens(value),
        ToolResultContent::Image(_) => 0,
    }
}

fn extract_result_references(
    content: &[ToolResultContent],
) -> (Option<String>, Option<String>, Option<String>) {
    let mut file_id = None;
    let mut source_file_id = None;
    let mut artifact_id = None;
    for block in content {
        let ToolResultContent::Json {
            value: Value::Object(object),
        } = block
        else {
            continue;
        };
        for (key, slot) in [
            ("fileId", &mut file_id),
            ("sourceFileId", &mut source_file_id),
            ("artifactId", &mut artifact_id),
        ] {
            if slot.is_some() {
                continue;
            }
            if let Some(reference) = object
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| is_safe_artifact_reference(value))
            {
                *slot = Some(reference.to_owned());
            }
        }
    }
    (file_id, source_file_id, artifact_id)
}

enum PreparedOutput {
    Text(String),
    Json(Value),
}

impl PreparedOutput {
    fn serialize(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Json(value) => serde_json::to_string(&canonical_json_value(value))
                .unwrap_or_else(|_| "null".to_owned()),
        }
    }

    fn json_value(&self) -> Option<&Value> {
        match self {
            Self::Text(_) => None,
            Self::Json(value) => Some(value),
        }
    }

    fn into_tool_output(self) -> ToolOutput {
        match self {
            Self::Text(text) => ToolOutput::text(text),
            Self::Json(value) => ToolOutput::json(value),
        }
    }
}

enum PreparedBlock {
    Text(String),
    Json(Value),
}

impl PreparedBlock {
    fn into_value(self) -> Value {
        match self {
            Self::Text(text) => json!({"type": "text", "text": text}),
            Self::Json(value) => value,
        }
    }
}

fn prepare_output(output: ToolOutput, image_policy: ImagePolicy) -> (PreparedOutput, bool) {
    let blocks = output.into_content();
    if blocks.len() == 1 {
        match blocks.into_iter().next().expect("ToolOutput is non-empty") {
            ToolResultContent::Text(text) => {
                let (clean, image_omitted) = sanitize_text_image_data(&text.text);
                return (PreparedOutput::Text(clean), image_omitted);
            }
            ToolResultContent::Json { value } => {
                let (clean, image_omitted) = sanitize_json_value_with_flag(&value, image_policy);
                return (PreparedOutput::Json(clean), image_omitted);
            }
            ToolResultContent::Image(image) => {
                let reference = image_block_reference(&image, None, image_policy);
                let mut object = Map::new();
                object.insert("imageOmitted".to_owned(), Value::Bool(true));
                if image_policy == ImagePolicy::ReferenceOnly {
                    object.insert("imageRefs".to_owned(), Value::Array(vec![reference]));
                }
                return (
                    PreparedOutput::Json(Value::Object(sorted_object(object))),
                    true,
                );
            }
        }
    }

    let mut non_images = Vec::new();
    let mut images = Vec::new();
    let mut image_omitted = false;
    for block in blocks {
        match block {
            ToolResultContent::Text(text) => {
                let (clean, omitted) = sanitize_text_image_data(&text.text);
                image_omitted |= omitted;
                non_images.push(PreparedBlock::Text(clean));
            }
            ToolResultContent::Json { value } => {
                let (clean, omitted) = sanitize_json_value_with_flag(&value, image_policy);
                image_omitted |= omitted;
                non_images.push(PreparedBlock::Json(clean));
            }
            ToolResultContent::Image(image) => images.push(image),
        }
    }
    image_omitted |= !images.is_empty();

    if image_policy == ImagePolicy::Omit && !images.is_empty() {
        for block in &mut non_images {
            let PreparedBlock::Json(Value::Object(object)) = block else {
                continue;
            };
            let before = object.len();
            object.retain(|key, _| !is_image_reference_field(key));
            if object.len() != before {
                image_omitted = true;
                object.insert("imageOmitted".to_owned(), Value::Bool(true));
            }
        }
    }

    let metadata = non_images.iter().find_map(|block| match block {
        PreparedBlock::Json(Value::Object(object)) => Some(object.clone()),
        _ => None,
    });
    let image_refs = images
        .iter()
        .map(|image| image_block_reference(image, metadata.as_ref(), image_policy))
        .collect::<Vec<_>>();

    if non_images.len() == 1
        && !images.is_empty()
        && matches!(
            non_images.first(),
            Some(PreparedBlock::Json(Value::Object(_)))
        )
    {
        let PreparedBlock::Json(Value::Object(mut object)) = non_images.remove(0) else {
            unreachable!("checked JSON object above")
        };
        object.insert("imageOmitted".to_owned(), Value::Bool(true));
        if image_policy == ImagePolicy::ReferenceOnly && !image_refs.is_empty() {
            object.insert("imageRefs".to_owned(), Value::Array(image_refs));
        }
        return (
            PreparedOutput::Json(Value::Object(sorted_object(object))),
            image_omitted,
        );
    }

    let values = non_images
        .into_iter()
        .map(PreparedBlock::into_value)
        .collect::<Vec<_>>();
    let mut wrapper = Map::new();
    match values.len() {
        0 => {}
        1 => {
            wrapper.insert(
                "content".to_owned(),
                values.into_iter().next().expect("length checked"),
            );
        }
        _ => {
            wrapper.insert("blocks".to_owned(), Value::Array(values));
        }
    }
    if !images.is_empty() {
        wrapper.insert("imageOmitted".to_owned(), Value::Bool(true));
        if image_policy == ImagePolicy::ReferenceOnly && !image_refs.is_empty() {
            wrapper.insert("imageRefs".to_owned(), Value::Array(image_refs));
        }
    }
    (
        PreparedOutput::Json(Value::Object(sorted_object(wrapper))),
        image_omitted,
    )
}

fn sanitize_json_value_with_flag(value: &Value, image_policy: ImagePolicy) -> (Value, bool) {
    match value {
        Value::Object(object) => {
            let image_like = is_image_like_object(object);
            let mut clean = Map::new();
            let mut image_omitted = false;
            for (key, item) in object {
                if is_path_field(key) {
                    continue;
                }
                if image_policy == ImagePolicy::Omit && image_like && is_image_reference_field(key)
                {
                    image_omitted = true;
                    continue;
                }
                if is_reference_id_field(key)
                    && item
                        .as_str()
                        .is_some_and(|reference| !is_safe_artifact_reference(reference))
                {
                    continue;
                }
                if is_inline_binary_field(key) && !item.is_null() {
                    image_omitted = true;
                    continue;
                }
                let (clean_item, child_omitted) = sanitize_json_value_with_flag(item, image_policy);
                image_omitted |= child_omitted;
                clean.insert(key.clone(), clean_item);
            }
            if image_omitted {
                clean.insert("imageOmitted".to_owned(), Value::Bool(true));
                if image_policy == ImagePolicy::Omit && image_like {
                    clean.retain(|key, _| !is_image_reference_field(key));
                }
            }
            (Value::Object(sorted_object(clean)), image_omitted)
        }
        Value::Array(items) => {
            let mut image_omitted = false;
            let clean = items
                .iter()
                .map(|item| {
                    let (clean_item, child_omitted) =
                        sanitize_json_value_with_flag(item, image_policy);
                    image_omitted |= child_omitted;
                    clean_item
                })
                .collect();
            (Value::Array(clean), image_omitted)
        }
        Value::String(text) => {
            let (clean, image_omitted) = sanitize_text_image_data(text);
            (Value::String(clean), image_omitted)
        }
        other => (other.clone(), false),
    }
}

fn sanitize_text_image_data(text: &str) -> (String, bool) {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    let mut image_omitted = false;
    while let Some(index) = rest.find("data:image/") {
        output.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(comma) = tail.find(',') else {
            output.push_str(tail);
            return (output, image_omitted);
        };
        let payload_start = index + comma + 1;
        let payload = &rest[payload_start..];
        let payload_end = payload
            .char_indices()
            .find(|(_, character)| !is_data_uri_payload_character(*character))
            .map(|(position, _)| position)
            .unwrap_or(payload.len());
        output.push_str("[inline image data omitted]");
        image_omitted = true;
        rest = &rest[payload_start + payload_end..];
    }
    output.push_str(rest);
    (output, image_omitted)
}

fn image_block_reference(
    image: &Image,
    metadata: Option<&Map<String, Value>>,
    image_policy: ImagePolicy,
) -> Value {
    let mut reference = Map::new();
    reference.insert("type".to_owned(), Value::String("image".to_owned()));
    reference.insert("omitted".to_owned(), Value::Bool(true));
    reference.insert(
        "reason".to_owned(),
        Value::String(
            if image_policy == ImagePolicy::ReferenceOnly {
                "inline image data omitted from model context; artifact/fileId reference retained"
            } else {
                "inline image data omitted from model context"
            }
            .to_owned(),
        ),
    );
    if let Some(media_type) = image.media_type.as_ref().map(MimeType::to_mime_type) {
        reference.insert("mediaType".to_owned(), Value::String(media_type.to_owned()));
    } else if let Some(metadata) = metadata {
        for key in ["mediaType", "mimeType"] {
            if let Some(value) = metadata.get(key).filter(|value| value.is_string()) {
                reference.insert("mediaType".to_owned(), value.clone());
                break;
            }
        }
    }
    if image_policy == ImagePolicy::ReferenceOnly {
        if let Some(metadata) = metadata {
            for key in ["artifactId", "fileId"] {
                if let Some(value) = metadata
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|value| is_safe_artifact_reference(value))
                {
                    reference.insert(key.to_owned(), Value::String(value.to_owned()));
                }
            }
        }
        match &image.data {
            DocumentSourceKind::FileId(file_id) if is_safe_artifact_reference(file_id) => {
                reference
                    .entry("fileId".to_owned())
                    .or_insert_with(|| Value::String(file_id.clone()));
            }
            DocumentSourceKind::Url(url)
                if url.starts_with("http://") || url.starts_with("https://") =>
            {
                reference
                    .entry("url".to_owned())
                    .or_insert_with(|| Value::String(url.clone()));
            }
            _ => {}
        }
    }
    Value::Object(sorted_object(reference))
}

fn prune_json_value_to_tokens(
    value: &Value,
    policy: &ToolResultPolicy,
    target_tokens: usize,
) -> (Value, usize, usize) {
    let canonical = canonical_json_value(value);
    let full_text = serde_json::to_string(&canonical).unwrap_or_else(|_| "null".to_owned());
    let original_tokens = estimate_text_tokens(&full_text);
    if original_tokens <= target_tokens {
        return (value.clone(), 0, 0);
    }

    let total_chars = full_text.chars().count();
    let total_lines = count_lines(&full_text);
    let mut envelope = Map::new();
    if let Some(source) = value.as_object() {
        for key in ["fileId", "sourceFileId", "artifactId"] {
            if let Some(reference) = source
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| is_safe_artifact_reference(value))
            {
                envelope.insert(key.to_owned(), Value::String(reference.to_owned()));
            }
        }
        for field in ["status", "error", "errorText"] {
            if let Some(item) = source.get(field) {
                envelope.insert(field.to_owned(), item.clone());
            }
        }
        for field in policy.critical_fields {
            if RESERVED_ENVELOPE_FIELDS.contains(field)
                || is_path_field(field)
                || envelope.contains_key(*field)
            {
                continue;
            }
            if let Some(item) = source.get(*field) {
                let (clean, _) = sanitize_json_value_with_flag(item, policy.image_policy);
                envelope.insert((*field).to_owned(), clean);
            }
        }
    } else {
        envelope.insert(
            "valueType".to_owned(),
            Value::String(json_value_type(value).to_owned()),
        );
    }

    let has_file_id = envelope.get("fileId").and_then(Value::as_str).is_some();
    envelope.insert("truncated".to_owned(), Value::Bool(true));
    envelope.insert("pruned".to_owned(), Value::Bool(true));
    envelope.insert(
        "pruneReason".to_owned(),
        Value::String("context-budget".to_owned()),
    );
    envelope.insert("originalTokens".to_owned(), Value::from(original_tokens));
    envelope.insert("characterCount".to_owned(), Value::from(total_chars));
    envelope.insert("lineCount".to_owned(), Value::from(total_lines));
    envelope.insert("head".to_owned(), Value::String(String::new()));
    envelope.insert("tail".to_owned(), Value::String(String::new()));
    envelope.insert(
        "omitted".to_owned(),
        Value::String(pruned_omission_marker(
            total_chars,
            total_lines,
            has_file_id,
        )),
    );

    let token_limit = target_tokens.max(1);
    let skeleton_tokens = estimate_json_tokens(&Value::Object(envelope.clone()));
    let preview_budget = token_limit
        .saturating_sub(skeleton_tokens)
        .saturating_sub(8);
    let mut head_budget = preview_budget * 55 / 100;
    let mut tail_budget = preview_budget.saturating_sub(head_budget);

    for _ in 0..10 {
        let head = prefix_within_token_budget(&full_text, head_budget);
        let head_chars = head.chars().count();
        let mut tail = suffix_after_within_token_budget(&full_text, head_chars, tail_budget);
        let mut tail_chars = tail.chars().count();
        if head_chars + tail_chars >= total_chars && !tail.is_empty() {
            tail.clear();
            tail_chars = 0;
        }
        let omitted_characters = total_chars.saturating_sub(head_chars + tail_chars);
        let omitted_lines =
            total_lines.saturating_sub(count_lines(&head).saturating_add(count_lines(&tail)));
        let omitted = pruned_omission_marker(omitted_characters, omitted_lines, has_file_id);

        let mut candidate = envelope.clone();
        candidate.insert("head".to_owned(), Value::String(head));
        candidate.insert("tail".to_owned(), Value::String(tail));
        candidate.insert("omitted".to_owned(), Value::String(omitted));
        let candidate = Value::Object(candidate);
        let tokens = estimate_json_tokens(&candidate);
        if tokens <= token_limit || (head_budget == 0 && tail_budget == 0) {
            return (
                canonical_json_value(&candidate),
                omitted_characters,
                omitted_lines,
            );
        }

        let over = tokens.saturating_sub(token_limit);
        let current_budget = head_budget.saturating_add(tail_budget);
        let next_budget = current_budget.saturating_sub(over.max(4));
        if next_budget == current_budget {
            if head_budget > 0 {
                head_budget -= 1;
            } else {
                tail_budget = tail_budget.saturating_sub(1);
            }
        } else {
            head_budget = next_budget * 55 / 100;
            tail_budget = next_budget.saturating_sub(head_budget);
        }
    }

    let mut candidate = envelope;
    candidate.insert("head".to_owned(), Value::String(String::new()));
    candidate.insert("tail".to_owned(), Value::String(String::new()));
    (
        canonical_json_value(&Value::Object(candidate)),
        total_chars,
        total_lines,
    )
}

fn pruned_omission_marker(characters: usize, lines: usize, has_file_id: bool) -> String {
    if has_file_id {
        format!(
            "… [omitted {characters} characters / {lines} lines during context pruning; original result available via fileId] …"
        )
    } else {
        format!(
            "… [omitted {characters} characters / {lines} lines during context pruning; original result retained in conversation history] …"
        )
    }
}

fn json_value_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn build_truncated_envelope(
    source: Option<&Value>,
    policy: &ToolResultPolicy,
    file_id: Option<&str>,
    full_text: &str,
    full_tokens: usize,
) -> Value {
    let file_id = file_id.filter(|value| is_safe_artifact_reference(value));
    let total_chars = full_text.chars().count();
    let total_lines = count_lines(full_text);
    let mut envelope = Map::new();
    if let Some(source_object) = source.and_then(Value::as_object) {
        if file_id.is_some()
            && let Some(original_file_id) = source_object
                .get("fileId")
                .and_then(Value::as_str)
                .filter(|value| is_safe_artifact_reference(value))
        {
            envelope.insert(
                "sourceFileId".to_owned(),
                Value::String(original_file_id.to_owned()),
            );
        }
        for field in policy.critical_fields {
            if RESERVED_ENVELOPE_FIELDS.contains(field) {
                continue;
            }
            if let Some(value) = source_object.get(*field) {
                envelope.insert((*field).to_owned(), value.clone());
            }
        }
        if file_id.is_none()
            && policy.critical_fields.contains(&"fileId")
            && let Some(original_file_id) = source_object
                .get("fileId")
                .and_then(Value::as_str)
                .filter(|value| is_safe_artifact_reference(value))
        {
            envelope.insert(
                "fileId".to_owned(),
                Value::String(original_file_id.to_owned()),
            );
        }
    }

    envelope.insert("truncated".to_owned(), Value::Bool(true));
    envelope.insert("characterCount".to_owned(), Value::from(total_chars));
    envelope.insert("lineCount".to_owned(), Value::from(total_lines));
    envelope.insert("tokenEstimate".to_owned(), Value::from(full_tokens));
    if let Some(file_id) = file_id {
        envelope.insert("fileId".to_owned(), Value::String(file_id.to_owned()));
    }
    envelope.insert("head".to_owned(), Value::String(String::new()));
    envelope.insert("tail".to_owned(), Value::String(String::new()));
    envelope.insert("omitted".to_owned(), Value::String(String::new()));
    envelope.insert(
        "readHint".to_owned(),
        Value::String(match file_id {
            Some(file_id) => format!(
                "Call Read with fileId \"{file_id}\" and choose startLine, startColumn for long lines, maxLines, and maxChars to inspect the full result. Never pass a filesystem path."
            ),
            None => "The result exceeded this tool's inline budget and spill is disabled; repeat the call with narrower arguments if more detail is needed.".to_owned(),
        }),
    );

    let token_limit = policy.max_inline_tokens.max(1);
    let skeleton_tokens = estimate_json_tokens(&Value::Object(envelope.clone()));
    let available = token_limit.saturating_sub(skeleton_tokens);
    let preview_budget = available.saturating_sub(24);
    let mut head_budget = preview_budget * 55 / 100;
    let mut tail_budget = preview_budget.saturating_sub(head_budget);

    for _ in 0..8 {
        let head = prefix_within_token_budget(full_text, head_budget);
        let head_chars = head.chars().count();
        let mut tail = suffix_after_within_token_budget(full_text, head_chars, tail_budget);
        let mut tail_chars = tail.chars().count();
        if head_chars + tail_chars >= total_chars && !tail.is_empty() {
            tail.clear();
            tail_chars = 0;
        }
        let omitted_characters = total_chars.saturating_sub(head_chars + tail_chars);
        let omitted_lines =
            total_lines.saturating_sub(count_lines(&head).saturating_add(count_lines(&tail)));
        envelope.insert("head".to_owned(), Value::String(head));
        envelope.insert("tail".to_owned(), Value::String(tail));
        envelope.insert(
            "omitted".to_owned(),
            Value::String(envelope_omission_marker(
                omitted_characters,
                omitted_lines,
                file_id.is_some(),
            )),
        );

        let candidate = Value::Object(envelope.clone());
        let tokens = estimate_json_tokens(&candidate);
        if tokens <= token_limit || (head_budget == 0 && tail_budget == 0) {
            break;
        }
        let over = tokens.saturating_sub(token_limit);
        let current_budget = head_budget.saturating_add(tail_budget);
        let next_budget = current_budget.saturating_sub(over.max(4));
        if next_budget == current_budget {
            if head_budget > 0 {
                head_budget -= 1;
            } else if tail_budget > 0 {
                tail_budget = tail_budget.saturating_sub(1);
            }
        } else {
            head_budget = next_budget * 55 / 100;
            tail_budget = next_budget.saturating_sub(head_budget);
        }
        if head_budget == 0 && tail_budget == 0 {
            continue;
        }
    }

    canonical_json_value(&Value::Object(envelope))
}

fn envelope_omission_marker(characters: usize, lines: usize, spilled: bool) -> String {
    if spilled {
        format!(
            "… [omitted {characters} characters / {lines} lines; full result available via fileId] …"
        )
    } else {
        format!("… [omitted {characters} characters / {lines} lines; spill disabled] …")
    }
}

fn omission_marker(characters: usize, lines: usize) -> String {
    format!("\n\n[... {characters} characters / {lines} lines omitted ...]\n\n")
}

fn prefix_within_token_budget(text: &str, budget: usize) -> String {
    if budget == 0 || text.is_empty() {
        return String::new();
    }
    let total_chars = text.chars().count();
    let mut low = 0usize;
    let mut high = total_chars;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let end = byte_index_at_char(text, middle);
        if estimate_text_tokens(&text[..end]) <= budget {
            low = middle;
        } else {
            high = middle.saturating_sub(1);
        }
    }
    text[..byte_index_at_char(text, low)].to_owned()
}

fn suffix_after_within_token_budget(text: &str, prefix_chars: usize, budget: usize) -> String {
    if budget == 0 || text.is_empty() {
        return String::new();
    }
    let total_chars = text.chars().count();
    if prefix_chars >= total_chars {
        return String::new();
    }
    let available_chars = total_chars - prefix_chars;
    let mut low = 0usize;
    let mut high = available_chars;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let start = byte_index_at_char(text, total_chars - middle);
        if estimate_text_tokens(&text[start..]) <= budget {
            low = middle;
        } else {
            high = middle.saturating_sub(1);
        }
    }
    let start = byte_index_at_char(text, total_chars - low);
    text[start..].to_owned()
}

fn byte_index_at_char(text: &str, char_index: usize) -> usize {
    if char_index == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn count_lines(text: &str) -> usize {
    text.lines().count()
}

fn is_cjk_character(character: char) -> bool {
    matches!(
        character as u32,
        0x2E80..=0x2FFF
            | 0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FA1F
    )
}

fn canonical_json_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut entries = object.iter().collect::<Vec<_>>();
            entries.sort_unstable_by_key(|(left, _)| *left);
            let mut sorted = Map::new();
            for (key, item) in entries {
                sorted.insert(key.clone(), canonical_json_value(item));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical_json_value).collect()),
        other => other.clone(),
    }
}

fn sorted_object(object: Map<String, Value>) -> Map<String, Value> {
    let mut entries = object.into_iter().collect::<Vec<_>>();
    entries.sort_unstable_by_key(|(left, _)| left.clone());
    entries.into_iter().collect()
}

fn normalized_field_key(key: &str) -> String {
    key.chars()
        .filter(|character| !matches!(character, '_' | '-' | ' '))
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn is_path_field(key: &str) -> bool {
    PATH_FIELDS
        .iter()
        .any(|field| key.eq_ignore_ascii_case(field))
        || {
            let normalized = normalized_field_key(key);
            normalized == "path"
                || normalized.ends_with("path")
                || normalized == "markdownfile"
                || normalized == "dir"
                || normalized == "directory"
                || normalized.ends_with("directory")
        }
}

fn is_reference_id_field(key: &str) -> bool {
    matches!(
        normalized_field_key(key).as_str(),
        "fileid" | "artifactid" | "sourcefileid"
    )
}

fn is_image_reference_field(key: &str) -> bool {
    matches!(
        normalized_field_key(key).as_str(),
        "fileid" | "artifactid" | "filename" | "imagerefs" | "sourcefileid"
    )
}

fn is_safe_artifact_reference(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.len() > 512
        || trimmed.starts_with('~')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !(lower.starts_with("file:")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%2e%2e"))
}

fn is_inline_binary_field(key: &str) -> bool {
    INLINE_BINARY_FIELDS
        .iter()
        .any(|field| key.eq_ignore_ascii_case(field))
        || key.to_ascii_lowercase().contains("base64")
}

fn is_image_like_object(object: &Map<String, Value>) -> bool {
    object
        .get("mediaType")
        .or_else(|| object.get("mimeType"))
        .and_then(Value::as_str)
        .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("image/"))
        || object
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case("image"))
}

fn is_data_uri_payload_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '+' | '/' | '=' | '-' | '_' | '%')
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::message::{
        AssistantContent, AssistantMessage, ImageDetail, ImageMediaType, ToolCall, ToolFunction,
        ToolName, UserContent,
    };

    fn tool_result_message(id: &str, tool_name: &str, value: Value) -> Message {
        let name = ToolName::new(tool_name).expect("tool name");
        let call = ToolCall::from_wire(id, ToolFunction::new(name, json!({})));
        Message::tool_results(vec![call.result(vec![ToolResultContent::json(value)])])
    }

    fn first_json_result(message: &Message) -> &Value {
        let Message::User { content } = message else {
            panic!("expected user tool result message");
        };
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("expected tool result");
        };
        let ToolResultContent::Json { value } = &result.content[0] else {
            panic!("expected JSON tool result");
        };
        value
    }

    fn big_search_output(repeat: usize) -> Value {
        json!({
            "query": "single cell atlas",
            "count": repeat,
            "pageCount": 12,
            "figureLocations": [{"figureNumber": "1", "pageIndex": 2, "pageNumber": 3}],
            "cacheHit": false,
            "matches": (0..repeat)
                .map(|index| json!({
                    "pageIndex": index % 12,
                    "pageNumber": (index % 12) + 1,
                    "quote": format!("match-{index}-{}", "evidence ".repeat(20)),
                    "score": 0.9,
                }))
                .collect::<Vec<_>>(),
        })
    }

    #[tokio::test]
    async fn policy_registry_covers_existing_tools_and_annotation_crud_never_spills() {
        let policies = known_tool_policies(4_000);
        assert_eq!(policies.len(), 19);
        for expected in [
            "read_page",
            "search_paper",
            "read_paper_sections",
            "analyze_paper_attachments",
            "get_figure",
            "locate_region",
            "request_snapshot",
            "search",
            "Read",
        ] {
            let (_, policy) = policies
                .iter()
                .find(|(name, _)| *name == expected)
                .expect("required tool policy");
            assert!(policy.spill_enabled, "{expected} should spill");
        }
        let figure = policy_for_tool("get_figure", 4_000);
        assert_eq!(figure.image_policy, ImagePolicy::ReferenceOnly);
        assert!(figure.critical_fields.contains(&"artifactId"));

        for annotation_tool in [
            "highlight_passage",
            "list_annotations",
            "update_annotation",
            "delete_annotation",
        ] {
            let policy = policy_for_tool(annotation_tool, 4_000);
            assert!(!policy.spill_enabled, "{annotation_tool} should not spill");
            assert_eq!(policy.prune_priority, PrunePriority::Never);
        }
    }

    #[test]
    fn token_estimator_is_cjk_friendly() {
        assert_eq!(estimate_text_tokens(""), 0);
        assert_eq!(estimate_text_tokens("12345678"), 2);
        assert_eq!(estimate_text_tokens("你好"), 2);
        assert_eq!(estimate_text_tokens("你好世界"), 4);
        assert!(estimate_text_tokens(&"证".repeat(40)) >= 40);
    }

    #[tokio::test]
    async fn spills_over_inline_budget_and_returns_full_readable_artifact() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-spill");
        let value = big_search_output(18);

        let governed = governor
            .govern_json("search_paper", value.clone(), 256)
            .await
            .expect("governed result");
        assert!(governed.truncated);
        assert!(governed.original_tokens > 256);
        let spill = governed.spill.as_ref().expect("spill metadata");
        assert_eq!(spill.file_id.len(), 40);
        let envelope = governed.output.as_json().expect("envelope JSON");
        assert_eq!(envelope["truncated"], true);
        assert_eq!(envelope["fileId"], spill.file_id);
        assert_eq!(envelope["query"], "single cell atlas");
        assert_eq!(envelope["count"], 18);
        assert_eq!(envelope["pageCount"], 12);
        assert_eq!(envelope["figureLocations"][0]["figureNumber"], "1");
        assert_eq!(envelope["characterCount"], spill.character_count);
        assert_eq!(envelope["lineCount"], spill.line_count);
        assert_eq!(envelope["tokenEstimate"], spill.token_estimate);
        let head = envelope["head"].as_str().expect("head");
        let tail = envelope["tail"].as_str().expect("tail");
        assert!(!head.is_empty());
        assert!(!tail.is_empty());
        let omitted = envelope["omitted"].as_str().expect("omitted");
        assert!(omitted.contains("omitted"));
        let read_hint = envelope["readHint"].as_str().expect("readHint");
        assert!(read_hint.contains("Call Read"));
        assert!(read_hint.contains(&spill.file_id));
        assert!(read_hint.contains("Never pass a filesystem path"));
        assert!(estimate_json_tokens(envelope) <= 256);

        let serialized = serde_json::to_string(envelope).expect("serialize envelope");
        assert!(!serialized.contains(&root.path().to_string_lossy().to_string()));
        assert!(!serialized.contains("filePath"));
        assert!(!serialized.contains("file_path"));

        let spill_text = artifacts
            .read_text("conv-spill", &spill.file_id, 1, 1, 10_000, 1_000_000)
            .await
            .expect("read spill");
        assert!(!spill_text.truncated);
        assert!(spill_text.content.contains("match-17-evidence"));
        assert_eq!(spill_text.character_count, spill.character_count);
        assert_eq!(spill_text.line_count, spill.line_count);
    }

    #[tokio::test]
    async fn threshold_fits_without_spill_and_paths_are_removed() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-small");
        let value = json!({
            "query": "ok",
            "count": 1,
            "path": "/tmp/private/paper.txt",
            "filePath": "/tmp/private/paper.txt",
            "nested": {"file_path": "/tmp/private/paper.txt", "value": "kept"},
        });

        let governed = governor
            .govern_json("search_paper", value, 512)
            .await
            .expect("governed result");
        assert!(!governed.truncated);
        assert!(governed.spill.is_none());
        let output = governed.output.as_json().expect("output JSON");
        assert_eq!(output["nested"]["value"], "kept");
        assert!(output.get("path").is_none());
        assert!(output.get("filePath").is_none());
        assert!(output["nested"].get("file_path").is_none());
    }

    #[tokio::test]
    async fn spill_preserves_original_read_file_id_as_source_file_id() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-read");
        let original_file_id = "0123456789abcdef0123456789abcdef01234567";
        let value = json!({
            "status": "ok",
            "fileId": original_file_id,
            "startLine": 1,
            "endLine": 1,
            "content": "论文原文 ".repeat(500),
        });

        let governed = governor
            .govern_json("Read", value, 256)
            .await
            .expect("governed Read result");
        let spill = governed.spill.as_ref().expect("spill");
        let envelope = governed.output.as_json().expect("envelope");
        assert_eq!(envelope["fileId"], spill.file_id);
        assert_ne!(envelope["fileId"], original_file_id);
        assert_eq!(envelope["sourceFileId"], original_file_id);
        assert_eq!(envelope["startLine"], 1);
        assert!(estimate_json_tokens(envelope) <= 256);
    }

    #[tokio::test]
    async fn cjk_spill_head_tail_respect_utf8_boundaries() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-cjk");
        let text = "春眠不觉晓，处处闻啼鸟。夜来风雨声，花落知多少。".repeat(120);

        let governed = governor
            .govern_output("search_paper", ToolOutput::text(text), 128)
            .await
            .expect("governed CJK output");
        assert!(governed.truncated);
        let envelope = governed.output.as_json().expect("envelope");
        let head = envelope["head"].as_str().expect("head");
        let tail = envelope["tail"].as_str().expect("tail");
        assert!(!head.is_empty());
        assert!(!tail.is_empty());
        assert!(!head.contains('\u{FFFD}'));
        assert!(!tail.contains('\u{FFFD}'));
        assert!(head.starts_with('春'));
        assert!(tail.ends_with('。'));
        assert!(estimate_json_tokens(envelope) <= 128);
    }

    #[test]
    fn prune_text_obeys_boundary_and_emits_omission_marker() {
        let text = "a".repeat(100);
        let exact = prune_text_to_tokens(&text, 25);
        assert!(!exact.pruned);
        assert_eq!(exact.text, text);
        assert_eq!(exact.result_tokens, 25);

        let pruned = prune_text_to_tokens(&text, 24);
        assert!(pruned.pruned);
        assert!(pruned.result_tokens <= 24);
        assert!(pruned.text.contains("lines omitted"));
        assert!(pruned.text.starts_with('a'));
        assert!(pruned.text.ends_with('a'));
        assert!(pruned.omitted_characters > 0);

        let cjk = "山川异域风月同天".repeat(100);
        let pruned_cjk = prune_text_to_tokens(&cjk, 40);
        assert!(pruned_cjk.pruned);
        assert!(pruned_cjk.result_tokens <= 40);
        assert!(pruned_cjk.text.contains("omitted"));
        assert!(!pruned_cjk.text.contains('\u{FFFD}'));
        assert!(pruned_cjk.omitted_characters > 0);
    }

    #[test]
    fn prune_preserves_tool_call_and_result_pairing() {
        let name = ToolName::new("read_page").expect("tool name");
        let call = ToolCall::from_wire(
            "call-prune",
            ToolFunction::new(name, json!({"pageIndex": 0})),
        );
        let call_id = call.id.clone();
        let assistant =
            Message::Assistant(AssistantMessage::new(vec![AssistantContent::ToolCall(
                call.clone(),
            )]));
        let result = call.result(vec![ToolResultContent::json(json!({
            "pageIndex": 0,
            "markdown": "long page text ".repeat(200),
        }))]);
        let user = Message::tool_results(vec![result]);
        let messages = vec![assistant.clone(), user];

        let pruned = prune_older_tool_results(&messages, 32, 0);
        assert_eq!(pruned.len(), 2);
        assert_eq!(pruned[0], assistant);
        rig::conversation::pairing::validate(&pruned).expect("valid paired history");
        let Message::User { content } = &pruned[1] else {
            panic!("tool result must remain a user message");
        };
        assert_eq!(content.len(), 1);
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("tool result must remain in place");
        };
        assert_eq!(result.call, call_id);
        assert_eq!(result.name.to_string(), "read_page");
        let serialized = serde_json::to_string(&pruned[1]).expect("serialize pruned result");
        assert!(serialized.contains("omitted"));
        assert!(!serialized.contains(&"long page text ".repeat(200)));
    }

    #[test]
    fn prune_respects_keep_recent_and_never_priority() {
        let annotations = ToolName::new("list_annotations").expect("tool name");
        let annotation_call =
            ToolCall::from_wire("call-annotation", ToolFunction::new(annotations, json!({})));
        let annotation_message =
            Message::tool_results(vec![annotation_call.result(vec![ToolResultContent::json(
                json!({
                    "count": 1,
                    "annotations": [{"note": "very long annotation ".repeat(100)}],
                }),
            )])]);
        let unchanged = prune_older_tool_results(std::slice::from_ref(&annotation_message), 16, 0);
        assert_eq!(unchanged[0], annotation_message);

        let Message::User { content } = &annotation_message else {
            panic!("user tool result");
        };
        let outcome = prune_tool_result_message(&annotation_message, 16);
        assert_eq!(outcome.pruned_tool_results, 1);
        assert_ne!(outcome.message, annotation_message);
        assert_eq!(content.len(), 1);
    }

    #[test]
    fn strips_inline_base64_images_and_keeps_artifact_reference() {
        let metadata = json!({
            "status": "found",
            "pageIndex": 6,
            "pageNumber": 7,
            "artifactId": "abc123",
            "fileName": "abc123.png",
            "mediaType": "image/png",
        });
        let image = Image {
            data: DocumentSourceKind::base64("QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo="),
            media_type: Some(ImageMediaType::PNG),
            detail: Some(ImageDetail::Auto),
            native: None,
        };
        let output = ToolOutput::content(vec![
            ToolResultContent::json(metadata),
            ToolResultContent::Image(image),
        ])
        .expect("tool output");

        let sanitized = sanitize_tool_output(output, ImagePolicy::ReferenceOnly);
        let value = sanitized.as_json().expect("sanitized JSON");
        assert_eq!(value["artifactId"], "abc123");
        assert_eq!(value["imageOmitted"], true);
        assert_eq!(value["imageRefs"][0]["artifactId"], "abc123");
        assert_eq!(value["imageRefs"][0]["mediaType"], "image/png");
        let serialized = serde_json::to_string(value).expect("serialize");
        assert!(!serialized.contains("QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo="));
        assert!(!serialized.contains("\"data\""));
        assert!(!serialized.contains("base64"));
    }

    #[test]
    fn strips_nested_json_and_text_data_uri_payloads() {
        let value = json!({
            "image": {
                "type": "image",
                "mediaType": "image/png",
                "artifactId": "kept",
                "data": "QUJDRA==",
                "note": "prefix data:image/png;base64,QUJDRA== suffix",
            },
            "text": "before data:image/jpeg;base64,QUJDREVG after",
        });
        let clean = sanitize_json_value(&value, ImagePolicy::ReferenceOnly);
        let serialized = serde_json::to_string(&clean).expect("serialize");
        assert_eq!(clean["image"]["artifactId"], "kept");
        assert_eq!(clean["image"]["imageOmitted"], true);
        assert!(!serialized.contains("QUJDRA=="));
        assert!(!serialized.contains("QUJDREVG"));
        assert!(serialized.contains("[inline image data omitted]"));
    }

    #[test]
    fn omit_image_policy_removes_inline_data_and_artifact_references() {
        let metadata = json!({
            "status": "found",
            "artifactId": "abc123",
            "fileId": "def456",
            "fileName": "def456.png",
            "mediaType": "image/png",
        });
        let image = Image {
            data: DocumentSourceKind::base64("QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo="),
            media_type: Some(ImageMediaType::PNG),
            detail: Some(ImageDetail::Auto),
            native: None,
        };
        let output = ToolOutput::content(vec![
            ToolResultContent::json(metadata),
            ToolResultContent::Image(image),
        ])
        .expect("tool output");

        let sanitized = sanitize_tool_output(output, ImagePolicy::Omit);
        let value = sanitized.as_json().expect("sanitized JSON");
        assert_eq!(value["imageOmitted"], true);
        assert!(value.get("artifactId").is_none());
        assert!(value.get("fileId").is_none());
        assert!(value.get("fileName").is_none());
        assert!(value.get("imageRefs").is_none());
        let serialized = serde_json::to_string(value).expect("serialize");
        assert!(!serialized.contains("QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo="));

        let reference_only = json!({
            "type": "image",
            "mediaType": "image/png",
            "artifactId": "abc123",
            "fileId": "def456",
            "fileName": "def456.png",
        });
        let omitted = sanitize_json_value(&reference_only, ImagePolicy::Omit);
        assert_eq!(omitted["imageOmitted"], true);
        assert!(omitted.get("artifactId").is_none());
        assert!(omitted.get("fileId").is_none());
        assert!(omitted.get("fileName").is_none());
    }

    #[test]
    fn removes_path_like_fields_and_unsafe_file_references() {
        let value = json!({
            "fileId": "/tmp/private/paper.txt",
            "artifactId": "..\\secret.png",
            "filePath": "/tmp/private/paper.txt",
            "markdownFile": "markdown/page-0001.md",
            "nested": {
                "fileId": "safe-file-123",
                "outputPath": "/tmp/private/out.txt",
                "file_path": "C:\\private\\paper.txt",
            },
        });

        let clean = sanitize_json_value(&value, ImagePolicy::ReferenceOnly);
        assert!(clean.get("fileId").is_none());
        assert!(clean.get("artifactId").is_none());
        assert!(clean.get("filePath").is_none());
        assert!(clean.get("markdownFile").is_none());
        assert_eq!(clean["nested"]["fileId"], "safe-file-123");
        assert!(clean["nested"].get("outputPath").is_none());
        assert!(clean["nested"].get("file_path").is_none());
        let serialized = serde_json::to_string(&clean).expect("serialize");
        assert!(!serialized.contains("/tmp/private"));
        assert!(!serialized.contains("markdown/page-0001.md"));
        assert!(!serialized.contains("secret.png"));
    }

    #[tokio::test]
    async fn spilled_path_like_file_id_is_not_preserved_as_source_file_id() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-path-id");
        let value = json!({
            "status": "ok",
            "fileId": "/tmp/private/paper.txt",
            "content": "论文原文 ".repeat(500),
        });

        let governed = governor
            .govern_json("Read", value, 128)
            .await
            .expect("governed Read result");
        let envelope = governed.output.as_json().expect("envelope");
        assert_eq!(envelope["fileId"].as_str().expect("spill id").len(), 40);
        assert!(envelope.get("sourceFileId").is_none());
        let serialized = serde_json::to_string(envelope).expect("serialize");
        assert!(!serialized.contains("/tmp/private"));
    }

    #[tokio::test]
    async fn deterministic_serialization_produces_stable_spill_ids() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-deterministic");
        let value = big_search_output(18);

        let first = governor
            .govern_json("search_paper", value.clone(), 256)
            .await
            .expect("first governed result");
        let second = governor
            .govern_json("search_paper", value.clone(), 256)
            .await
            .expect("second governed result");
        assert_eq!(first.file_id(), second.file_id());

        let spill = artifacts
            .read_text(
                "conv-deterministic",
                first.file_id().expect("spill id"),
                1,
                1,
                10_000,
                1_000_000,
            )
            .await
            .expect("read spill");
        assert_eq!(spill.content, canonical_json_value(&value).to_string());
    }

    #[tokio::test]
    async fn non_spilling_annotation_output_stays_bounded_without_file_id() {
        let root = tempfile::tempdir().expect("tempdir");
        let artifacts = ArtifactStore::new(root.path().join("artifacts"));
        let governor = ToolResultGovernor::new(&artifacts, "conv-annotation");
        let value = json!({
            "status": "updated",
            "annotationId": "ann-1",
            "note": "very long annotation ".repeat(500),
        });

        let governed = governor
            .govern_json("update_annotation", value, 1_200)
            .await
            .expect("governed annotation result");
        assert!(governed.truncated);
        assert!(governed.spill.is_none());
        let envelope = governed.output.as_json().expect("envelope");
        assert_eq!(envelope["status"], "updated");
        assert_eq!(envelope["annotationId"], "ann-1");
        assert!(envelope.get("fileId").is_none());
        assert!(
            envelope["readHint"]
                .as_str()
                .expect("read hint")
                .contains("spill is disabled")
        );
        assert!(estimate_json_tokens(envelope) <= 1_200);
    }

    #[test]
    fn prune_priority_orders_first_normal_last_and_never() {
        let file_id = "a".repeat(40);
        let messages = vec![
            Arc::new(tool_result_message(
                "call-first",
                "search_paper",
                json!({
                    "query": "alpha graph",
                    "count": 1,
                    "pageCount": 3,
                    "figureLocations": [{"pageIndex": 1, "pageNumber": 2}],
                    "fileId": file_id,
                    "content": "oversized first result ".repeat(500),
                }),
            )),
            Arc::new(tool_result_message(
                "call-normal",
                "locate_region",
                json!({
                    "pageIndex": 0,
                    "pageNumber": 1,
                    "count": 2,
                    "content": "oversized normal result ".repeat(500),
                }),
            )),
            Arc::new(tool_result_message(
                "call-last",
                "read_page",
                json!({
                    "pageIndex": 0,
                    "pageNumber": 1,
                    "pageCount": 3,
                    "fileId": file_id,
                    "content": "oversized last result ".repeat(500),
                }),
            )),
            Arc::new(tool_result_message(
                "call-never",
                "list_annotations",
                json!({
                    "count": 1,
                    "annotations": ["kept annotation ".repeat(500)],
                }),
            )),
        ];

        let outcome = prune_older_tool_results_with_report_arc(&messages, 800, 0);
        assert_eq!(outcome.messages.len(), 4);
        assert_eq!(
            outcome
                .pruned
                .iter()
                .map(|item| item.priority)
                .collect::<Vec<_>>(),
            vec![
                PrunePriority::First,
                PrunePriority::Normal,
                PrunePriority::Last
            ]
        );
        for item in &outcome.pruned {
            assert!(item.result_tokens < item.original_tokens);
            assert!(
                item.result_tokens <= item.priority.target_tokens(800).expect("prunable priority"),
                "{:?} retained {} tokens",
                item.priority,
                item.result_tokens
            );
        }
        assert!(Arc::ptr_eq(&outcome.messages[3], &messages[3]));

        let first = first_json_result(outcome.messages[0].as_ref());
        assert_eq!(first["query"], "alpha graph");
        assert_eq!(first["fileId"], file_id);
        assert_eq!(first["truncated"], true);
        assert_eq!(first["pruned"], true);
        assert!(
            first["omitted"]
                .as_str()
                .expect("omitted")
                .contains("omitted")
        );

        let never = first_json_result(outcome.messages[3].as_ref());
        assert!(never.get("truncated").is_none());
        assert!(never.get("pruned").is_none());
    }

    #[test]
    fn prune_preserves_json_envelope_references_and_critical_fields() {
        let file_id = "b".repeat(40);
        let source_file_id = "c".repeat(40);
        let message = Arc::new(tool_result_message(
            "call-read",
            "Read",
            json!({
                "status": "ok",
                "fileId": file_id,
                "sourceFileId": source_file_id,
                "startLine": 1,
                "endLine": 900,
                "returnedLineCount": 900,
                "content": "line of paper text ".repeat(2_000),
            }),
        ));

        let outcome = prune_older_tool_results_with_report_arc(&[message], 200, 0);
        let item = outcome.pruned.first().expect("pruned result");
        assert_eq!(item.file_id.as_deref(), Some(file_id.as_str()));
        assert_eq!(
            item.source_file_id.as_deref(),
            Some(source_file_id.as_str())
        );

        let value = first_json_result(outcome.messages[0].as_ref());
        assert_eq!(value["status"], "ok");
        assert_eq!(value["fileId"], file_id);
        assert_eq!(value["sourceFileId"], source_file_id);
        assert_eq!(value["startLine"], 1);
        assert_eq!(value["endLine"], 900);
        assert_eq!(value["truncated"], true);
        assert_eq!(value["pruned"], true);
        assert_eq!(value["pruneReason"], "context-budget");
        assert!(
            value["omitted"]
                .as_str()
                .expect("omitted")
                .contains("omitted")
        );
        let serialized = serde_json::to_string(value).expect("serialize pruned JSON");
        assert!(serde_json::from_str::<Value>(&serialized).is_ok());
    }

    #[test]
    fn prune_non_object_json_becomes_a_valid_stable_envelope() {
        let message = Arc::new(tool_result_message(
            "call-array",
            "search",
            json!(
                (0..200)
                    .map(|index| json!({"index": index, "text": "large search row".repeat(20)}))
                    .collect::<Vec<_>>()
            ),
        ));

        let outcome = prune_older_tool_results_with_report_arc(&[message], 400, 0);
        let value = first_json_result(outcome.messages[0].as_ref());
        assert_eq!(value["valueType"], "array");
        assert_eq!(value["truncated"], true);
        assert_eq!(value["pruned"], true);
        assert!(
            value["omitted"]
                .as_str()
                .expect("omitted")
                .contains("omitted")
        );
        let serialized = serde_json::to_string(value).expect("serialize pruned JSON");
        assert!(serde_json::from_str::<Value>(&serialized).is_ok());
    }
}
