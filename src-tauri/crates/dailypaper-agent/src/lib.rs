//! Local-first PDF reading agent: pre-parsed PDF context, streaming model
//! tools, JSONL conversation persistence, snapshots and pending annotations.

mod artifacts;
mod compact;
mod context;
mod conversation;
mod error;
mod followups;
mod pdf_context;
mod prompt;
mod protocol;
mod run_ledger;
mod runner;
mod search;
mod sections;
mod service;
mod tools;
mod util;

pub use context::{
    BudgetPolicy, ContextCheckpointSummary, ContextLayer, ContextLayerKind, ContextLayerUsage,
    ContextManager, ContextProjectionInput, ContextStatus, ContextView, MEMORY_CONTEXT_HEADER,
    MEMORY_RECALL_MAX_ITEMS, MemoryContextBlock, PINNED_STATE_TOKEN_BUDGET, UsageAnchor,
    build_memory_context, estimate_json_tokens, estimate_message_text_tokens,
    estimate_message_tokens, estimate_text_tokens, estimate_tool_definition_tokens,
    estimate_tool_definitions_tokens, project_context,
};
pub use conversation::{
    AgentCompaction, AgentConversationDetail, AgentConversationMeta, AgentConversationSummary,
    AgentConversationUserMessage, AgentConversationWindow, AgentStoredMessage,
    conversation_user_messages,
};
pub use error::AgentError;
pub use pdf_context::{IndexedPdf, paper_references, resolve_active_pdf};
pub use protocol::{
    AGENT_FOLLOW_UP_QUESTIONS_READY_EVENT, AgentContextSnapshot, AgentFollowUpQuestionsReadyEvent,
    AgentPageSize, AgentReasoningLevel, AgentRect, AgentRunContext, AgentRunRequest,
    AgentSnapshotSubmission, AgentStreamChunk,
};
pub use search::{
    LiteratureSearch, LiteratureSearchItem, LiteratureSearchRequest, LiteratureSearchResponse,
    LiteratureSearchSource,
};
pub use sections::{
    PaperSection, detect_paper_sections, find_paper_section, section_for_page, section_full_text,
    slice_section_text,
};
pub use service::{
    AgentCompactionOutcome, AgentCompactionResult, AgentPostTurnListener, AgentService,
};
pub use tools::SnapshotHub;
