//! Local-first PDF reading agent: pre-parsed PDF context, streaming model
//! tools, JSONL conversation persistence, snapshots and pending annotations.

mod artifacts;
mod compact;
mod conversation;
mod error;
mod pdf_context;
mod prompt;
mod protocol;
mod runner;
mod search;
mod service;
mod tools;
mod util;

pub use conversation::{
    AgentCompaction, AgentConversationDetail, AgentConversationMeta, AgentConversationSummary,
    AgentConversationWindow, AgentStoredMessage,
};
pub use error::AgentError;
pub use pdf_context::{IndexedPdf, paper_references, resolve_active_pdf};
pub use protocol::{
    AgentContextSnapshot, AgentPageSize, AgentReasoningLevel, AgentRect, AgentRunContext,
    AgentRunRequest, AgentSnapshotSubmission, AgentStreamChunk,
};
pub use search::{
    LiteratureSearch, LiteratureSearchItem, LiteratureSearchRequest, LiteratureSearchResponse,
    LiteratureSearchSource,
};
pub use service::AgentService;
pub use tools::SnapshotHub;
