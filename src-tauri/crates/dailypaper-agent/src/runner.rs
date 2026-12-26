use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use dailypaper_ai::{
    AgentAiEvent, AgentReasoningLevel, AiErrorCategory, AiProviderConfig, run_agent_stream,
};
use rig::{completion::Message, tool::DynamicTool};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{
    conversation::AgentStoredMessage,
    error::AgentError,
    protocol::AgentStreamChunk,
    util::{unique_id, utc_now_rfc3339},
};

const MAX_AGENT_TURNS: usize = 12;
const AGENT_RUN_TIMEOUT_SECONDS: u64 = 300;

pub struct RunOutput {
    pub message: Option<AgentStoredMessage>,
    pub usage: Value,
    pub finish_reason: String,
    pub final_text: String,
    pub error: Option<AgentError>,
}

#[derive(Default)]
struct PartAccumulator {
    parts: Vec<Value>,
    text_indexes: HashMap<String, usize>,
    tool_indexes: HashMap<String, usize>,
}

impl PartAccumulator {
    fn append_text_delta(&mut self, id: &str, kind: &str, delta: &str) -> usize {
        if let Some(index) = self.text_indexes.get(id).copied() {
            if let Some(part) = self.parts.get_mut(index) {
                let mut combined = part
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                combined.push_str(delta);
                part["text"] = Value::String(combined);
            }
            return index;
        }
        let index = self.parts.len();
        self.parts.push(json!({
            "type": kind,
            "id": id,
            "text": delta,
            "state": "streaming",
        }));
        self.text_indexes.insert(id.to_owned(), index);
        index
    }

    fn ensure_text_part(&mut self, id: &str, kind: &str) -> usize {
        if let Some(index) = self.text_indexes.get(id).copied() {
            return index;
        }
        let index = self.parts.len();
        self.parts.push(json!({
            "type": kind,
            "id": id,
            "text": "",
            "state": "streaming",
        }));
        self.text_indexes.insert(id.to_owned(), index);
        index
    }

    fn finish_text_part(&mut self, id: &str) {
        if let Some(index) = self.text_indexes.get(id).copied()
            && let Some(part) = self.parts.get_mut(index)
        {
            part["state"] = Value::String("done".to_owned());
        }
    }

    fn tool_input_start(&mut self, tool_call_id: &str, tool_name: &str) {
        if self.tool_indexes.contains_key(tool_call_id) {
            return;
        }
        let index = self.parts.len();
        self.parts.push(json!({
            "type": "dynamic-tool",
            "toolName": tool_name,
            "toolCallId": tool_call_id,
            "state": "input-streaming",
        }));
        self.tool_indexes.insert(tool_call_id.to_owned(), index);
    }

    fn tool_input_available(&mut self, tool_call_id: &str, tool_name: &str, input: Value) {
        let index = if let Some(index) = self.tool_indexes.get(tool_call_id).copied() {
            index
        } else {
            self.tool_input_start(tool_call_id, tool_name);
            *self
                .tool_indexes
                .get(tool_call_id)
                .expect("tool index inserted")
        };
        self.parts[index] = json!({
            "type": "dynamic-tool",
            "toolName": tool_name,
            "toolCallId": tool_call_id,
            "state": "input-available",
            "input": input,
        });
    }

    fn tool_output_available(&mut self, tool_call_id: &str, tool_name: &str, output: Value) {
        let index = if let Some(index) = self.tool_indexes.get(tool_call_id).copied() {
            index
        } else {
            self.tool_input_start(tool_call_id, tool_name);
            *self
                .tool_indexes
                .get(tool_call_id)
                .expect("tool index inserted")
        };
        let input = self.parts[index].get("input").cloned();
        let mut part = json!({
            "type": "dynamic-tool",
            "toolName": tool_name,
            "toolCallId": tool_call_id,
            "state": "output-available",
            "output": output,
        });
        if let Some(input) = input {
            part["input"] = input;
        }
        self.parts[index] = part;
    }

