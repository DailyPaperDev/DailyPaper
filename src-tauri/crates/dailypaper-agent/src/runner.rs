use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use dailypaper_ai::{
    AiError, AiErrorCategory, AiProviderConfig, completion_model, map_provider_error,
};
use futures::StreamExt;
use rig::{
    Agent, AgentBuilder,
    agent::{CompletionCall, MultiTurnStreamItem},
    completion::{
        CacheRetention, Effort, GenerationOptions, Message, OnUnsupported, PromptError, Reasoning,
    },
    message::{AssistantContent, MimeType, ToolCall, ToolResultContent},
    operation::Completion,
    streaming::{Item, PartKind, StreamEvent},
    tool::{DynamicTool, ToolContext},
};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{
    conversation::AgentStoredMessage,
    error::AgentError,
    protocol::{AgentReasoningLevel, AgentStreamChunk},
    util::{sha1_hex, unique_id, utc_now_rfc3339},
};

const UNLIMITED_AGENT_TURNS: usize = usize::MAX;
const AGENT_RUN_TIMEOUT_SECONDS: u64 = 300;
const MAX_CACHED_AGENTS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunTelemetry {
    pub step_count: usize,
    pub tool_call_count: usize,
}

pub struct RunOutput {
    pub message: Option<AgentStoredMessage>,
    pub usage: Value,
    pub finish_reason: String,
    pub final_text: String,
    pub error: Option<AgentError>,
    pub step_count: usize,
    pub tool_call_count: usize,
}

struct RunResult {
    final_text: String,
    usage: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AgentCacheKey {
    provider_type: String,
    base_url: String,
    model: String,
    api_key_hash: String,
}

impl AgentCacheKey {
    fn from_config(config: &AiProviderConfig) -> Self {
        Self {
            provider_type: config.provider_type.as_str().to_owned(),
            base_url: config.base_url.trim().trim_end_matches('/').to_owned(),
            model: config.model.trim().to_owned(),
            api_key_hash: sha1_hex(config.api_key.as_bytes()),
        }
    }
}

#[derive(Default)]
struct AgentCacheState {
    entries: HashMap<AgentCacheKey, Agent>,
    order: VecDeque<AgentCacheKey>,
}

pub struct AgentCache {
    tools: Vec<DynamicTool>,
    state: Mutex<AgentCacheState>,
}

impl AgentCache {
    pub fn new(tools: Vec<DynamicTool>) -> Self {
        Self {
            tools,
            state: Mutex::new(AgentCacheState::default()),
        }
    }

    pub fn agent_for(&self, config: &AiProviderConfig) -> Result<Agent, AiError> {
        config.validate()?;
        let key = AgentCacheKey::from_config(config);
        if let Some(agent) = self.take_cached(&key) {
            return Ok(agent);
        }
        let model = completion_model(config)?;
        let agent = build_agent(model, self.tools.clone());
        Ok(self.insert(key, agent))
    }

    fn take_cached(&self, key: &AgentCacheKey) -> Option<Agent> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let agent = state.entries.get(key).cloned()?;
        if let Some(index) = state.order.iter().position(|item| item == key) {
            state.order.remove(index);
        }
        state.order.push_back(key.clone());
        Some(agent)
    }

    fn insert(&self, key: AgentCacheKey, agent: Agent) -> Agent {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(existing) = state.entries.get(&key) {
            return existing.clone();
        }
        while state.entries.len() >= MAX_CACHED_AGENTS {
            let Some(oldest) = state.order.pop_front() else {
                break;
            };
            state.entries.remove(&oldest);
        }
        state.order.push_back(key.clone());
        state.entries.insert(key, agent.clone());
        agent
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .entries
            .len()
    }
}

#[derive(Default)]
struct SharedRunTelemetry {
    inner: Mutex<RunTelemetry>,
}

impl SharedRunTelemetry {
    fn record_step(&self, step_count: usize) {
        let mut telemetry = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        telemetry.step_count = telemetry.step_count.max(step_count);
    }

