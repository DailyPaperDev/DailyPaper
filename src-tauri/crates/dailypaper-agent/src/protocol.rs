use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    context::ContextStatus,
    conversation::{AgentCompaction, AgentStoredMessage},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgentReasoningLevel {
    Off,
    #[default]
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl AgentRect {
    pub fn to_bounds(self) -> [f64; 4] {
        [
            self.x.min(self.x + self.width),
            self.y.min(self.y + self.height),
            self.x.max(self.x + self.width),
            self.y.max(self.y + self.height),
        ]
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentPageSize {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentContextSnapshot {
    #[serde(default)]
    pub page_index: Option<usize>,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub rect: Option<AgentRect>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunContext {
    #[serde(default)]
    pub paper_id: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub page_index: Option<usize>,
    #[serde(default)]
    pub page_size: Option<AgentPageSize>,
    #[serde(default)]
    pub rotation: Option<i32>,
    #[serde(default)]
    pub viewport: Option<AgentRect>,
    #[serde(default)]
    pub selection: Option<Value>,
    #[serde(default)]
    pub focus: Option<Value>,
    #[serde(default)]
    pub snapshot: Option<AgentContextSnapshot>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunRequest {
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub message: Option<AgentStoredMessage>,
    #[serde(default)]
    pub messages: Vec<AgentStoredMessage>,
    #[serde(default)]
    pub reasoning: AgentReasoningLevel,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub context: AgentRunContext,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSnapshotSubmission {
    pub request_id: String,
    pub page_index: usize,
    #[serde(default = "default_media_type")]
    pub media_type: String,
    pub data: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub rect: Option<AgentRect>,
    #[serde(default)]
    pub reason: Option<String>,
}

fn default_media_type() -> String {
    "image/png".to_owned()
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AgentStreamChunk {
    RunStart {
        run_id: String,
        conversation_id: String,
    },
    ContextStatus {
        status: ContextStatus,
    },
    CompactionStart {
        conversation_id: String,
        mode: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        up_to_index: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        token_before: Option<u64>,
    },
    CompactionEnd {
        conversation_id: String,
        compaction: AgentCompaction,
    },
    StepStart,
    TextStart {
        id: String,
    },
    TextDelta {
        id: String,
        delta: String,
    },
    TextEnd {
        id: String,
    },
    ReasoningStart {
        id: String,
    },
    ReasoningDelta {
        id: String,
        delta: String,
    },
    ReasoningEnd {
        id: String,
    },
    ToolInputStart {
        tool_call_id: String,
        tool_name: String,
    },
    ToolInputDelta {
        tool_call_id: String,
        delta: String,
    },
    ToolInputAvailable {
        tool_call_id: String,
        tool_name: String,
        input: Value,
    },
    ToolOutputAvailable {
        tool_call_id: String,
        tool_name: String,
        output: Value,
    },
    ToolOutputError {
        tool_call_id: String,
        tool_name: String,
        error_text: String,
    },
    SourceDocument {
        source_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        media_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        page_index: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rect: Option<AgentRect>,
        #[serde(skip_serializing_if = "Option::is_none")]
        quote: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
    },
    SnapshotRequest {
        request_id: String,
        page_index: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        rect: Option<AgentRect>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Finish {
        #[serde(skip_serializing_if = "Option::is_none")]
        message_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        finish_reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        usage: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        created_at: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        step_count: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_call_count: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        follow_up_questions: Option<Vec<String>>,
    },
    Error {
        error_text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        category: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        usage: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        created_at: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        step_count: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_call_count: Option<usize>,
    },
}

impl AgentStreamChunk {
    pub fn event_name(&self) -> &'static str {
        match self {
            Self::RunStart { .. } => "run-start",
            Self::ContextStatus { .. } => "context-status",
            Self::CompactionStart { .. } => "compaction-start",
            Self::CompactionEnd { .. } => "compaction-end",
            Self::StepStart => "step-start",
            Self::TextStart { .. } => "text-start",
            Self::TextDelta { .. } => "text-delta",
            Self::TextEnd { .. } => "text-end",
            Self::ReasoningStart { .. } => "reasoning-start",
            Self::ReasoningDelta { .. } => "reasoning-delta",
            Self::ReasoningEnd { .. } => "reasoning-end",
            Self::ToolInputStart { .. } => "tool-input-start",
            Self::ToolInputDelta { .. } => "tool-input-delta",
            Self::ToolInputAvailable { .. } => "tool-input-available",
            Self::ToolOutputAvailable { .. } => "tool-output-available",
            Self::ToolOutputError { .. } => "tool-output-error",
            Self::SourceDocument { .. } => "source-document",
            Self::SnapshotRequest { .. } => "snapshot-request",
            Self::Finish { .. } => "finish",
            Self::Error { .. } => "error",
        }
    }
}

pub const AGENT_FOLLOW_UP_QUESTIONS_READY_EVENT: &str = "agent-follow-up-questions-ready";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentFollowUpQuestionsReadyEvent {
    pub conversation_id: String,
    pub message_id: String,
    pub questions: Vec<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::AgentRunRequest;

    #[test]
    fn run_request_provider_id_is_optional_and_camel_case() {
        let legacy: AgentRunRequest =
            serde_json::from_value(json!({"model": "legacy-model"})).expect("legacy request");
        assert!(legacy.provider_id.is_none());
        assert_eq!(legacy.model.as_deref(), Some("legacy-model"));

        let selected: AgentRunRequest = serde_json::from_value(json!({
            "providerId": "prov-secondary",
            "model": "selected-model",
        }))
        .expect("selected provider request");
        assert_eq!(selected.provider_id.as_deref(), Some("prov-secondary"));
        assert_eq!(selected.model.as_deref(), Some("selected-model"));

        let serialized = serde_json::to_value(&selected).expect("serialize request");
        assert_eq!(serialized["providerId"], "prov-secondary");
    }
}
