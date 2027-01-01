use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use dailypaper_ai::{
    AiError, AiErrorCategory, AiProviderConfig, completion_model, map_provider_error,
};
use futures::StreamExt;
use rig::{
    Agent, AgentBuilder,
    agent::{
        AgentHook, CompletionCall, CompletionCallAction, CompletionCallEvent, HookContext,
        ModelTurnAction, ModelTurnFinished, MultiTurnStreamItem, RequestPatch,
    },
    completion::{
        CacheRetention, Effort, GenerationOptions, Message, OnUnsupported, PromptError, Reasoning,
    },
    message::{AssistantContent, MimeType, ToolCall, ToolResultContent},
    operation::Completion,
    streaming::{Item, PartKind, StreamEvent},
    tool::{DynamicTool, ToolContext},
};
#[cfg(test)]
use rig_memory::HeuristicTokenCounter;
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{
    context::{
        BudgetPolicy, ContextManager, UsageAnchor, estimate_message_tokens,
        estimate_tool_definition_tokens,
        tool_result::{PrunedToolResult, prune_older_tool_results_with_report_arc},
    },
    conversation::{AgentStoredMessage, ContextEvent, ContextEventKind, ConversationStore},
    error::AgentError,
    followups::{FollowUpBlockFilter, extract_follow_up_block},
    prompt::{
        estimate_request_overhead_tokens, minimal_history_group_tokens,
        shrink_history_group_to_budget,
    },
    protocol::{AgentReasoningLevel, AgentStreamChunk},
    tools::ToolRuntime,
    util::{sha1_hex, unique_id, utc_now_rfc3339},
};

const UNLIMITED_AGENT_TURNS: usize = usize::MAX;
const AGENT_RUN_TIMEOUT_SECONDS: u64 = 300;
const MAX_CACHED_AGENTS: usize = 8;
const MAX_FINAL_ANSWER_RETRIES: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunTelemetry {
    pub step_count: usize,
    pub tool_call_count: usize,
}

#[derive(Clone, Debug)]
pub struct RunContextBudget {
    pub policy: BudgetPolicy,
    pub tool_tokens: u64,
    pub usage_anchor: Arc<Mutex<UsageAnchor>>,
    pub active_tools: Option<Vec<String>>,
}

#[derive(Clone)]
struct PruneEventLog {
    store: ConversationStore,
    conversation_id: String,
    user_message_id: String,
    run_id: String,
    emitted: Arc<Mutex<HashSet<String>>>,
}