    fn record_tool_call(&self) {
        let mut telemetry = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        telemetry.tool_call_count = telemetry.tool_call_count.saturating_add(1);
    }

    fn snapshot(&self) -> RunTelemetry {
        *self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl AgentReasoningLevel {
    fn to_generation_options(self, cache_key: Option<&str>) -> GenerationOptions {
        let reasoning = match self {
            Self::Off => Reasoning::Off,
            Self::Low => Reasoning::Effort(Effort::Low),
            Self::Medium => Reasoning::Effort(Effort::Medium),
            Self::High => Reasoning::Effort(Effort::High),
        };
        let mut options = GenerationOptions::default()
            .reasoning(reasoning)
            .cache(CacheRetention::Short)
            .on_unsupported(OnUnsupported::Ignore);
        if let Some(key) = cache_key.filter(|key| !key.trim().is_empty()) {
            options = options.cache_key(key.to_owned());
        }
        options
    }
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
            rect,
            quote,
            kind,
        } = chunk
        else {
            return;
        };
        let existing_index = self.parts.iter().rposition(|item| {
            item.get("type").and_then(Value::as_str) == Some("source-document")
                && item.get("sourceId").and_then(Value::as_str) == Some(source_id.as_str())
        });
        let mut part = json!({
            "type": "source-document",
            "sourceId": source_id,
        });
        if let Some(existing) = existing_index.and_then(|index| self.parts.get(index)) {
            for key in [
                "mediaType",
                "title",
                "pageIndex",
                "url",
                "rect",
                "quote",
                "kind",
            ] {
                if let Some(value) = existing.get(key) {
                    part[key] = value.clone();
                }
            }
        }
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
        if let Some(rect) = rect {
            part["rect"] = json!(rect);
        }
        if let Some(quote) = quote {
            part["quote"] = Value::String(quote.clone());
        }
        if let Some(kind) = kind {
            part["kind"] = Value::String(kind.clone());
        }
        if let Some(index) = existing_index {
            self.parts[index] = part;
        } else {
            self.parts.push(part);
        }
    }

    fn apply_chunk(&mut self, chunk: &AgentStreamChunk) {
        match chunk {
            AgentStreamChunk::StepStart => {
                if self
                    .parts
                    .last()
                    .and_then(|part| part.get("type"))
                    .and_then(Value::as_str)
                    != Some("step-start")
                {
                    self.parts.push(json!({"type": "step-start"}));
                }
            }
            AgentStreamChunk::TextStart { id } => {
                self.ensure_text_part(id, "text");
            }
            AgentStreamChunk::TextDelta { id, delta } => {
                self.append_text_delta(id, "text", delta);
            }
            AgentStreamChunk::TextEnd { id } => {
                self.finish_text_part(id);
            }
            AgentStreamChunk::ReasoningStart { id } => {
                self.ensure_text_part(id, "reasoning");
            }
            AgentStreamChunk::ReasoningDelta { id, delta } => {
                self.append_text_delta(id, "reasoning", delta);
            }
            AgentStreamChunk::ReasoningEnd { id } => {
                self.finish_text_part(id);
            }
            AgentStreamChunk::ToolInputStart {
                tool_call_id,
                tool_name,
            } => {
                self.tool_input_start(tool_call_id, tool_name);
            }
            AgentStreamChunk::ToolInputDelta { .. } => {}
            AgentStreamChunk::ToolInputAvailable {
                tool_call_id,
                tool_name,
                input,
            } => {
                self.tool_input_available(tool_call_id, tool_name, input.clone());
            }
            AgentStreamChunk::ToolOutputAvailable {
                tool_call_id,
                tool_name,
                output,
            } => {
                self.tool_output_available(tool_call_id, tool_name, output.clone());
            }
            AgentStreamChunk::ToolOutputError {
                tool_call_id,
                tool_name,
                error_text,
            } => {
                self.tool_output_error(tool_call_id, tool_name, error_text);
            }
            AgentStreamChunk::SourceDocument { .. } => {
                self.upsert_source_document(chunk);
            }
            AgentStreamChunk::RunStart { .. }
            | AgentStreamChunk::SnapshotRequest { .. }
            | AgentStreamChunk::Finish { .. }
            | AgentStreamChunk::Error { .. } => {}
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
        Arc::new(move |chunk| record_and_emit(&accumulator, &emit, chunk))
    }

    fn emit_chunk(&self, chunk: AgentStreamChunk) {
        record_and_emit(&self.accumulator, &self.emit, chunk);
    }

    pub fn abort_reason(error: &AgentError) -> &'static str {
        match error {
            AgentError::Ai(error) if error.category == AiErrorCategory::Cancelled => "cancelled",
            AgentError::Cancelled(_) => "cancelled",
            _ => "error",
        }
    }