    fn tool_output_error(&mut self, tool_call_id: &str, tool_name: &str, error_text: &str) {
        let index = if let Some(index) = self.tool_indexes.get(tool_call_id).copied() {
            index
        } else {
            self.tool_input_start(tool_call_id, tool_name);
            *self
                .tool_indexes
                .get(tool_call_id)
                .expect("tool index inserted")
        };
        let input = self.parts[index].get("input").cloned();
        let mut part = json!({
            "type": "dynamic-tool",
            "toolName": tool_name,
            "toolCallId": tool_call_id,
            "state": "output-error",
            "errorText": error_text,
        });
        if let Some(input) = input {
            part["input"] = input;
        }
        self.parts[index] = part;
    }

    fn upsert_source_document(&mut self, chunk: &AgentStreamChunk) {
        let AgentStreamChunk::SourceDocument {
            source_id,
            media_type,
            title,
            page_index,
            url,
        } = chunk
        else {
            return;
        };
        let mut part = json!({
            "type": "source-document",
            "sourceId": source_id,
        });
        if let Some(media_type) = media_type {
            part["mediaType"] = Value::String(media_type.clone());
        }
        if let Some(title) = title {
            part["title"] = Value::String(title.clone());
        }
        if let Some(page_index) = page_index {
            part["pageIndex"] = json!(page_index);
        }
        if let Some(url) = url {
            part["url"] = Value::String(url.clone());
        }
        if let Some(index) = self.parts.iter().rposition(|item| {
            item.get("type").and_then(Value::as_str) == Some("source-document")
                && item.get("sourceId").and_then(Value::as_str) == Some(source_id.as_str())
        }) {
            self.parts[index] = part;
        } else {
            self.parts.push(part);
        }
    }

    fn apply_ai_event(&mut self, event: &AgentAiEvent) -> Option<AgentStreamChunk> {
        match event {
            AgentAiEvent::StepStart => {
                if self
                    .parts
                    .last()
                    .and_then(|part| part.get("type"))
                    .and_then(Value::as_str)
                    != Some("step-start")
                {
                    self.parts.push(json!({"type": "step-start"}));
                }
                Some(AgentStreamChunk::StepStart)
            }
            AgentAiEvent::TextStart { id } => {
                self.ensure_text_part(id, "text");
                Some(AgentStreamChunk::TextStart { id: id.clone() })
            }
            AgentAiEvent::TextDelta { id, delta } => {
                self.append_text_delta(id, "text", delta);
                Some(AgentStreamChunk::TextDelta {
                    id: id.clone(),
                    delta: delta.clone(),
                })
            }
            AgentAiEvent::TextEnd { id } => {
                self.finish_text_part(id);
                Some(AgentStreamChunk::TextEnd { id: id.clone() })
            }
            AgentAiEvent::ReasoningStart { id } => {
                self.ensure_text_part(id, "reasoning");
                Some(AgentStreamChunk::ReasoningStart { id: id.clone() })
            }
            AgentAiEvent::ReasoningDelta { id, delta } => {
                self.append_text_delta(id, "reasoning", delta);
                Some(AgentStreamChunk::ReasoningDelta {
                    id: id.clone(),
                    delta: delta.clone(),
                })
            }
            AgentAiEvent::ReasoningEnd { id } => {
                self.finish_text_part(id);
                Some(AgentStreamChunk::ReasoningEnd { id: id.clone() })
            }
            AgentAiEvent::ToolInputStart {
                tool_call_id,
                tool_name,
            } => {
                self.tool_input_start(tool_call_id, tool_name);
                Some(AgentStreamChunk::ToolInputStart {
                    tool_call_id: tool_call_id.clone(),
                    tool_name: tool_name.clone(),
                })
            }
            AgentAiEvent::ToolInputDelta {
                tool_call_id,
                delta,
            } => Some(AgentStreamChunk::ToolInputDelta {
                tool_call_id: tool_call_id.clone(),
                delta: delta.clone(),
            }),
            AgentAiEvent::ToolInputAvailable {
                tool_call_id,
                tool_name,
                input,
            } => {
                self.tool_input_available(tool_call_id, tool_name, input.clone());
                Some(AgentStreamChunk::ToolInputAvailable {
                    tool_call_id: tool_call_id.clone(),
                    tool_name: tool_name.clone(),
                    input: input.clone(),
                })
            }
            AgentAiEvent::ToolOutputAvailable {
                tool_call_id,
                tool_name,
                output,
            } => {
                self.tool_output_available(tool_call_id, tool_name, output.clone());
                Some(AgentStreamChunk::ToolOutputAvailable {
                    tool_call_id: tool_call_id.clone(),
                    tool_name: tool_name.clone(),
                    output: output.clone(),
                })
            }
            AgentAiEvent::ToolOutputError {
                tool_call_id,
                tool_name,
                error_text,
            } => {
                self.tool_output_error(tool_call_id, tool_name, error_text);
                Some(AgentStreamChunk::ToolOutputError {
                    tool_call_id: tool_call_id.clone(),
                    tool_name: tool_name.clone(),
                    error_text: error_text.clone(),
                })
            }
        }
    }