impl PruneEventLog {
    fn from_runtime(runtime: &ToolRuntime) -> Self {
        Self {
            store: runtime.conversation_store.clone(),
            conversation_id: runtime.conversation_id.clone(),
            user_message_id: runtime.user_message_id.clone(),
            run_id: runtime.run_id.clone(),
            emitted: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    async fn record(&self, pruned: &[PrunedToolResult]) {
        for item in pruned {
            let event_key = format!(
                "{}:{}:{}:{}",
                item.call_id,
                item.priority.as_str(),
                item.original_tokens,
                item.result_tokens
            );
            {
                let mut emitted = self
                    .emitted
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if !emitted.insert(event_key) {
                    continue;
                }
            }

            let mut event = ContextEvent::new(ContextEventKind::ToolResultPruned);
            if !item.call_id.trim().is_empty() {
                event.tool_call_id = Some(item.call_id.clone());
            }
            if !self.user_message_id.trim().is_empty() {
                event.message_ids = vec![self.user_message_id.clone()];
            }
            let mut payload = serde_json::Map::new();
            payload.insert("toolName".to_owned(), json!(item.tool_name));
            payload.insert("priority".to_owned(), json!(item.priority.as_str()));
            payload.insert("tokenBefore".to_owned(), json!(item.original_tokens));
            payload.insert("tokenAfter".to_owned(), json!(item.result_tokens));
            payload.insert("savedTokens".to_owned(), json!(item.saved_tokens()));
            payload.insert(
                "omittedCharacters".to_owned(),
                json!(item.omitted_characters),
            );
            payload.insert("omittedLines".to_owned(), json!(item.omitted_lines));
            payload.insert("runId".to_owned(), json!(self.run_id));
            if let Some(file_id) = item.file_id.as_ref() {
                payload.insert("fileId".to_owned(), json!(file_id));
            }
            if let Some(source_file_id) = item.source_file_id.as_ref() {
                payload.insert("sourceFileId".to_owned(), json!(source_file_id));
            }
            if let Some(artifact_id) = item.artifact_id.as_ref() {
                payload.insert("artifactId".to_owned(), json!(artifact_id));
            }
            event.payload = Some(Value::Object(payload));

            if let Err(error) = self
                .store
                .append_context_event(&self.conversation_id, &event)
                .await
            {
                tracing::warn!(
                    conversation_id = %self.conversation_id,
                    call_id = %item.call_id,
                    "tool result prune event append failed: {error}"
                );
            }
        }
    }
}

pub struct RunOutput {
    pub message: Option<AgentStoredMessage>,
    pub usage: Value,
    pub finish_reason: String,
    pub final_text: String,
    pub follow_up_questions: Option<Vec<String>>,
    pub error: Option<AgentError>,
    pub step_count: usize,
    pub tool_call_count: usize,
}

struct RunResult {
    final_text: String,
    usage: Value,
    follow_up_questions: Option<Vec<String>>,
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
    tool_tokens: u64,
    state: Mutex<AgentCacheState>,
}

impl AgentCache {
    pub fn new(tools: Vec<DynamicTool>) -> Self {
        let tool_tokens = estimate_tool_tokens(&tools);
        Self {
            tools,
            tool_tokens,
            state: Mutex::new(AgentCacheState::default()),
        }
    }

    pub fn tool_token_estimate(&self) -> u64 {
        self.tool_tokens
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.tools
            .iter()
            .map(|tool| tool.definition().name.to_string())
            .collect()
    }

    pub fn tool_token_estimate_for(&self, active_tools: Option<&[String]>) -> u64 {
        let Some(active_tools) = active_tools else {
            return self.tool_tokens;
        };
        let allowed = active_tools
            .iter()
            .map(|name| name.as_str())
            .collect::<HashSet<_>>();
        self.tools
            .iter()
            .filter(|tool| allowed.contains(tool.definition().name.as_ref()))
            .map(|tool| estimate_tool_definition_tokens(&tool.definition()))
            .fold(0u64, u64::saturating_add)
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

fn estimate_tool_tokens(tools: &[DynamicTool]) -> u64 {
    tools
        .iter()
        .map(|tool| estimate_tool_definition_tokens(&tool.definition()))
        .fold(0u64, u64::saturating_add)
}

struct ContextBudgetHook {
    policy: BudgetPolicy,
    preamble: String,
    tool_tokens: u64,
    usage_anchor: Arc<Mutex<UsageAnchor>>,
    last_estimated: Arc<AtomicU64>,
    active_tools: Option<Vec<String>>,
    events: Option<PruneEventLog>,
}

impl ContextBudgetHook {
    fn new(
        budget: &RunContextBudget,
        preamble: &str,
        last_estimated: Arc<AtomicU64>,
        events: Option<PruneEventLog>,
    ) -> Self {
        Self {
            policy: budget.policy,
            preamble: preamble.to_owned(),
            tool_tokens: budget.tool_tokens,
            usage_anchor: Arc::clone(&budget.usage_anchor),
            last_estimated,
            active_tools: budget.active_tools.clone(),
            events,
        }
    }

    fn trim_history(
        &self,
        prompt: &Message,
        history: &[Arc<Message>],
    ) -> (Vec<Arc<Message>>, Vec<PrunedToolResult>) {
        let target_tokens = usize::try_from(self.policy.old_tool_result_target)
            .unwrap_or(usize::MAX)
            .max(64);
        let prune_outcome = prune_older_tool_results_with_report_arc(history, target_tokens, 4);
        let pruned_messages = prune_outcome.messages;
        let pruned_results = prune_outcome.pruned;
        let history: &[Arc<Message>] = &pruned_messages;
        let overhead = estimate_request_overhead_tokens(&self.preamble, prompt, self.tool_tokens);
        let anchor = self
            .usage_anchor
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let manager = ContextManager::new(self.policy, anchor.clone());
        let mut budget = manager.raw_history_budget_for_raw_overhead(overhead);
        if prompt.results().next().is_some()
            && let Some(&(start, end)) = history_groups(history).last()
        {
            let group = &history[start..end];
            let pairs_with_prompt = group.iter().any(|message| match message.as_ref() {
                Message::Assistant(turn) => turn
                    .tool_calls()
                    .any(|call| prompt.results().any(|result| result.call == call.id)),
                _ => false,
            });
            if pairs_with_prompt {
                let messages = group
                    .iter()
                    .map(|message| message.as_ref().clone())
                    .collect::<Vec<_>>();
                let pairing_floor = minimal_history_group_tokens(&messages);
                budget = budget.max(pairing_floor);
            }
        }
        let trimmed = trim_history_to_budget(history, budget);
        let trimmed_tokens = trimmed
            .iter()
            .map(|message| estimate_message_tokens(message))
            .fold(0u64, u64::saturating_add);
        self.last_estimated
            .store(overhead.saturating_add(trimmed_tokens), Ordering::Relaxed);
        (trimmed, pruned_results)
    }
}

impl AgentHook for ContextBudgetHook {
    async fn on_completion_call(
        &self,
        _ctx: &HookContext,
        event: CompletionCallEvent<'_>,
    ) -> CompletionCallAction {
        let (trimmed, pruned_results) = self.trim_history(event.prompt, event.history);
        if let Some(events) = self.events.as_ref()
            && !pruned_results.is_empty()
        {
            events.record(&pruned_results).await;
        }
        let history_changed = !histories_are_unchanged(event.history, &trimmed);
        if !history_changed && self.active_tools.is_none() {
            return CompletionCallAction::Continue;
        }
        let mut patch = RequestPatch::new();
        if history_changed {
            patch = patch.history(trimmed);
        }
        if let Some(active_tools) = self.active_tools.clone() {
            patch = patch.active_tools(active_tools);
        }
        CompletionCallAction::patch(patch)
    }
}

fn histories_are_unchanged(before: &[Arc<Message>], after: &[Arc<Message>]) -> bool {
    before.len() == after.len()
        && before
            .iter()
            .zip(after.iter())
            .all(|(left, right)| Arc::ptr_eq(left, right))
}

fn trim_history_to_budget(history: &[Arc<Message>], token_budget: usize) -> Vec<Arc<Message>> {
    let groups = history_groups(history);
    let mut kept_groups: Vec<Vec<Arc<Message>>> = Vec::new();
    let mut kept_tokens = 0usize;
    for &(start, end) in groups.iter().rev() {
        let group = &history[start..end];
        let group_tokens = group
            .iter()
            .map(|message| usize::try_from(estimate_message_tokens(message)).unwrap_or(usize::MAX))
            .fold(0usize, usize::saturating_add);
        let newest = kept_groups.is_empty();
        if newest && group_tokens > token_budget {
            let messages = group
                .iter()
                .map(|message| message.as_ref().clone())
                .collect::<Vec<_>>();
            let fitted = shrink_history_group_to_budget(&messages, token_budget);
            if fitted.is_empty() {
                break;
            }
            kept_tokens = fitted
                .iter()
                .map(|message| {
                    usize::try_from(estimate_message_tokens(message)).unwrap_or(usize::MAX)
                })
                .fold(0usize, usize::saturating_add);
            kept_groups.push(fitted.into_iter().map(Arc::new).collect());
            continue;
        }
        if !newest && kept_tokens.saturating_add(group_tokens) > token_budget {
            break;
        }
        kept_tokens = kept_tokens.saturating_add(group_tokens);
        kept_groups.push(group.to_vec());
    }
    let mut trimmed = Vec::new();
    for group in kept_groups.into_iter().rev() {
        trimmed.extend(group);
    }
    trimmed
}

fn history_groups(history: &[Arc<Message>]) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut index = 0;
    while index < history.len() {
        if message_has_tool_call(&history[index]) {
            let start = index;
            index += 1;
            while index < history.len() && message_has_tool_result(&history[index]) {
                index += 1;
            }
            groups.push((start, index));
        } else if message_has_tool_result(&history[index]) {
            index += 1;
        } else {
            groups.push((index, index + 1));
            index += 1;
        }
    }
    groups
}

fn message_has_tool_call(message: &Message) -> bool {
    matches!(message, Message::Assistant(assistant) if assistant.tool_calls().next().is_some())
}

fn message_has_tool_result(message: &Message) -> bool {
    message.results().next().is_some()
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
    fn to_generation_options(
        self,
        cache_key: Option<&str>,
        use_cache_retention: bool,
    ) -> GenerationOptions {
        let reasoning = match self {
            Self::Off => Reasoning::Off,
            Self::Low => Reasoning::Effort(Effort::Low),
            Self::Medium => Reasoning::Effort(Effort::Medium),
            Self::High => Reasoning::Effort(Effort::High),
        };
        let mut options = GenerationOptions::default()
            .reasoning(reasoning)
            .on_unsupported(OnUnsupported::Ignore);
        if use_cache_retention {
            options = options.cache(CacheRetention::Short);
        }
        if let Some(key) = cache_key.filter(|key| !key.trim().is_empty()) {
            options = options.cache_key(key.to_owned());
        }
        options
    }
}

#[derive(Clone, Default)]
struct FinalAnswerRetryState {
    attempts: usize,
}

#[derive(Clone, Copy, Default)]
struct FinalAnswerRecoveryHook;

impl AgentHook for FinalAnswerRecoveryHook {
    async fn on_model_turn_finished(
        &self,
        ctx: &HookContext,
        event: ModelTurnFinished<'_>,
    ) -> ModelTurnAction {
        if event
            .content
            .iter()
            .any(assistant_content_has_visible_answer)
        {
            return ModelTurnAction::continue_run();
        }
        let attempt = ctx
            .scratchpad()
            .update::<FinalAnswerRetryState, _>(|state| {
                state.attempts = state.attempts.saturating_add(1);
                state.attempts
            });
        if attempt > MAX_FINAL_ANSWER_RETRIES {
            return ModelTurnAction::continue_run();
        }
        ModelTurnAction::retry_with_feedback(
            "Your previous turn ended without a user-visible answer. Continue now: call the necessary tools if more evidence is needed, or write the complete final answer in the user's language using only the paper evidence and completed tool results already available. Do not end a turn with reasoning only.",
        )
    }
}

fn assistant_content_has_visible_answer(content: &AssistantContent) -> bool {
    if !content.is_answer() {
        return false;
    }
    match content {
        AssistantContent::Text(text) => {
            let (visible, _) = extract_follow_up_block(&text.text);
            !visible.trim().is_empty()
        }
        _ => true,
    }
}

struct ActiveTextPart {
    id: String,
    filter: FollowUpBlockFilter,
    started: bool,
}

impl ActiveTextPart {
    fn new(id: String) -> Self {
        Self {
            id,
            filter: FollowUpBlockFilter::default(),
            started: false,
        }
    }

    fn emit_visible(&mut self, visible: String, sink: &RunEventSink) {
        if visible.is_empty() {
            return;
        }
        if !self.started {
            sink.emit_chunk(AgentStreamChunk::TextStart {
                id: self.id.clone(),
            });
            self.started = true;
        }
        sink.emit_chunk(AgentStreamChunk::TextDelta {
            id: self.id.clone(),
            delta: visible,
        });
    }

    fn push(&mut self, delta: &str, sink: &RunEventSink) {
        let visible = self.filter.push(delta);
        self.emit_visible(visible, sink);
    }

    fn finish(&mut self, sink: &RunEventSink) {
        let visible = self.filter.finish();
        self.emit_visible(visible, sink);
        if self.started {
            sink.emit_chunk(AgentStreamChunk::TextEnd {
                id: self.id.clone(),
            });
        }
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
            | AgentStreamChunk::ContextStatus { .. }
            | AgentStreamChunk::CompactionStart { .. }
            | AgentStreamChunk::CompactionEnd { .. }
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
            follow_up_questions: None,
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
    let context_budget = RunContextBudget {
        policy: BudgetPolicy::from_config(config),
        tool_tokens: estimate_tool_tokens(&tools),
        usage_anchor: Arc::new(Mutex::new(UsageAnchor::default())),
        active_tools: None,
    };
    let agent = build_agent(model, tools);
    let max_tokens = config
        .max_output_tokens
        .filter(|value| *value > 0)
        .map(u64::from);
    let use_cache_retention = config.supports_prompt_cache_retention();
    execute_agent_run_with_context(
        agent,
        ToolContext::new(),
        preamble,
        context_budget,
        history,
        prompt,
        reasoning,
        use_cache_retention,
        max_tokens,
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
    context_budget: RunContextBudget,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    use_cache_retention: bool,
    max_tokens: Option<u64>,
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
        context_budget,
        history,
        prompt,
        reasoning,
        use_cache_retention,
        max_tokens,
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
            output.follow_up_questions = result.follow_up_questions;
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
    context_budget: RunContextBudget,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    use_cache_retention: bool,
    max_tokens: Option<u64>,
    conversation_id: &str,
    mut cancel: watch::Receiver<bool>,
    sink: Arc<RunEventSink>,
    telemetry: Arc<SharedRunTelemetry>,
) -> Result<RunResult, AiError> {
    let future = run_agent_stream_inner(
        agent,
        tool_context,
        preamble,
        context_budget,
        history,
        prompt,
        reasoning,
        use_cache_retention,
        max_tokens,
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
    context_budget: RunContextBudget,
    history: Vec<Message>,
    prompt: Message,
    reasoning: AgentReasoningLevel,
    use_cache_retention: bool,
    max_tokens: Option<u64>,
    conversation_id: &str,
    cancel: &mut watch::Receiver<bool>,
    sink: Arc<RunEventSink>,
    telemetry: Arc<SharedRunTelemetry>,
) -> Result<RunResult, AiError> {
    if *cancel.borrow() {
        return Err(cancelled_error());
    }
    let prune_events = tool_context
        .scope::<ToolRuntime>()
        .map(|runtime| PruneEventLog::from_runtime(&runtime));
    let mut runner = agent
        .prompt(prompt)
        .preamble(preamble.to_owned())
        .options(reasoning.to_generation_options(Some(conversation_id), use_cache_retention))
        .temperature(0.2)
        .history(history)
        .tool_context(tool_context)
        .max_turns(UNLIMITED_AGENT_TURNS);
    if let Some(max_tokens) = max_tokens.filter(|value| *value > 0) {
        runner = runner.max_tokens(max_tokens);
    }
    let last_estimated = Arc::new(AtomicU64::new(0));
    runner = runner
        .add_hook(ContextBudgetHook::new(
            &context_budget,
            preamble,
            Arc::clone(&last_estimated),
            prune_events,
        ))
        .add_hook(FinalAnswerRecoveryHook);
    let mut stream = runner.stream();

    let mut turn = 0usize;
    let mut current_turn_started = false;
    let mut part_ids: HashMap<(usize, usize), String> = HashMap::new();
    let mut text_parts: HashMap<(usize, usize), ActiveTextPart> = HashMap::new();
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
                            text_parts.insert((turn, part.index()), ActiveTextPart::new(id));
                        }
                        PartKind::Reasoning => {
                            let id = format!("reasoning-{turn}-{}", part.index());
                            part_ids.insert((turn, part.index()), id.clone());
                            sink.emit_chunk(AgentStreamChunk::ReasoningStart { id });
                        }
                        _ => {}
                    },
                    StreamEvent::Text { part, text } => {
                        if let Some(active) = text_parts.get_mut(&(turn, part.index())) {
                            active.push(&text, &sink);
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
                            if let Some(mut active) = text_parts.remove(&(turn, part.index())) {
                                active.finish(&sink);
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
            MultiTurnStreamItem::CompletionCall(CompletionCall {
                call_index, usage, ..
            }) => {
                if let Some(input_tokens) = usage.input_tokens {
                    let estimated = last_estimated.load(Ordering::Relaxed);
                    if estimated > 0 {
                        context_budget
                            .usage_anchor
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .observe(estimated, input_tokens);
                    }
                }
                telemetry.record_step(call_index + 1);
                turn = call_index + 1;
                current_turn_started = false;
                part_ids.clear();
                text_parts.clear();
            }
            MultiTurnStreamItem::FinalResponse(response) => {
                let raw_output = response.output();
                let (visible_output, follow_up_questions) = extract_follow_up_block(&raw_output);
                if !response
                    .content()
                    .iter()
                    .any(assistant_content_has_visible_answer)
                    || visible_output.trim().is_empty()
                {
                    return Err(AiError::new(
                        AiErrorCategory::Empty,
                        "论文阅读 Agent 未生成最终回答（只返回了思考内容），请重试。",
                    ));
                }
                let usage = normalize_usage(
                    serde_json::to_value(response.usage).unwrap_or_else(|_| json!({})),
                );
                final_result = Some(RunResult {
                    final_text: visible_output,
                    usage,
                    follow_up_questions,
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
    use rig::{
        message::{AssistantMessage, ToolFunction, ToolName},
        tool::ToolOutput,
    };

    fn text_chunk(id: &str, delta: &str) -> AgentStreamChunk {
        AgentStreamChunk::TextDelta {
            id: id.to_owned(),
            delta: delta.to_owned(),
        }
    }

    fn empty_sink() -> Arc<RunEventSink> {
        Arc::new(RunEventSink::new(Arc::new(|_| {})))
    }

    fn tool_call_pair(id: &str, output: &str) -> Vec<Arc<Message>> {
        let name = ToolName::new("read_page").expect("tool name");
        let call = ToolCall::from_wire(id, ToolFunction::new(name, json!({"pageIndex": 0})));
        let result = call.result(vec![ToolResultContent::text(output)]);
        vec![
            Arc::new(Message::Assistant(AssistantMessage::new(vec![
                AssistantContent::ToolCall(call),
            ]))),
            Arc::new(Message::tool_results(vec![result])),
        ]
    }

    async fn write_sse_response(stream: &mut tokio::net::TcpStream, body: &str) {
        use tokio::io::AsyncWriteExt;

        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream
            .write_all(response.as_bytes())
            .await
            .expect("write mock response");
        let _ = stream.shutdown().await;
    }

    fn sse_text_response(chunks: &[&str]) -> String {
        let mut body = String::new();
        for content in chunks {
            let chunk = json!({
                "id": "chatcmpl-inline",
                "object": "chat.completion.chunk",
                "model": "test-model",
                "choices": [{
                    "index": 0,
                    "delta": {"content": content},
                    "finish_reason": null
                }]
            });
            body.push_str(&format!("data: {chunk}\n\n"));
        }
        let finish = json!({
            "id": "chatcmpl-inline",
            "object": "chat.completion.chunk",
            "model": "test-model",
            "choices": [{
                "index": 0,
                "delta": {},
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 12,
                "completion_tokens": 8,
                "total_tokens": 20
            }
        });
        body.push_str(&format!("data: {finish}\n\n"));
        body.push_str("data: [DONE]\n\n");
        body
    }

    async fn read_http_request_body(stream: &mut tokio::net::TcpStream) -> Option<String> {
        use tokio::io::AsyncReadExt;

        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end = loop {
            let count = stream.read(&mut chunk).await.ok()?;
            if count == 0 {
                return None;
            }
            buffer.extend_from_slice(&chunk[..count]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break position;
            }
        };
        let headers = String::from_utf8_lossy(&buffer[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.trim()
                    .eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        let mut body = buffer[header_end + 4..].to_vec();
        while body.len() < content_length {
            let count = stream.read(&mut chunk).await.ok()?;
            if count == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..count]);
        }
        body.truncate(content_length);
        Some(String::from_utf8_lossy(&body).into_owned())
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
            let options = level.to_generation_options(Some("conv-cache"), true);
            assert_eq!(options.reasoning, Some(expected));
            assert_eq!(options.cache, Some(CacheRetention::Short));
            assert_eq!(options.cache_key.as_deref(), Some("conv-cache"));
            assert_eq!(options.on_unsupported, Some(OnUnsupported::Ignore));
        }
        let portable = AgentReasoningLevel::Low.to_generation_options(Some("conv-cache"), false);
        assert_eq!(portable.cache, None);
        assert_eq!(portable.cache_key.as_deref(), Some("conv-cache"));
        assert!(
            AgentReasoningLevel::Low
                .to_generation_options(Some("  "), true)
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

    #[tokio::test]
    async fn execute_agent_run_filters_hidden_follow_ups_from_stream_and_returns_questions() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let response = sse_text_response(&[
            "Visible answer.",
            "\n\n<dailypaper_",
            "followups>\n{\"questions\":[\"First?\",\"Second?\"]}\n</dailypaper_",
            "followups>",
        ]);
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let _ = read_http_request_body(&mut stream)
                .await
                .expect("read request body");
            write_sse_response(&mut stream, &response).await;
        });
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let sink_chunks = Arc::clone(&chunks);
        let sink = Arc::new(RunEventSink::new(Arc::new(move |chunk| {
            sink_chunks.lock().unwrap().push(chunk);
        })));
        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "test-model",
            "test-key",
        );
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "system preamble",
            Vec::new(),
            Message::user("Explain the result."),
            Vec::new(),
            AgentReasoningLevel::Off,
            "conv-inline-followups",
            "run-inline-followups",
            sink,
            cancel,
        )
        .await;

        assert_eq!(output.finish_reason, "stop", "error={:?}", output.error);
        assert_eq!(output.final_text, "Visible answer.\n\n");
        assert_eq!(
            output.follow_up_questions,
            Some(vec!["First?".to_owned(), "Second?".to_owned()])
        );
        {
            let chunks = chunks.lock().unwrap();
            let streamed = chunks
                .iter()
                .filter_map(|chunk| match chunk {
                    AgentStreamChunk::TextDelta { delta, .. } => Some(delta.as_str()),
                    _ => None,
                })
                .collect::<String>();
            assert_eq!(streamed, "Visible answer.\n\n");
            assert!(!streamed.contains("dailypaper_followups"));
            assert!(
                chunks
                    .iter()
                    .any(|chunk| matches!(chunk, AgentStreamChunk::TextEnd { .. }))
            );
        }
        server.await.expect("mock server task");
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

    #[test]
    fn context_budget_trimming_preserves_tool_pairs_and_newest_groups() {
        let mut history = vec![
            Arc::new(Message::user(format!("old-user {}", "x".repeat(800)))),
            Arc::new(Message::assistant(format!(
                "old-assistant {}",
                "y".repeat(800)
            ))),
        ];
        history.extend(tool_call_pair("call-old", &"old result ".repeat(200)));
        history.extend(tool_call_pair("call-new", &"new result ".repeat(200)));
        history.push(Arc::new(Message::user("newest-marker")));

        let pair_tokens = history[4..6]
            .iter()
            .map(|message| usize::try_from(estimate_message_tokens(message)).unwrap_or(usize::MAX))
            .sum::<usize>();
        let newest_tokens =
            usize::try_from(estimate_message_tokens(&history[6])).unwrap_or(usize::MAX);
        let trimmed = trim_history_to_budget(&history, pair_tokens + newest_tokens);

        assert_eq!(trimmed.len(), 3);
        assert!(message_has_tool_call(&trimmed[0]));
        assert!(message_has_tool_result(&trimmed[1]));
        assert_eq!(trimmed[2].rag_text().as_deref(), Some("newest-marker"));
        rig::conversation::pairing::validate(&trimmed).expect("paired history");

        let pair_only = tool_call_pair("call-only", &"largest result ".repeat(400));
        let newest_pair = trim_history_to_budget(&pair_only, 64);
        assert_eq!(newest_pair.len(), 2);
        assert!(message_has_tool_call(&newest_pair[0]));
        assert!(message_has_tool_result(&newest_pair[1]));
        rig::conversation::pairing::validate(&newest_pair).expect("paired newest group");
        let newest_pair_tokens = newest_pair
            .iter()
            .map(|message| usize::try_from(estimate_message_tokens(message)).unwrap_or(usize::MAX))
            .sum::<usize>();
        assert!(newest_pair_tokens <= 64);
        let serialized = serde_json::to_string(&newest_pair).expect("serialize newest group");
        assert!(serialized.contains("largest result"));
        assert!(serialized.contains('…'));
        assert!(!serialized.contains(&"largest result ".repeat(400)));
        assert_eq!(newest_pair.len(), pair_only.len());
        assert!(!histories_are_unchanged(&pair_only, &newest_pair));

        let emptied_pair = trim_history_to_budget(&pair_only, 0);
        assert!(emptied_pair.is_empty());
        rig::conversation::pairing::validate(&emptied_pair).expect("empty paired history");

        let orphan_result = Arc::clone(&tool_call_pair("call-orphan", "orphan")[1]);
        let with_orphan = vec![orphan_result, Arc::new(Message::user("valid newest"))];
        let without_orphan = trim_history_to_budget(&with_orphan, usize::MAX);
        assert_eq!(without_orphan.len(), 1);
        assert_eq!(
            without_orphan[0].rag_text().as_deref(),
            Some("valid newest")
        );
        rig::conversation::pairing::validate(&without_orphan).expect("orphan removed");
    }

    #[test]
    fn context_budget_trimming_keeps_older_groups_after_shrinking_newest_group() {
        let newest = Message::User {
            content: vec![
                rig::message::UserContent::text("latest"),
                rig::message::UserContent::image_base64(
                    "AAAA".to_owned(),
                    Some(rig::message::ImageMediaType::PNG),
                    Some(rig::message::ImageDetail::Auto),
                ),
            ],
        };
        let history = vec![
            Arc::new(Message::user("old user")),
            Arc::new(Message::assistant("old assistant")),
            Arc::new(newest),
        ];
        let counter = HeuristicTokenCounter::default();
        let budget = 64;
        let trimmed = trim_history_to_budget(&history, budget);

        assert_eq!(trimmed.len(), 3);
        assert_eq!(trimmed[0].rag_text().as_deref(), Some("old user"));
        assert_eq!(trimmed[2].rag_text().as_deref(), Some("latest"));
        let total_tokens = trimmed
            .iter()
            .map(|message| counter.count(message))
            .sum::<usize>();
        assert!(total_tokens <= budget);
    }

    #[test]
    fn context_budget_hook_reports_raw_estimates_for_usage_calibration() {
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let engine = Arc::new(Mutex::new(UsageAnchor::default()));
        let budget = RunContextBudget {
            policy,
            tool_tokens: 0,
            usage_anchor: Arc::clone(&engine),
            active_tools: None,
        };
        let last_estimated = Arc::new(AtomicU64::new(0));
        let hook = ContextBudgetHook::new(
            &budget,
            "stable preamble",
            Arc::clone(&last_estimated),
            None,
        );
        let prompt = Message::user("current question");
        let history = vec![Arc::new(Message::user("earlier question"))];
        let expected = estimate_request_overhead_tokens("stable preamble", &prompt, 0)
            .saturating_add(estimate_message_tokens(&history[0]));

        let (trimmed, _) = hook.trim_history(&prompt, &history);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(last_estimated.load(Ordering::Relaxed), expected);

        engine
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .observe(expected, expected * 2);
        let (trimmed, _) = hook.trim_history(&prompt, &history);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(last_estimated.load(Ordering::Relaxed), expected);

        let mut anchor = engine.lock().unwrap_or_else(|error| error.into_inner());
        anchor.observe(last_estimated.load(Ordering::Relaxed), expected * 2);
        assert!((anchor.estimate_scale() - 2.0).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn execute_agent_run_trims_follow_up_history_without_breaking_tool_pairing() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let (body_tx, mut body_rx) = tokio::sync::mpsc::unbounded_channel();
        let tool_call_response = concat!(
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"echo","arguments":"{\"value\":\"hi\"}"}}]},"finish_reason":null}]}"#,
            "\n\n",
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let final_response = concat!(
            r#"data: {"id":"chatcmpl-2","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","content":"done"},"finish_reason":null}]}"#,
            "\n\n",
            r#"data: {"id":"chatcmpl-2","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let server = tokio::spawn(async move {
            for response_body in [tool_call_response, final_response] {
                let (mut stream, _) = listener.accept().await.expect("accept request");
                let body = read_http_request_body(&mut stream)
                    .await
                    .expect("read request body");
                body_tx.send(body).expect("send captured body");
                write_sse_response(&mut stream, response_body).await;
            }
        });

        let tool = DynamicTool::new(
            ToolName::new("echo").expect("tool name"),
            "Echoes the supplied value.",
            json!({
                "type": "object",
                "properties": {"value": {"type": "string"}},
                "required": ["value"]
            }),
            |_arguments: Value| {
                Box::pin(async {
                    Ok(ToolOutput::text(format!(
                        "tool result {}",
                        "r".repeat(20_000)
                    )))
                })
            },
        );
        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "test-model",
            "test-key",
        )
        .with_limits(Some(4_096), Some(512));
        let history = vec![
            Message::user(format!("early-history-marker {}", "a".repeat(200))),
            Message::assistant(format!("early-assistant-marker {}", "b".repeat(200))),
        ];
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "system preamble",
            history,
            Message::user("current prompt"),
            vec![tool],
            AgentReasoningLevel::Off,
            "conv-context-budget",
            "run-context-budget",
            empty_sink(),
            cancel,
        )
        .await;
        assert_eq!(output.finish_reason, "stop", "error={:?}", output.error);
        assert_eq!(output.tool_call_count, 1);

        let first_body = body_rx.recv().await.expect("first request body");
        let second_body = body_rx.recv().await.expect("second request body");
        server.await.expect("mock server task");
        assert!(first_body.contains("early-history-marker"));
        assert!(first_body.contains("early-assistant-marker"));
        assert!(!second_body.contains("early-history-marker"));
        assert!(!second_body.contains("early-assistant-marker"));

        let first_request: Value = serde_json::from_str(&first_body).expect("first request json");
        let second_request: Value =
            serde_json::from_str(&second_body).expect("second request json");
        let first_messages = first_request["messages"]
            .as_array()
            .expect("first request messages");
        let second_messages = second_request["messages"]
            .as_array()
            .expect("second request messages");
        assert!(second_messages.len() < first_messages.len());
        let call_index = second_messages
            .iter()
            .position(|message| {
                message["role"] == "assistant"
                    && message["tool_calls"]
                        .as_array()
                        .is_some_and(|calls| calls.iter().any(|call| call["id"] == "call_1"))
            })
            .unwrap_or_else(|| panic!("assistant tool call missing: {second_body}"));
        let result_index = second_messages
            .iter()
            .position(|message| message["role"] == "tool" && message["tool_call_id"] == "call_1")
            .expect("tool result");
        assert!(call_index < result_index);
    }