    pub fn finish(
        &self,
        run_id: &str,
        finish_reason: &str,
        usage: Value,
        telemetry: RunTelemetry,
    ) -> RunOutput {
        let usage = normalize_usage(usage);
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
                    "stepCount": telemetry.step_count,
                    "toolCallCount": telemetry.tool_call_count,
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
            step_count: telemetry.step_count,
            tool_call_count: telemetry.tool_call_count,
        }
    }

    pub fn finish_with_error(
        &self,
        run_id: &str,
        error: AgentError,
        telemetry: RunTelemetry,
    ) -> RunOutput {
        let finish_reason = Self::abort_reason(&error).to_owned();
        let mut output = self.finish(run_id, &finish_reason, json!({}), telemetry);
        output.error = Some(error);
        output
    }
}

fn record_and_emit(
    accumulator: &Arc<Mutex<PartAccumulator>>,
    emit: &Arc<dyn Fn(AgentStreamChunk) + Send + Sync>,
    chunk: AgentStreamChunk,
) {
    {
        let mut accumulator = accumulator
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        accumulator.apply_chunk(&chunk);
    }
    emit(chunk);
}

fn normalize_usage(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };
    let mut normalized = serde_json::Map::new();
    for (key, mut value) in map {
        let target = match key.as_str() {
            "input_tokens" => "inputTokens",
            "output_tokens" => "outputTokens",
            "total_tokens" => "totalTokens",
            "cached_input_tokens" | "cache_read_tokens" => "cachedInputTokens",
            "cache_creation_input_tokens" | "cache_write_tokens" => "cacheCreationInputTokens",
            "tool_use_prompt_tokens" => "toolUsePromptTokens",
            "reasoning_tokens" => "reasoningTokens",
            "cost" => {
                value = normalize_usage_cost(value);
                "cost"
            }
            other => other,
        };
        normalized.insert(target.to_owned(), value);
    }
    if !normalized.contains_key("totalTokens")
        && let (Some(input), Some(output)) = (
            normalized.get("inputTokens").and_then(Value::as_u64),
            normalized.get("outputTokens").and_then(Value::as_u64),
        )
        && let Some(total) = input.checked_add(output)
    {
        normalized.insert("totalTokens".to_owned(), json!(total));
    }
    Value::Object(normalized)
}

fn normalize_usage_cost(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };
    let mut normalized = serde_json::Map::new();
    for (key, value) in map {
        let target = match key.as_str() {
            "cache_read" => "cacheRead",
            "cache_write" => "cacheWrite",
            other => other,
        };
        normalized.insert(target.to_owned(), value);
    }
    Value::Object(normalized)
}

fn build_agent(model: impl Into<rig::DynModel<Completion>>, tools: Vec<DynamicTool>) -> Agent {
    AgentBuilder::new(model)
        .name("dailypaper-reading-agent")
        .dynamic_tools(tools)
        .build()
}

fn cancelled_error() -> AiError {
    AiError::new(AiErrorCategory::Cancelled, "已取消生成")
}