    fn finalize(&mut self, reason: &str) {
        for part in &mut self.parts {
            let kind = part.get("type").and_then(Value::as_str).unwrap_or_default();
            match kind {
                "text" | "reasoning" => {
                    part["state"] = Value::String("done".to_owned());
                }
                "dynamic-tool" => {
                    let state = part
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if state == "input-streaming" || state == "input-available" {
                        part["state"] = Value::String("output-error".to_owned());
                        part["errorText"] = Value::String(format!("执行中止：{reason}"));
                    }
                }
                _ => {}
            }
        }
    }

    fn text(&self) -> String {
        self.parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

pub struct RunEventSink {
    accumulator: Arc<Mutex<PartAccumulator>>,
    emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync>,
}

impl RunEventSink {
    pub fn new(emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync>) -> Self {
        Self {
            accumulator: Arc::new(Mutex::new(PartAccumulator::default())),
            emit,
        }
    }

    pub fn emitter(&self) -> Arc<dyn Fn(AgentStreamChunk) + Send + Sync> {
        let accumulator = Arc::clone(&self.accumulator);
        let emit = Arc::clone(&self.emit);
        Arc::new(move |chunk: AgentStreamChunk| {
            if matches!(chunk, AgentStreamChunk::SourceDocument { .. }) {
                let mut accumulator = accumulator
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                accumulator.upsert_source_document(&chunk);
            }
            emit(chunk);
        })
    }

    fn on_ai_event(&self, event: AgentAiEvent) {
        let chunk = {
            let mut accumulator = self
                .accumulator
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            accumulator.apply_ai_event(&event)
        };
        if let Some(chunk) = chunk {
            (self.emit)(chunk);
        }
    }

    pub fn abort_reason(error: &AgentError) -> &'static str {
        match error {
            AgentError::Ai(error) if error.category == AiErrorCategory::Cancelled => "cancelled",
            AgentError::Cancelled(_) => "cancelled",
            _ => "error",
        }
    }

    pub fn finish(&self, run_id: &str, finish_reason: &str, usage: Value) -> RunOutput {
        let mut accumulator = self
            .accumulator
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        accumulator.finalize(finish_reason);
        let final_text = accumulator.text();
        let parts = std::mem::take(&mut accumulator.parts);
        drop(accumulator);
        let message = if parts.is_empty() {
            None
        } else {
            Some(AgentStoredMessage {
                id: unique_id("assistant"),
                role: "assistant".to_owned(),
                parts,
                metadata: Some(json!({
                    "runId": run_id,
                    "finishReason": finish_reason,
                    "usage": usage,
                })),
                created_at: Some(utc_now_rfc3339()),
            })
        };
        RunOutput {
            message,
            usage,
            finish_reason: finish_reason.to_owned(),
            final_text,
            error: None,
        }
    }

    pub fn finish_with_error(&self, run_id: &str, error: AgentError) -> RunOutput {
        let finish_reason = Self::abort_reason(&error).to_owned();
        let mut output = self.finish(run_id, &finish_reason, json!({}));
        output.error = Some(error);
        output
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_agent_run(
    config: &AiProviderConfig,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
    run_id: &str,
    sink: Arc<RunEventSink>,
    cancel: watch::Receiver<bool>,
) -> RunOutput {
    let event_sink = Arc::clone(&sink);
    let on_event = move |event: AgentAiEvent| event_sink.on_ai_event(event);
    let result = run_agent_stream(
        config,
        preamble,
        history,
        prompt,
        tools,
        reasoning,
        MAX_AGENT_TURNS,
        Some(Duration::from_secs(AGENT_RUN_TIMEOUT_SECONDS)),
        cancel,
        &on_event,
    )
    .await;
    match result {
        Ok(result) => {
            let mut output = sink.finish(run_id, "stop", result.usage);
            if !result.final_text.trim().is_empty() && output.final_text.trim().is_empty() {
                output.final_text = result.final_text;
            }
            output
        }
        Err(error) => sink.finish_with_error(run_id, AgentError::Ai(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dailypaper_ai::AiError;

    fn text_event(id: &str, delta: &str) -> AgentAiEvent {
        AgentAiEvent::TextDelta {
            id: id.to_owned(),
            delta: delta.to_owned(),
        }
    }

    #[test]
    fn accumulates_text_and_reasoning_parts_until_finalize() {
        let mut accumulator = PartAccumulator::default();
        accumulator.apply_ai_event(&AgentAiEvent::StepStart);
        accumulator.apply_ai_event(&AgentAiEvent::TextStart {
            id: "text-0".to_owned(),
        });
        accumulator.apply_ai_event(&text_event("text-0", "Hello "));
        accumulator.apply_ai_event(&text_event("text-0", "world"));
        accumulator.apply_ai_event(&AgentAiEvent::TextEnd {
            id: "text-0".to_owned(),
        });
        accumulator.apply_ai_event(&AgentAiEvent::ReasoningStart {
            id: "reasoning-0".to_owned(),
        });
        accumulator.apply_ai_event(&AgentAiEvent::ReasoningDelta {
            id: "reasoning-0".to_owned(),
            delta: "thinking".to_owned(),
        });
        accumulator.apply_ai_event(&AgentAiEvent::ReasoningEnd {
            id: "reasoning-0".to_owned(),
        });

        assert_eq!(accumulator.text(), "Hello world");
        let text_part = accumulator
            .parts
            .iter()
            .find(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .expect("text part");
        assert_eq!(text_part["state"], "done");
        let reasoning_part = accumulator
            .parts
            .iter()
            .find(|part| part.get("type").and_then(Value::as_str) == Some("reasoning"))
            .expect("reasoning part");
        assert_eq!(reasoning_part["state"], "done");
        assert_eq!(reasoning_part["text"], "thinking");
    }

    #[test]
    fn tool_parts_transition_through_input_and_output_states() {
        let mut accumulator = PartAccumulator::default();
        accumulator.apply_ai_event(&AgentAiEvent::ToolInputStart {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
        });
        let started = accumulator
            .parts
            .iter()
            .find(|part| part.get("toolCallId").and_then(Value::as_str) == Some("call-1"))
            .expect("started tool part");
        assert_eq!(started["state"], "input-streaming");

        accumulator.apply_ai_event(&AgentAiEvent::ToolInputAvailable {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
            input: json!({"pageIndex": 2}),
        });
        let available = accumulator
            .parts
            .iter()
            .find(|part| part.get("toolCallId").and_then(Value::as_str) == Some("call-1"))
            .expect("available tool part");
        assert_eq!(available["state"], "input-available");
        assert_eq!(available["input"]["pageIndex"], 2);

        accumulator.apply_ai_event(&AgentAiEvent::ToolOutputAvailable {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
            output: json!({"pageIndex": 2, "markdown": "text"}),
        });
        let completed = accumulator
            .parts
            .iter()
            .find(|part| part.get("toolCallId").and_then(Value::as_str) == Some("call-1"))
            .expect("completed tool part");
        assert_eq!(completed["state"], "output-available");
        assert_eq!(completed["input"]["pageIndex"], 2);
        assert_eq!(completed["output"]["markdown"], "text");
    }

    #[test]
    fn finalize_marks_unfinished_tools_as_aborted_errors() {
        let mut accumulator = PartAccumulator::default();
        accumulator.apply_ai_event(&AgentAiEvent::ToolInputStart {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
        });
        accumulator.apply_ai_event(&AgentAiEvent::ToolInputAvailable {
            tool_call_id: "call-2".to_owned(),
            tool_name: "search_paper".to_owned(),
            input: json!({"query": "x"}),
        });
        accumulator.apply_ai_event(&AgentAiEvent::ToolOutputAvailable {
            tool_call_id: "call-3".to_owned(),
            tool_name: "get_references".to_owned(),
            output: json!({"count": 0}),
        });
        accumulator.finalize("cancelled");

        let states = accumulator
            .parts
            .iter()
            .filter_map(|part| {
                let id = part.get("toolCallId").and_then(Value::as_str)?;
                let state = part.get("state").and_then(Value::as_str)?;
                Some((id, state))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            states,
            vec![
                ("call-1", "output-error"),
                ("call-2", "output-error"),
                ("call-3", "output-available"),
            ]
        );
        assert!(
            accumulator
                .parts
                .iter()
                .filter(|part| part.get("state").and_then(Value::as_str) == Some("output-error"))
                .all(|part| part["errorText"] == "执行中止：cancelled")
        );
    }

    #[test]
    fn source_documents_are_upserted_by_source_id() {
        let mut accumulator = PartAccumulator::default();
        accumulator.upsert_source_document(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p0".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Paper".to_owned()),
            page_index: Some(0),
            url: None,
        });
        accumulator.upsert_source_document(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p1".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Paper".to_owned()),
            page_index: Some(1),
            url: None,
        });
        accumulator.upsert_source_document(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p0".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Updated".to_owned()),
            page_index: Some(0),
            url: Some("https://example.org/paper".to_owned()),
        });
        let sources = accumulator
            .parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("source-document"))
            .collect::<Vec<_>>();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0]["title"], "Updated");
        assert_eq!(sources[0]["url"], "https://example.org/paper");
        assert_eq!(sources[1]["pageIndex"], 1);
    }

    #[test]
    fn run_event_sink_finishes_with_message_metadata_and_abort_reason() {
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let sink_chunks = Arc::clone(&chunks);
        let sink = RunEventSink::new(Arc::new(move |chunk| {
            sink_chunks.lock().unwrap().push(chunk);
        }));
        sink.on_ai_event(AgentAiEvent::TextStart {
            id: "text-0".to_owned(),
        });
        sink.on_ai_event(text_event("text-0", "final answer"));
        let output = sink.finish("run-1", "stop", json!({"totalTokens": 3}));
        let message = output.message.expect("assistant message");
        assert_eq!(message.role, "assistant");
        assert_eq!(output.final_text, "final answer");
        assert_eq!(message.metadata.as_ref().unwrap()["runId"], "run-1");
        assert_eq!(message.metadata.as_ref().unwrap()["finishReason"], "stop");
        assert_eq!(chunks.lock().unwrap().len(), 2);

        assert_eq!(
            RunEventSink::abort_reason(&AgentError::Ai(AiError::new(
                AiErrorCategory::Cancelled,
                "cancelled",
            ))),
            "cancelled"
        );
        assert_eq!(
            RunEventSink::abort_reason(&AgentError::Ai(AiError::new(
                AiErrorCategory::Connection,
                "timeout",
            ))),
            "error"
        );
    }
}