    #[tokio::test]
    async fn execute_agent_run_passes_max_output_tokens_to_request() {
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let (body_tx, body_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let body = read_http_request_body(&mut stream)
                .await
                .expect("read request body");
            let _ = body_tx.send(body);
            let response_body = concat!(
                "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"ok\"},\"finish_reason\":null}]}\n\n",
                "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
                "data: [DONE]\n\n",
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("write mock response");
            let _ = stream.shutdown().await;
        });

        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "test-model",
            "test-key",
        )
        .with_limits(Some(32_000), Some(1_234));
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "preamble",
            Vec::new(),
            Message::user("hello"),
            Vec::new(),
            AgentReasoningLevel::Off,
            "conv-max-tokens",
            "run-max-tokens",
            empty_sink(),
            cancel,
        )
        .await;
        assert_eq!(output.finish_reason, "stop", "error={:?}", output.error);

        let body = body_rx.await.expect("captured request body");
        let request: Value = serde_json::from_str(&body).expect("request json");
        assert_eq!(request["max_tokens"], 1_234);
        assert!(request.get("prompt_cache_retention").is_none());
        assert_eq!(request["prompt_cache_key"], "conv-max-tokens");
        server.await.expect("mock server task");
    }

    #[tokio::test]
    async fn execute_agent_run_recovers_from_reasoning_only_final_turn() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let (body_tx, mut body_rx) = tokio::sync::mpsc::unbounded_channel();
        let reasoning_only_response = concat!(
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"I have gathered enough evidence."},"finish_reason":null}]}"#,
            "\n\n",
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let final_response = concat!(
            r#"data: {"id":"chatcmpl-2","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","content":"Grounded final answer."},"finish_reason":null}]}"#,
            "\n\n",
            r#"data: {"id":"chatcmpl-2","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":12,"completion_tokens":4,"total_tokens":16}}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let server = tokio::spawn(async move {
            for response_body in [reasoning_only_response, final_response] {
                let (mut stream, _) = listener.accept().await.expect("accept request");
                let body = read_http_request_body(&mut stream)
                    .await
                    .expect("read request body");
                body_tx.send(body).expect("send captured body");
                write_sse_response(&mut stream, response_body).await;
            }
        });

        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "deepseek-v4.1-flash",
            "test-key",
        )
        .with_limits(Some(128_000), Some(4_096));
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "system preamble",
            Vec::new(),
            Message::user("Answer from the paper."),
            Vec::new(),
            AgentReasoningLevel::Off,
            "conv-empty-final",
            "run-empty-final",
            empty_sink(),
            cancel,
        )
        .await;

        assert_eq!(output.finish_reason, "stop", "error={:?}", output.error);
        assert_eq!(output.final_text, "Grounded final answer.");
        assert_eq!(output.step_count, 2);
        let _first_body = body_rx.recv().await.expect("first request body");
        let second_body = body_rx.recv().await.expect("second request body");
        server.await.expect("mock server task");
        let second_request: Value =
            serde_json::from_str(&second_body).expect("second request json");
        let messages = second_request["messages"]
            .as_array()
            .expect("second request messages");
        assert!(
            messages.iter().any(|message| {
                message["role"] == "user"
                    && message["content"]
                        .to_string()
                        .contains("without a user-visible answer")
            }),
            "second request body: {second_body}"
        );
    }

    #[tokio::test]
    async fn execute_agent_run_surfaces_error_when_final_answer_stays_empty() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let reasoning_only_response = concat!(
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"Still thinking."},"finish_reason":null}]}"#,
            "\n\n",
            r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let server = tokio::spawn(async move {
            for _ in 0..=MAX_FINAL_ANSWER_RETRIES {
                let (mut stream, _) = listener.accept().await.expect("accept request");
                let _ = read_http_request_body(&mut stream)
                    .await
                    .expect("read request body");
                write_sse_response(&mut stream, reasoning_only_response).await;
            }
        });

        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "deepseek-v4.1-flash",
            "test-key",
        )
        .with_limits(Some(128_000), Some(4_096));
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "system preamble",
            Vec::new(),
            Message::user("Answer from the paper."),
            Vec::new(),
            AgentReasoningLevel::Off,
            "conv-empty-final-failure",
            "run-empty-final-failure",
            empty_sink(),
            cancel,
        )
        .await;

        assert_eq!(output.finish_reason, "error");
        assert_eq!(
            output.error.as_ref().map(AgentError::category),
            Some("empty")
        );
        assert!(
            output
                .error
                .as_ref()
                .is_some_and(|error| error.to_string().contains("未生成最终回答"))
        );
        assert_eq!(output.step_count, MAX_FINAL_ANSWER_RETRIES + 1);
        tokio::time::timeout(Duration::from_secs(5), server)
            .await
            .expect("mock server timeout")
            .expect("mock server task");
    }

    #[tokio::test]
    async fn execute_agent_run_omits_prompt_cache_retention_for_openai_compatible_routes() {
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let (body_tx, body_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let body = read_http_request_body(&mut stream)
                .await
                .expect("read request body");
            let _ = body_tx.send(body);
            let response_body = r#"{"type":"error","error":{"type":"invalid_request_error","message":"mock responses failure"}}"#;
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("write mock response");
            let _ = stream.shutdown().await;
        });

        let config = AiProviderConfig::new(
            dailypaper_ai::AiProviderType::OpenAiCompatible,
            format!("http://{address}/v1"),
            "deepseek-v4.1-flash",
            "test-key",
        );
        let (_sender, cancel) = watch::channel(false);
        let output = execute_agent_run(
            &config,
            "preamble",
            Vec::new(),
            Message::user("hello"),
            Vec::new(),
            AgentReasoningLevel::Off,
            "conv-portable-cache",
            "run-portable-cache",
            empty_sink(),
            cancel,
        )
        .await;
        assert!(output.error.is_some(), "mock 400 should surface an error");

        let body = body_rx.await.expect("captured request body");
        let request: Value = serde_json::from_str(&body).expect("request json");
        assert!(request.get("prompt_cache_retention").is_none(), "{body}");
        assert_eq!(request["prompt_cache_key"], "conv-portable-cache");
        assert!(request["input"].is_array());
        server.await.expect("mock server task");
    }

    #[tokio::test]
    async fn prune_writes_deduplicated_context_event_with_file_reference_and_tokens() {
        let name = ToolName::new("read_page").expect("tool name");
        let call = ToolCall::from_wire(
            "call-prune-event",
            ToolFunction::new(name, json!({"pageIndex": 0})),
        );
        let file_id = "d".repeat(40);
        let source_file_id = "e".repeat(40);
        let result = call.result(vec![ToolResultContent::json(json!({
            "pageIndex": 0,
            "pageNumber": 1,
            "pageCount": 4,
            "fileId": file_id,
            "sourceFileId": source_file_id,
            "markdown": "page content ".repeat(3_000),
        }))]);
        let history = vec![
            Arc::new(Message::Assistant(AssistantMessage::new(vec![
                AssistantContent::ToolCall(call),
            ]))),
            Arc::new(Message::tool_results(vec![result])),
        ];

        let outcome = prune_older_tool_results_with_report_arc(&history, 200, 0);
        assert_eq!(outcome.pruned.len(), 1);
        assert_eq!(outcome.pruned[0].file_id.as_deref(), Some(file_id.as_str()));
        assert_eq!(
            outcome.pruned[0].source_file_id.as_deref(),
            Some(source_file_id.as_str())
        );

        let temp = tempfile::tempdir().expect("tempdir");
        let store = ConversationStore::new(temp.path().join("conversations"));
        let log = PruneEventLog {
            store: store.clone(),
            conversation_id: "conv-prune-event".to_owned(),
            user_message_id: "user-msg-prune".to_owned(),
            run_id: "run-prune".to_owned(),
            emitted: Arc::new(Mutex::new(HashSet::new())),
        };
        log.record(&outcome.pruned).await;
        log.record(&outcome.pruned).await;

        let events = store
            .read_context_events("conv-prune-event")
            .await
            .expect("read prune events");
        let prune_events = events
            .iter()
            .filter(|event| event.event == ContextEventKind::ToolResultPruned)
            .collect::<Vec<_>>();
        assert_eq!(prune_events.len(), 1);
        let event = prune_events[0];
        assert_eq!(event.tool_call_id.as_deref(), Some("call-prune-event"));
        assert_eq!(event.message_ids, vec!["user-msg-prune".to_owned()]);
        let payload = event.payload.as_ref().expect("prune payload");
        assert_eq!(payload["toolName"], "read_page");
        assert_eq!(payload["priority"], "last");
        assert_eq!(payload["fileId"], file_id);
        assert_eq!(payload["sourceFileId"], source_file_id);
        assert_eq!(payload["runId"], "run-prune");
        let token_before = payload["tokenBefore"].as_u64().expect("tokenBefore");
        let token_after = payload["tokenAfter"].as_u64().expect("tokenAfter");
        assert!(token_before > token_after);
        assert_eq!(
            payload["savedTokens"].as_u64().expect("savedTokens"),
            token_before - token_after
        );
    }
}