fn map_prompt_error(error: &PromptError) -> AiError {
    match error {
        PromptError::Provider(error) => map_provider_error(error, "论文阅读 Agent"),
        PromptError::Cancelled { .. } => cancelled_error(),
        PromptError::MaxTurns { max_turns, .. } => AiError::new(
            AiErrorCategory::Input,
            format!("Agent 已达到最大步数限制（{max_turns} 步）"),
        ),
        other => AiError::new(
            AiErrorCategory::Unknown,
            format!("论文阅读 Agent 执行失败：{}", other),
        ),
    }
}

fn tool_output_value(content: &[ToolResultContent]) -> Value {
    let mut values = Vec::new();
    for item in content {
        match item {
            ToolResultContent::Json { value } => values.push(value.clone()),
            ToolResultContent::Text(text) => values.push(Value::String(text.text.clone())),
            ToolResultContent::Image(image) => values.push(json!({
                "type": "image",
                "mediaType": image.media_type.as_ref().map(MimeType::to_mime_type),
            })),
        }
    }
    match values.len() {
        0 => Value::Null,
        1 => values.pop().unwrap_or(Value::Null),
        _ => Value::Array(values),
    }
}

fn emit_tool_call(call: &ToolCall, emitted: &mut HashSet<String>, sink: &RunEventSink) -> bool {
    let call_id = call.id.to_string();
    if !emitted.insert(call_id.clone()) {
        return false;
    }
    let tool_name = call.function.name.to_string();
    let raw_arguments = call.function.raw_arguments();
    sink.emit_chunk(AgentStreamChunk::ToolInputStart {
        tool_call_id: call_id.clone(),
        tool_name: tool_name.clone(),
    });
    if !raw_arguments.is_empty() {
        sink.emit_chunk(AgentStreamChunk::ToolInputDelta {
            tool_call_id: call_id.clone(),
            delta: raw_arguments,
        });
    }
    sink.emit_chunk(AgentStreamChunk::ToolInputAvailable {
        tool_call_id: call_id,
        tool_name,
        input: Value::Object(call.function.arguments.clone()),
    });
    true
}

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub async fn execute_agent_run(
    config: &AiProviderConfig,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
    conversation_id: &str,
    run_id: &str,
    sink: Arc<RunEventSink>,
    cancel: watch::Receiver<bool>,
) -> RunOutput {
    let telemetry = Arc::new(SharedRunTelemetry::default());
    let model = match completion_model(config) {
        Ok(model) => model,
        Err(error) => {
            return sink.finish_with_error(run_id, AgentError::Ai(error), telemetry.snapshot());
        }
    };
    let agent = build_agent(model, tools);
    execute_agent_run_with_context(
        agent,
        ToolContext::new(),
        preamble,
        history,
        prompt,
        reasoning,
        conversation_id,
        run_id,
        sink,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_agent_run_with_context(
    agent: Agent,
    tool_context: ToolContext,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    conversation_id: &str,
    run_id: &str,
    sink: Arc<RunEventSink>,
    cancel: watch::Receiver<bool>,
) -> RunOutput {
    let telemetry = Arc::new(SharedRunTelemetry::default());
    let result = run_agent_stream(
        agent,
        tool_context,
        preamble,
        history,
        prompt,
        reasoning,
        conversation_id,
        cancel,
        Arc::clone(&sink),
        Arc::clone(&telemetry),
    )
    .await;
    let stats = telemetry.snapshot();
    match result {
        Ok(result) => {
            let mut output = sink.finish(run_id, "stop", result.usage, stats);
            if !result.final_text.trim().is_empty() && output.final_text.trim().is_empty() {
                output.final_text = result.final_text;
            }
            output
        }
        Err(error) => sink.finish_with_error(run_id, AgentError::Ai(error), stats),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_agent_stream(
    agent: Agent,
    tool_context: ToolContext,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    conversation_id: &str,
    mut cancel: watch::Receiver<bool>,
    sink: Arc<RunEventSink>,
    telemetry: Arc<SharedRunTelemetry>,
) -> Result<RunResult, AiError> {
    let future = run_agent_stream_inner(
        agent,
        tool_context,
        preamble,
        history,
        prompt,
        reasoning,
        conversation_id,
        &mut cancel,
        sink,
        telemetry,
    );
    tokio::time::timeout(Duration::from_secs(AGENT_RUN_TIMEOUT_SECONDS), future)
        .await
        .map_err(|_| AiError::new(AiErrorCategory::Connection, "论文阅读 Agent 运行超时"))?
}

#[allow(clippy::too_many_arguments)]
async fn run_agent_stream_inner(
    agent: Agent,
    tool_context: ToolContext,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    conversation_id: &str,
    cancel: &mut watch::Receiver<bool>,
    sink: Arc<RunEventSink>,
    telemetry: Arc<SharedRunTelemetry>,
) -> Result<RunResult, AiError> {
    if *cancel.borrow() {
        return Err(cancelled_error());
    }
    let mut stream = agent
        .prompt(prompt)
        .preamble(preamble.to_owned())
        .options(reasoning.to_generation_options(Some(conversation_id)))
        .temperature(0.2)
        .history(history)
        .tool_context(tool_context)
        .max_turns(UNLIMITED_AGENT_TURNS)
        .stream();

    let mut turn = 0usize;
    let mut current_turn_started = false;
    let mut part_ids: HashMap<(usize, usize), String> = HashMap::new();
    let mut emitted_calls: HashSet<String> = HashSet::new();
    let mut final_result: Option<RunResult> = None;

    loop {
        let item = tokio::select! {
            biased;
            changed = cancel.changed() => {
                if changed.is_err() || *cancel.borrow() {
                    return Err(cancelled_error());
                }
                continue;
            }
            item = stream.next() => item,
        };
        let Some(item) = item else {
            break;
        };
        let item = item.map_err(|error| map_prompt_error(&error))?;
        match item {
            MultiTurnStreamItem::StreamAssistantItem(Item::Event(event)) => {
                if !current_turn_started {
                    current_turn_started = true;
                    sink.emit_chunk(AgentStreamChunk::StepStart);
                }
                match event {
                    StreamEvent::Start { part, kind, .. } => match kind {
                        PartKind::Text => {
                            let id = format!("text-{turn}-{}", part.index());
                            part_ids.insert((turn, part.index()), id.clone());
                            sink.emit_chunk(AgentStreamChunk::TextStart { id });
                        }
                        PartKind::Reasoning => {
                            let id = format!("reasoning-{turn}-{}", part.index());
                            part_ids.insert((turn, part.index()), id.clone());
                            sink.emit_chunk(AgentStreamChunk::ReasoningStart { id });
                        }
                        _ => {}
                    },
                    StreamEvent::Text { part, text } => {
                        if let Some(id) = part_ids.get(&(turn, part.index())) {
                            sink.emit_chunk(AgentStreamChunk::TextDelta {
                                id: id.clone(),
                                delta: text,
                            });
                        }
                    }
                    StreamEvent::Reasoning { part, text } => {
                        if let Some(id) = part_ids.get(&(turn, part.index())) {
                            sink.emit_chunk(AgentStreamChunk::ReasoningDelta {
                                id: id.clone(),
                                delta: text,
                            });
                        }
                    }
                    StreamEvent::End { part, content } => match content {
                        AssistantContent::Text(_) => {
                            if let Some(id) = part_ids.remove(&(turn, part.index())) {
                                sink.emit_chunk(AgentStreamChunk::TextEnd { id });
                            }
                        }
                        AssistantContent::Reasoning(_) => {
                            if let Some(id) = part_ids.remove(&(turn, part.index())) {
                                sink.emit_chunk(AgentStreamChunk::ReasoningEnd { id });
                            }
                        }
                        AssistantContent::ToolCall(call) => {
                            if emit_tool_call(&call, &mut emitted_calls, &sink) {
                                telemetry.record_tool_call();
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            MultiTurnStreamItem::ToolCall { tool_call } => {
                if emit_tool_call(&tool_call, &mut emitted_calls, &sink) {
                    telemetry.record_tool_call();
                }
            }
            MultiTurnStreamItem::ToolResult { tool_result } => {
                let call_id = tool_result.call.to_string();
                let tool_name = tool_result.name.to_string();
                let output = tool_output_value(&tool_result.content);
                if tool_result.is_error {
                    sink.emit_chunk(AgentStreamChunk::ToolOutputError {
                        tool_call_id: call_id,
                        tool_name,
                        error_text: output
                            .as_str()
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| output.to_string()),
                    });
                } else {
                    sink.emit_chunk(AgentStreamChunk::ToolOutputAvailable {
                        tool_call_id: call_id,
                        tool_name,
                        output,
                    });
                }
            }
            MultiTurnStreamItem::CompletionCall(CompletionCall { call_index, .. }) => {
                telemetry.record_step(call_index + 1);
                turn = call_index + 1;
                current_turn_started = false;
                part_ids.clear();
            }
            MultiTurnStreamItem::FinalResponse(response) => {
                let usage = normalize_usage(
                    serde_json::to_value(response.usage).unwrap_or_else(|_| json!({})),
                );
                final_result = Some(RunResult {
                    final_text: response.output(),
                    usage,
                });
            }
            _ => {}
        }
    }

    final_result
        .ok_or_else(|| AiError::new(AiErrorCategory::Unknown, "论文阅读 Agent 未返回最终结果"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_chunk(id: &str, delta: &str) -> AgentStreamChunk {
        AgentStreamChunk::TextDelta {
            id: id.to_owned(),
            delta: delta.to_owned(),
        }
    }

    fn empty_sink() -> Arc<RunEventSink> {
        Arc::new(RunEventSink::new(Arc::new(|_| {})))
    }

    #[test]
    fn agent_cache_reuses_configs_and_bounds_entries() {
        let cache = AgentCache::new(Vec::new());
        let config = test_config("key-a");
        cache.agent_for(&config).expect("first agent");
        cache.agent_for(&config).expect("cached agent");
        assert_eq!(cache.len(), 1);

        let mut different_model = config.clone();
        different_model.model = "other-model".to_owned();
        cache.agent_for(&different_model).expect("model agent");
        assert_eq!(cache.len(), 2);

        let mut different_key = config.clone();
        different_key.api_key = "key-b".to_owned();
        cache.agent_for(&different_key).expect("key agent");
        assert_eq!(cache.len(), 3);

        assert!(cache.agent_for(&test_config("")).is_err());
        assert_eq!(cache.len(), 3);

        for index in 0..MAX_CACHED_AGENTS {
            let mut config = config.clone();
            config.model = format!("bounded-model-{index}");
            cache.agent_for(&config).expect("bounded agent");
        }
        assert_eq!(cache.len(), MAX_CACHED_AGENTS);
    }

    fn test_config(api_key: &str) -> AiProviderConfig {
        AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            api_key,
        )
    }

    #[test]
    fn reasoning_levels_map_to_generation_options() {
        let cases = [
            (AgentReasoningLevel::Off, Reasoning::Off),
            (AgentReasoningLevel::Low, Reasoning::Effort(Effort::Low)),
            (
                AgentReasoningLevel::Medium,
                Reasoning::Effort(Effort::Medium),
            ),
            (AgentReasoningLevel::High, Reasoning::Effort(Effort::High)),
        ];
        for (level, expected) in cases {
            let options = level.to_generation_options(Some("conv-cache"));
            assert_eq!(options.reasoning, Some(expected));
            assert_eq!(options.cache, Some(CacheRetention::Short));
            assert_eq!(options.cache_key.as_deref(), Some("conv-cache"));
            assert_eq!(options.on_unsupported, Some(OnUnsupported::Ignore));
        }
        assert!(
            AgentReasoningLevel::Low
                .to_generation_options(Some("  "))
                .cache_key
                .is_none()
        );
    }

    #[test]
    fn agent_turn_budget_has_no_artificial_limit() {
        assert_eq!(UNLIMITED_AGENT_TURNS, usize::MAX);
    }

    #[test]
    fn prompt_errors_classify_cancellation_and_max_turns() {
        let cancelled = map_prompt_error(&PromptError::Cancelled {
            chat_history: Vec::new(),
            reason: "user stopped".to_owned(),
        });
        assert_eq!(cancelled.category, AiErrorCategory::Cancelled);
        assert_eq!(cancelled.message, "已取消生成");

        let max_turns = map_prompt_error(&PromptError::MaxTurns {
            max_turns: 7,
            chat_history: Vec::new(),
            prompt: Message::user("continue"),
        });
        assert_eq!(max_turns.category, AiErrorCategory::Input);
        assert!(max_turns.message.contains("7"));
    }

    #[test]
    fn accumulates_text_and_reasoning_parts_until_finalize() {
        let mut accumulator = PartAccumulator::default();
        accumulator.apply_chunk(&AgentStreamChunk::StepStart);
        accumulator.apply_chunk(&AgentStreamChunk::TextStart {
            id: "text-0".to_owned(),
        });
        accumulator.apply_chunk(&text_chunk("text-0", "Hello "));
        accumulator.apply_chunk(&text_chunk("text-0", "world"));
        accumulator.apply_chunk(&AgentStreamChunk::TextEnd {
            id: "text-0".to_owned(),
        });
        accumulator.apply_chunk(&AgentStreamChunk::ReasoningStart {
            id: "reasoning-0".to_owned(),
        });
        accumulator.apply_chunk(&AgentStreamChunk::ReasoningDelta {
            id: "reasoning-0".to_owned(),
            delta: "thinking".to_owned(),
        });
        accumulator.apply_chunk(&AgentStreamChunk::ReasoningEnd {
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
        accumulator.apply_chunk(&AgentStreamChunk::ToolInputStart {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
        });
        let started = accumulator
            .parts
            .iter()
            .find(|part| part.get("toolCallId").and_then(Value::as_str) == Some("call-1"))
            .expect("started tool part");
        assert_eq!(started["state"], "input-streaming");

        accumulator.apply_chunk(&AgentStreamChunk::ToolInputAvailable {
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

        accumulator.apply_chunk(&AgentStreamChunk::ToolOutputAvailable {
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
        accumulator.apply_chunk(&AgentStreamChunk::ToolInputStart {
            tool_call_id: "call-1".to_owned(),
            tool_name: "read_page".to_owned(),
        });
        accumulator.apply_chunk(&AgentStreamChunk::ToolInputAvailable {
            tool_call_id: "call-2".to_owned(),
            tool_name: "search_paper".to_owned(),
            input: json!({"query": "x"}),
        });
        accumulator.apply_chunk(&AgentStreamChunk::ToolOutputAvailable {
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
        accumulator.apply_chunk(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p0".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Paper".to_owned()),
            page_index: Some(0),
            url: None,
            rect: Some(crate::protocol::AgentRect {
                x: 10.0,
                y: 20.0,
                width: 120.0,
                height: 40.0,
            }),
            quote: Some("Original passage".to_owned()),
            kind: Some("passage".to_owned()),
        });
        accumulator.apply_chunk(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p1".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Paper".to_owned()),
            page_index: Some(1),
            url: None,
            rect: None,
            quote: None,
            kind: Some("page".to_owned()),
        });
        accumulator.apply_chunk(&AgentStreamChunk::SourceDocument {
            source_id: "paper#p0".to_owned(),
            media_type: Some("application/pdf".to_owned()),
            title: Some("Updated".to_owned()),
            page_index: Some(0),
            url: Some("https://example.org/paper".to_owned()),
            rect: None,
            quote: None,
            kind: None,
        });
        let sources = accumulator
            .parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("source-document"))
            .collect::<Vec<_>>();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0]["title"], "Updated");
        assert_eq!(sources[0]["url"], "https://example.org/paper");
        assert_eq!(sources[0]["rect"]["x"], 10.0);
        assert_eq!(sources[0]["quote"], "Original passage");
        assert_eq!(sources[0]["kind"], "passage");
        assert_eq!(sources[1]["pageIndex"], 1);
        assert_eq!(sources[1]["kind"], "page");
    }

    #[test]
    fn run_event_sink_finishes_with_message_metadata_and_abort_reason() {
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let sink_chunks = Arc::clone(&chunks);
        let sink = RunEventSink::new(Arc::new(move |chunk| {
            sink_chunks.lock().unwrap().push(chunk);
        }));
        sink.emit_chunk(AgentStreamChunk::TextStart {
            id: "text-0".to_owned(),
        });
        sink.emit_chunk(text_chunk("text-0", "final answer"));
        let output = sink.finish(
            "run-1",
            "stop",
            json!({"totalTokens": 3}),
            RunTelemetry {
                step_count: 2,
                tool_call_count: 1,
            },
        );
        let message = output.message.expect("assistant message");
        assert_eq!(message.role, "assistant");
        assert_eq!(output.final_text, "final answer");
        assert_eq!(message.metadata.as_ref().unwrap()["runId"], "run-1");
        assert_eq!(message.metadata.as_ref().unwrap()["finishReason"], "stop");
        assert_eq!(message.metadata.as_ref().unwrap()["stepCount"], 2);
        assert_eq!(message.metadata.as_ref().unwrap()["toolCallCount"], 1);
        assert_eq!(output.step_count, 2);
        assert_eq!(output.tool_call_count, 1);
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

    #[test]
    fn normalize_usage_converts_provider_keys_and_derives_total_tokens() {
        let usage = normalize_usage(json!({
            "input_tokens": 1200,
            "output_tokens": 300,
            "cached_input_tokens": 400,
            "cache_creation_input_tokens": 50,
            "reasoning_tokens": 80,
            "cost": {
                "input": 0.01,
                "output": 0.02,
                "cache_read": 0.001,
                "cache_write": 0.002
            }
        }));

        assert_eq!(usage["inputTokens"], 1200);
        assert_eq!(usage["outputTokens"], 300);
        assert_eq!(usage["totalTokens"], 1500);
        assert_eq!(usage["cachedInputTokens"], 400);
        assert_eq!(usage["cacheCreationInputTokens"], 50);
        assert_eq!(usage["reasoningTokens"], 80);
        assert_eq!(usage["cost"]["cacheRead"], 0.001);
        assert_eq!(usage["cost"]["cacheWrite"], 0.002);
    }

    #[tokio::test]
    async fn execute_agent_run_returns_cancelled_when_already_cancelled() {
        let (_sender, cancel) = watch::channel(true);
        let output = execute_agent_run(
            &test_config("test-key"),
            "preamble",
            Vec::new(),
            Message::user("hello"),
            Vec::new(),
            AgentReasoningLevel::Low,
            "conv-test",
            "run-1",
            empty_sink(),
            cancel,
        )
        .await;
        assert_eq!(output.finish_reason, "cancelled");
        assert!(matches!(
            output.error,
            Some(AgentError::Ai(AiError {
                category: AiErrorCategory::Cancelled,
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn execute_agent_run_validates_config_before_starting() {
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &test_config(""),
            "preamble",
            Vec::new(),
            Message::user("hello"),
            Vec::new(),
            AgentReasoningLevel::Low,
            "conv-test",
            "run-1",
            empty_sink(),
            cancel,
        )
        .await;
        assert_eq!(output.finish_reason, "error");
        assert!(matches!(
            output.error,
            Some(AgentError::Ai(AiError {
                category: AiErrorCategory::Key,
                ..
            }))
        ));
    }
}
