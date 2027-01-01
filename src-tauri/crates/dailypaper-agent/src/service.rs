use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::Instant,
};

use dailypaper_ai::{AiProviderConfig, AiProviderType};
use dailypaper_pdf::{PdfPageDocument, PdfService};
use dailypaper_storage::{
    AgentMemoryInput, AgentMemoryListQuery, AgentMemoryRecord, AgentMemoryScope,
    AgentMemorySearchHit, AgentMemorySearchQuery, AgentMemorySourceInput, AgentMemorySourceKind,
    AgentMemoryStatus, AgentSearchHit, PdfAnnotation, Storage, StorageError,
};
use rig::{
    completion::Message,
    message::{AssistantContent, ToolResultContent, UserContent},
    tool::ToolContext,
};
use serde_json::{Value, json};
use tokio::sync::{Mutex as TokioMutex, watch};

use crate::{
    artifacts::ArtifactStore,
    compact::{CompactionEngine, CompactionMode, CompactionOutcome, CompactionRequest},
    context::{
        BudgetPolicy, ContextCheckpointSummary, ContextManager, ContextProjectionInput,
        ContextStatus, UsageAnchor, build_memory_context,
        overflow::{OverflowRecoveryState, shrink_output_tokens},
    },
    conversation::{
        AgentCompaction, AgentConversationDetail, AgentConversationMeta, AgentConversationSummary,
        AgentConversationUserMessage, AgentConversationWindow, AgentStoredMessage, ContextEvent,
        ContextEventKind, ConversationStore, conversation_user_messages, ensure_search_index_ready,
        latest_compaction, message_text, paginate_conversation, sanitize_parts,
        sync_conversation_index,
    },
    error::AgentError,
    followups::{
        FollowUpPaperContext, MAX_FOLLOW_UP_QUESTIONS, MaintenanceMemoryCandidate, clean_questions,
        follow_up_questions_from_metadata, generate_post_turn_maintenance, set_follow_up_questions,
    },
    pdf_context::{IndexedPdf, paper_references, resolve_active_pdf},
    prompt::{
        AgentPromptImage, build_prompt_message_with_memory,
        build_system_prefix_and_paper_context_with_follow_ups, build_system_prompt,
        build_user_prompt, build_user_prompt_with_pinned_state, estimate_request_overhead_tokens,
        history_messages_with_budget, user_requests_annotation_delete,
        user_requests_annotation_update, user_requests_highlight,
    },
    protocol::{
        AgentFollowUpQuestionsReadyEvent, AgentRunContext, AgentRunRequest,
        AgentSnapshotSubmission, AgentStreamChunk,
    },
    run_ledger::RunLedger,
    runner::{AgentCache, RunContextBudget, RunEventSink, execute_agent_run_with_context},
    search::LiteratureSearch,
    tools::{SnapshotHub, ToolRuntime, build_tools, prewarm_read_cache},
    util::{
        decode_base64_image, encode_base64, is_svg_media_type, truncate_chars, unique_id,
        utc_now_rfc3339,
    },
};

#[cfg(test)]
use crate::prompt::summary_text;

const MAX_SEARCH_LIMIT: usize = 100;
#[cfg(test)]
const FALLBACK_SUMMARY_MAX_CHARS: usize = 6_000;
const MEMORY_TOOL_NAMES: [&str; 4] = ["search_memory", "read_memory", "remember", "search_history"];
const POST_TURN_MAINTENANCE_MARKER: &str = "postTurnMaintenance";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentCompactionOutcome {
    Compacted,
    Skipped,
    NoEligibleMessages,
    Busy,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCompactionResult {
    pub outcome: AgentCompactionOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction: Option<AgentCompaction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub status: ContextStatus,
}

struct ActiveRun {
    conversation_id: String,
    cancel: watch::Sender<bool>,
}

#[derive(Default)]
struct RunTerminalState {
    conversation_id: Option<String>,
    message_id: Option<String>,
    finish_reason: Option<String>,
}

type PostTurnLockMap = HashMap<(String, String), Weak<TokioMutex<()>>>;

pub type AgentPostTurnListener = Arc<dyn Fn(AgentFollowUpQuestionsReadyEvent) + Send + Sync>;

pub struct AgentService {
    storage: Arc<Storage>,
    pdf: Arc<PdfService>,
    snapshots: Arc<SnapshotHub>,
    agent_cache: AgentCache,
    literature_search: Option<Arc<dyn LiteratureSearch>>,
    post_turn_listener: Mutex<Option<AgentPostTurnListener>>,
    runs: Mutex<HashMap<String, ActiveRun>>,
    compacting_conversations: Mutex<HashSet<String>>,
    follow_ups: Arc<Mutex<PostTurnLockMap>>,
    conversation_writes: TokioMutex<()>,
    conversation_run_locks: Mutex<HashMap<String, Weak<TokioMutex<()>>>>,
}

struct RunGuard<'a> {
    runs: &'a Mutex<HashMap<String, ActiveRun>>,
    snapshots: &'a SnapshotHub,
    run_id: String,
}

struct CompactionStatusGuard<'a> {
    compacting: &'a Mutex<HashSet<String>>,
    conversation_id: String,
    inserted: bool,
}

impl<'a> CompactionStatusGuard<'a> {
    fn acquire(compacting: &'a Mutex<HashSet<String>>, conversation_id: &str) -> Self {
        let inserted = compacting
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(conversation_id.to_owned());
        Self {
            compacting,
            conversation_id: conversation_id.to_owned(),
            inserted,
        }
    }
}

impl Drop for CompactionStatusGuard<'_> {
    fn drop(&mut self) {
        if self.inserted {
            self.compacting
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&self.conversation_id);
        }
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.runs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.run_id);
        self.snapshots.clear_run(&self.run_id);
    }
}

impl AgentService {
    pub fn new(storage: Arc<Storage>, pdf: Arc<PdfService>) -> Self {
        Self {
            storage,
            pdf,
            snapshots: Arc::new(SnapshotHub::new()),
            agent_cache: AgentCache::new(build_tools()),
            literature_search: None,
            post_turn_listener: Mutex::new(None),
            runs: Mutex::new(HashMap::new()),
            compacting_conversations: Mutex::new(HashSet::new()),
            follow_ups: Arc::new(Mutex::new(HashMap::new())),
            conversation_writes: TokioMutex::new(()),
            conversation_run_locks: Mutex::new(HashMap::new()),
        }
    }

    fn conversation_run_lock(&self, conversation_id: &str) -> Arc<TokioMutex<()>> {
        let mut locks = self
            .conversation_run_locks
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(conversation_id).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(TokioMutex::new(()));
        locks.insert(conversation_id.to_owned(), Arc::downgrade(&lock));
        lock
    }

    fn post_turn_lock(&self, conversation_id: &str, message_id: &str) -> Arc<TokioMutex<()>> {
        let key = (conversation_id.to_owned(), message_id.to_owned());
        let mut locks = self
            .follow_ups
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(TokioMutex::new(()));
        locks.insert(key, Arc::downgrade(&lock));
        lock
    }

    pub fn with_literature_search(mut self, literature_search: Arc<dyn LiteratureSearch>) -> Self {
        self.literature_search = Some(literature_search);
        self
    }

    pub fn with_post_turn_listener(mut self, listener: AgentPostTurnListener) -> Self {
        self.post_turn_listener = Mutex::new(Some(listener));
        self
    }

    fn agent_root(&self) -> PathBuf {
        let pdf_dir = self.pdf.pdf_dir();
        pdf_dir.parent().unwrap_or(&pdf_dir).join("agent")
    }

    fn conversation_store(&self) -> ConversationStore {
        ConversationStore::new(self.agent_root().join("conversations"))
    }

    fn artifact_store(&self) -> ArtifactStore {
        ArtifactStore::new(self.agent_root().join("artifacts"))
    }

    pub fn cancel_run(&self, run_id: &str) -> Result<(), AgentError> {
        let trimmed = run_id.trim();
        if trimmed.is_empty() {
            return Err(AgentError::validation("runId 不能为空"));
        }
        if let Some(run) = self
            .runs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(trimmed)
        {
            let _ = run.cancel.send(true);
        }
        Ok(())
    }

    #[cfg(test)]
    fn active_run_count(&self) -> usize {
        self.runs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }

    pub async fn submit_snapshot(
        &self,
        submission: AgentSnapshotSubmission,
    ) -> Result<(), AgentError> {
        if submission.request_id.trim().is_empty() {
            return Err(AgentError::validation("requestId 不能为空"));
        }
        if submission.data.trim().is_empty() {
            return Err(AgentError::validation("快照数据不能为空"));
        }
        self.snapshots.submit(submission)
    }

    pub async fn list_conversations(
        &self,
        paper_id: Option<&str>,
    ) -> Result<Vec<AgentConversationSummary>, AgentError> {
        let store = self.conversation_store();
        ensure_search_index_ready(&self.storage, &store).await?;
        let summaries = store.list().await?;
        let Some(paper_id) = paper_id.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(summaries);
        };
        Ok(summaries
            .into_iter()
            .filter(|summary| summary.paper_id.as_deref().map(str::trim) == Some(paper_id))
            .collect())
    }

    pub async fn get_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<AgentConversationDetail, AgentError> {
        let detail = self.conversation_store().load(conversation_id).await?;
        self.reconcile_annotation_resolutions(conversation_id, detail)
            .await
    }

    pub async fn get_conversation_window(
        &self,
        conversation_id: &str,
        before_message_id: Option<&str>,
        limit: Option<usize>,
    ) -> Result<AgentConversationWindow, AgentError> {
        let detail = self.get_conversation(conversation_id).await?;
        paginate_conversation(detail, before_message_id, limit)
    }

    pub async fn get_context_status(
        &self,
        conversation_id: &str,
        provider_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<ContextStatus, AgentError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(AgentError::validation("conversationId 不能为空"));
        }
        let store = self.conversation_store();
        let detail = store.load(conversation_id).await?;
        let features = self.storage.ai_features().await?;
        let config = self
            .context_provider(provider_id, model)
            .await
            .unwrap_or_else(|_| {
                AiProviderConfig::new(
                    AiProviderType::OpenAiCompatible,
                    "https://example.invalid/v1",
                    model.unwrap_or("未配置模型"),
                    "",
                )
            });
        let policy = BudgetPolicy::from_config(&config);
        let active_pdf = self.resolve_status_pdf(&detail).await;
        let (system_prefix, paper_workspace) = self
            .status_prompt_context(&detail, active_pdf.as_ref(), features.agent_follow_ups)
            .await;
        let latest_question = detail
            .messages
            .iter()
            .rev()
            .find(|message| message.role == "user")
            .map(user_question_text)
            .unwrap_or_default();
        let active_tools = active_tools_for_run(
            self.agent_cache.tool_names(),
            features.agent_memory,
            &latest_question,
        );
        let tool_tokens = self
            .agent_cache
            .tool_token_estimate_for(active_tools.as_deref());
        let used_memory_ids = if features.agent_memory {
            latest_used_memory_ids(&detail)
        } else {
            Vec::new()
        };
        let memory_content = if features.agent_memory && !used_memory_ids.is_empty() {
            let mut records = Vec::new();
            for memory_id in &used_memory_ids {
                if let Ok(Some(record)) = self.storage.agent_get_memory(memory_id).await {
                    records.push(record);
                }
            }
            build_memory_context(&records, policy.memory_budget).map(|block| block.content)
        } else {
            None
        };
        let pending_user = detail
            .messages
            .last()
            .filter(|message| message.role == "user");
        let current_turn = pending_user.map(user_question_text).unwrap_or_default();
        let history_budget = projected_history_budget(
            &detail,
            &policy,
            &UsageAnchor::default(),
            &system_prefix,
            &paper_workspace,
            memory_content.as_deref(),
            &current_turn,
            tool_tokens,
        );
        let history = history_messages_with_budget(
            &detail,
            pending_user.map(|message| message.id.as_str()),
            history_budget,
        );
        let compacting = self
            .compacting_conversations
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains(conversation_id);
        Ok(project_context_status(
            &detail,
            &config,
            &policy,
            &UsageAnchor::default(),
            &system_prefix,
            &paper_workspace,
            &history,
            memory_content.as_deref(),
            &current_turn,
            tool_tokens,
            features.agent_memory,
            &used_memory_ids,
            compacting,
            None,
        ))
    }

    pub async fn compact_conversation(
        &self,
        conversation_id: &str,
        mode: Option<&str>,
        provider_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<AgentCompactionResult, AgentError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(AgentError::validation("conversationId 不能为空"));
        }
        let mode = parse_compaction_mode(mode)?;
        let config = self.active_provider(provider_id, model).await?;
        let run_lock = self.conversation_run_lock(conversation_id);
        let Some(_run_guard) = run_lock.try_lock_owned().ok() else {
            return self
                .compaction_result_with_status(
                    conversation_id,
                    provider_id,
                    model,
                    AgentCompactionOutcome::Busy,
                    None,
                )
                .await;
        };
        if self
            .runs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .any(|run| run.conversation_id == conversation_id)
            || self
                .compacting_conversations
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .contains(conversation_id)
        {
            return self
                .compaction_result_with_status(
                    conversation_id,
                    provider_id,
                    model,
                    AgentCompactionOutcome::Busy,
                    None,
                )
                .await;
        }
        let store = self.conversation_store();
        let mut detail = store.load(conversation_id).await?;
        if detail
            .messages
            .last()
            .is_some_and(|message| message.role == "user")
        {
            return self
                .compaction_result_with_status(
                    conversation_id,
                    provider_id,
                    model,
                    AgentCompactionOutcome::NoEligibleMessages,
                    None,
                )
                .await;
        }
        let active_pdf = self.resolve_status_pdf(&detail).await;
        let preamble = active_pdf
            .as_ref()
            .map(build_system_prompt)
            .unwrap_or_else(|| self.fallback_system_prompt(&detail));
        let tool_tokens = self.agent_cache.tool_token_estimate();
        let overhead = estimate_request_overhead_tokens(&preamble, &Message::user(""), tool_tokens);
        let outcome = self
            .run_compaction(&store, &mut detail, &config, mode, overhead, None, None)
            .await?;
        let (outcome, compaction) = match outcome {
            CompactionOutcome::Compacted { compaction } => {
                (AgentCompactionOutcome::Compacted, Some(compaction))
            }
            CompactionOutcome::Skipped { .. } => (AgentCompactionOutcome::Skipped, None),
            CompactionOutcome::NoEligibleMessages => {
                (AgentCompactionOutcome::NoEligibleMessages, None)
            }
            CompactionOutcome::Busy => (AgentCompactionOutcome::Busy, None),
            CompactionOutcome::Cancelled => (AgentCompactionOutcome::Cancelled, None),
            CompactionOutcome::Failed => (AgentCompactionOutcome::Failed, None),
        };
        self.compaction_result_with_status(conversation_id, provider_id, model, outcome, compaction)
            .await
    }

    async fn compaction_result_with_status(
        &self,
        conversation_id: &str,
        provider_id: Option<&str>,
        model: Option<&str>,
        outcome: AgentCompactionOutcome,
        compaction: Option<AgentCompaction>,
    ) -> Result<AgentCompactionResult, AgentError> {
        let status = self
            .get_context_status(conversation_id, provider_id, model)
            .await?;
        let (reason, message) = compaction_explanation(outcome);
        Ok(AgentCompactionResult {
            outcome,
            compaction,
            reason,
            message,
            status,
        })
    }

    pub async fn search_memories(
        &self,
        query: &AgentMemorySearchQuery,
    ) -> Result<Vec<AgentMemorySearchHit>, AgentError> {
        Ok(self.storage.agent_search_memories(query).await?)
    }

    pub async fn list_memories(
        &self,
        query: &AgentMemoryListQuery,
    ) -> Result<Vec<AgentMemoryRecord>, AgentError> {
        Ok(self.storage.agent_list_memories(query).await?)
    }

    pub async fn delete_memory(&self, memory_id: &str) -> Result<bool, AgentError> {
        let memory_id = memory_id.trim();
        if memory_id.is_empty() {
            return Err(AgentError::validation("memoryId 不能为空"));
        }
        Ok(self.storage.agent_delete_memory(memory_id).await?)
    }

    pub async fn reset_memories(
        &self,
        scope: Option<AgentMemoryScope>,
        scope_id: Option<&str>,
    ) -> Result<u64, AgentError> {
        let scope_id = scope_id.map(str::trim).filter(|value| !value.is_empty());
        if matches!(
            scope,
            Some(AgentMemoryScope::Paper | AgentMemoryScope::Conversation)
        ) && scope_id.is_none()
        {
            return Err(AgentError::validation(
                "重置论文或对话记忆时必须提供 scopeId",
            ));
        }
        Ok(self.storage.agent_reset_memories(scope, scope_id).await?)
    }

    async fn context_provider(
        &self,
        provider_id: Option<&str>,
        model: Option<&str>,
    ) -> Result<AiProviderConfig, AgentError> {
        match self.active_provider(provider_id, model).await {
            Ok(config) => Ok(config),
            Err(error)
                if provider_id
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none()
                    && model
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .is_none() =>
            {
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    async fn resolve_status_pdf(&self, detail: &AgentConversationDetail) -> Option<IndexedPdf> {
        if detail.meta.paper_id.is_none() && detail.meta.attachment_id.is_none() {
            return None;
        }
        let context = AgentRunContext {
            paper_id: detail.meta.paper_id.clone(),
            attachment_id: detail.meta.attachment_id.clone(),
            ..AgentRunContext::default()
        };
        resolve_active_pdf(&self.pdf, &self.storage, &context)
            .await
            .ok()
    }

    async fn status_prompt_context(
        &self,
        detail: &AgentConversationDetail,
        active_pdf: Option<&IndexedPdf>,
        follow_ups_enabled: bool,
    ) -> (String, String) {
        if let Some(active_pdf) = active_pdf {
            return build_system_prefix_and_paper_context_with_follow_ups(
                active_pdf,
                follow_ups_enabled,
            );
        }
        (
            self.fallback_system_prompt(detail),
            conversation_workspace_summary(detail),
        )
    }

    fn fallback_system_prompt(&self, detail: &AgentConversationDetail) -> String {
        format!(
            "You are the embedded paper-reading agent inside DailyPaper. Answer only from the paper and its attachments, and state when evidence is unavailable.\nConversation ID: {}\nPaper ID: {}\nTitle: {}",
            detail.meta.conversation_id,
            detail.meta.paper_id.as_deref().unwrap_or("无"),
            detail.meta.title,
        )
    }

    pub async fn list_conversation_user_messages(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<AgentConversationUserMessage>, AgentError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(AgentError::validation("conversationId 不能为空"));
        }
        let detail = self.conversation_store().load(conversation_id).await?;
        Ok(conversation_user_messages(&detail))
    }

    pub async fn generate_follow_up_questions(
        &self,
        conversation_id: &str,
        message_id: &str,
        provider_id: Option<&str>,
        model: Option<&str>,
        language: Option<&str>,
    ) -> Result<Vec<String>, AgentError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(AgentError::validation("conversationId 不能为空"));
        }
        let message_id = message_id.trim();
        if message_id.is_empty() {
            return Err(AgentError::validation("messageId 不能为空"));
        }
        let follow_up_lock = self.post_turn_lock(conversation_id, message_id);
        let _guard = follow_up_lock.lock().await;
        let store = self.conversation_store();
        let detail = store.load(conversation_id).await?;
        let target_index = detail
            .messages
            .iter()
            .position(|message| message.id == message_id)
            .ok_or_else(|| AgentError::not_found("消息不存在"))?;
        if detail.messages[target_index].role != "assistant" {
            return Err(AgentError::validation("只能为 Agent 回复生成延伸问题"));
        }
        let features = self.storage.ai_features().await?;
        let want_questions = features.agent_follow_ups;
        let want_memory = features.agent_memory;
        if !want_questions && !want_memory {
            return Ok(Vec::new());
        }
        let existing =
            follow_up_questions_from_metadata(detail.messages[target_index].metadata.as_ref());
        let memory_done =
            post_turn_memory_extracted(detail.messages[target_index].metadata.as_ref());
        let questions_done =
            post_turn_questions_done(detail.messages[target_index].metadata.as_ref());
        let questions_complete = questions_done || !existing.is_empty();
        let need_questions = want_questions && !questions_complete;
        let need_memory = want_memory && !memory_done;
        if !need_questions && !need_memory {
            return Ok(existing);
        }
        let config = match self.active_provider(provider_id, model).await {
            Ok(config) => config,
            Err(error) if need_questions => return Err(error),
            Err(error) => {
                tracing::warn!("post-turn memory maintenance unavailable: {error}");
                return Ok(existing);
            }
        };
        let paper_info = match detail
            .meta
            .paper_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(paper_id) => self.storage.paper_pdf_info(paper_id).await.ok(),
            None => None,
        };
        let title = paper_info
            .as_ref()
            .map(|info| info.title.trim())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| detail.meta.title.trim());
        let context = FollowUpPaperContext {
            title,
            doi: paper_info.as_ref().map(|info| info.doi.as_str()),
            journal: paper_info.as_ref().map(|info| info.journal.as_str()),
        };
        let result = generate_post_turn_maintenance(
            &config,
            &detail,
            target_index,
            context,
            language,
            need_questions,
            need_memory,
        )
        .await;
        let questions = if need_questions && result.questions_completed {
            result
                .questions
                .into_iter()
                .take(MAX_FOLLOW_UP_QUESTIONS)
                .collect::<Vec<_>>()
        } else {
            existing.clone()
        };
        let questions_completed = need_questions && result.questions_completed;
        let questions_changed = questions_completed && !questions.is_empty();
        let mut memory_completed = false;
        if need_memory && result.memories_completed {
            match self
                .persist_maintenance_memories(&detail, target_index, &config, &result.memories)
                .await
            {
                Ok(true) => memory_completed = true,
                Ok(false) => {
                    tracing::warn!("post-turn memory candidates failed validation; retry later");
                }
                Err(error) => tracing::warn!("post-turn memory persistence failed: {error}"),
            }
        }
        if questions_changed || questions_completed || memory_completed {
            self.persist_post_turn_maintenance(
                conversation_id,
                message_id,
                questions_changed.then_some(questions.as_slice()),
                questions_completed,
                memory_completed,
            )
            .await?;
        }
        let questions = questions
            .into_iter()
            .take(MAX_FOLLOW_UP_QUESTIONS)
            .collect::<Vec<_>>();
        Ok(questions)
    }

    #[cfg(test)]
    async fn persist_follow_up_questions(
        &self,
        conversation_id: &str,
        message_id: &str,
        questions: &[String],
    ) -> Result<bool, AgentError> {
        self.persist_post_turn_maintenance(
            conversation_id,
            message_id,
            Some(questions),
            !questions.is_empty(),
            false,
        )
        .await
    }

    async fn persist_post_turn_maintenance(
        &self,
        conversation_id: &str,
        message_id: &str,
        questions: Option<&[String]>,
        questions_done: bool,
        memory_extracted: bool,
    ) -> Result<bool, AgentError> {
        let _guard = self.conversation_writes.lock().await;
        let store = self.conversation_store();
        if !store.exists(conversation_id).await? {
            return Ok(false);
        }
        let mut detail = store.load(conversation_id).await?;
        let Some(message) = detail
            .messages
            .iter_mut()
            .find(|message| message.id == message_id && message.role == "assistant")
        else {
            return Ok(false);
        };
        let mut changed = false;
        if let Some(questions) = questions {
            changed |= set_follow_up_questions(message, questions);
        }
        if questions_done {
            changed |= set_post_turn_questions_done(message);
        }
        if memory_extracted {
            changed |= set_post_turn_memory_extracted(message);
        }
        if !changed {
            return Ok(true);
        }
        store.append_message(conversation_id, message).await?;
        if let Err(error) = store.seal_active(conversation_id).await {
            tracing::warn!("agent conversation compression failed: {error}");
        }
        Ok(true)
    }

    async fn persist_maintenance_memories(
        &self,
        detail: &AgentConversationDetail,
        target_index: usize,
        config: &AiProviderConfig,
        candidates: &[MaintenanceMemoryCandidate],
    ) -> Result<bool, AgentError> {
        if candidates.is_empty() {
            return Ok(true);
        }
        let target = detail
            .messages
            .get(target_index)
            .filter(|message| message.role == "assistant")
            .ok_or_else(|| AgentError::not_found("消息不存在"))?;
        let active_pdf = if candidates
            .iter()
            .any(|candidate| candidate.scope == AgentMemoryScope::Paper)
        {
            self.resolve_status_pdf(detail).await
        } else {
            None
        };
        let allowed_attachment_ids = if candidates
            .iter()
            .any(|candidate| candidate.scope == AgentMemoryScope::Paper)
        {
            let paper_id = detail
                .meta
                .paper_id
                .as_deref()
                .or_else(|| active_pdf.as_ref().and_then(|pdf| pdf.paper_id.as_deref()));
            match paper_id {
                Some(paper_id) => self
                    .storage
                    .library_attachments_for_paper(paper_id)
                    .await?
                    .into_iter()
                    .map(|attachment| attachment.id)
                    .collect::<Vec<_>>(),
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let mut all_valid = true;
        for candidate in candidates {
            let Some(input) = build_maintenance_memory_input(
                detail,
                target_index,
                active_pdf.as_ref(),
                &allowed_attachment_ids,
                config,
                candidate,
            ) else {
                all_valid = false;
                tracing::warn!(
                    conversation_id = %detail.meta.conversation_id,
                    message_id = %target.id,
                    "maintenance memory candidate failed source validation"
                );
                continue;
            };
            self.storage.agent_upsert_memory(&input).await?;
        }
        Ok(all_valid)
    }

    pub async fn rename_conversation(
        &self,
        conversation_id: &str,
        title: &str,
    ) -> Result<AgentConversationDetail, AgentError> {
        let _guard = self.conversation_writes.lock().await;
        let store = self.conversation_store();
        let detail = store.rename(conversation_id, title).await?;
        sync_conversation_index(&self.storage, &detail).await?;
        Ok(detail)
    }

    pub async fn delete_conversation(&self, conversation_id: &str) -> Result<(), AgentError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(AgentError::validation("conversationId 不能为空"));
        }
        let store = self.conversation_store();
        store.conversation_path(conversation_id)?;
        {
            let runs = self.runs.lock().unwrap_or_else(|error| error.into_inner());
            for run in runs.values() {
                if run.conversation_id == conversation_id {
                    let _ = run.cancel.send(true);
                }
            }
        }
        let _guard = self.conversation_writes.lock().await;
        store.delete(conversation_id).await?;
        self.artifact_store()
            .delete_conversation(conversation_id)
            .await?;
        if let Err(error) = self
            .storage
            .agent_cleanup_conversation_memories(conversation_id)
            .await
        {
            tracing::warn!(
                conversation_id = %conversation_id,
                "cleanup conversation memories failed: {error}"
            );
        }
        self.storage
            .agent_delete_conversation(conversation_id)
            .await?;
        if let Err(error) = self
            .storage
            .discard_pending_agent_annotations(conversation_id)
            .await
        {
            tracing::warn!("discarding pending agent annotations failed: {error}");
        }
        Ok(())
    }

    pub async fn search_conversations(
        &self,
        query: &str,
        paper_id: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<AgentSearchHit>, AgentError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let store = self.conversation_store();
        ensure_search_index_ready(&self.storage, &store).await?;
        let limit = limit.unwrap_or(30).clamp(1, MAX_SEARCH_LIMIT);
        let paper_id = paper_id.map(str::trim).filter(|value| !value.is_empty());
        Ok(self
            .storage
            .agent_search_messages(query, paper_id, limit)
            .await?)
    }

    pub async fn resolve_annotations(
        &self,
        paper_id: &str,
        action: &str,
        annotation_ids: Option<&[String]>,
        conversation_id: Option<&str>,
    ) -> Result<Vec<PdfAnnotation>, AgentError> {
        let _guard = self.conversation_writes.lock().await;
        let fallback_conversation_id = conversation_id
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let resolved = self
            .storage
            .resolve_agent_annotations(paper_id, action, annotation_ids, fallback_conversation_id)
            .await?;
        let status = match resolved.first() {
            Some(annotation) => annotation.status.clone(),
            None => match action.trim() {
                "keep" => "confirmed".to_owned(),
                "discard" => "discarded".to_owned(),
                _ => return Ok(resolved),
            },
        };
        let mut ids_by_conversation: HashMap<String, HashSet<String>> = HashMap::new();
        for annotation in &resolved {
            let target_conversation = annotation
                .conversation_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .or(fallback_conversation_id);
            if let Some(target_conversation) = target_conversation {
                ids_by_conversation
                    .entry(target_conversation.to_owned())
                    .or_default()
                    .insert(annotation.id.clone());
            }
        }
        if let (Some(ids), Some(fallback_conversation_id)) =
            (annotation_ids, fallback_conversation_id)
        {
            let target_ids = ids_by_conversation
                .entry(fallback_conversation_id.to_owned())
                .or_default();
            for id in ids {
                let id = id.trim();
                if !id.is_empty() {
                    target_ids.insert(id.to_owned());
                }
            }
        }
        for (target_conversation, annotation_ids) in ids_by_conversation {
            if annotation_ids.is_empty() {
                continue;
            }
            self.persist_annotation_resolution(&target_conversation, &annotation_ids, &status)
                .await?;
        }
        Ok(resolved)
    }

    async fn reconcile_annotation_resolutions(
        &self,
        conversation_id: &str,
        initial: AgentConversationDetail,
    ) -> Result<AgentConversationDetail, AgentError> {
        if !initial.messages.iter().any(message_has_pending_highlight) {
            return Ok(initial);
        }
        let Some(paper_id) = initial
            .meta
            .paper_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return Ok(initial);
        };
        let annotations = match self
            .storage
            .list_annotations_filtered(paper_id, None, true)
            .await
        {
            Ok(annotations) => annotations,
            Err(error) => {
                tracing::warn!("agent conversation annotation lookup failed: {error}");
                return Ok(initial);
            }
        };
        let mut ids_by_status: HashMap<String, HashSet<String>> = HashMap::new();
        for annotation in annotations {
            if annotation.status != "confirmed" && annotation.status != "discarded" {
                continue;
            }
            ids_by_status
                .entry(annotation.status)
                .or_default()
                .insert(annotation.id);
        }
        if ids_by_status.is_empty() {
            return Ok(initial);
        }

        let _guard = self.conversation_writes.lock().await;
        let store = self.conversation_store();
        let mut detail = store.load(conversation_id).await?;
        let mut updated_messages = Vec::new();
        for message in &mut detail.messages {
            let mut changed = false;
            for (status, annotation_ids) in &ids_by_status {
                changed |= update_message_annotation_status(message, annotation_ids, status);
            }
            if changed {
                updated_messages.push(message.clone());
            }
        }
        if updated_messages.is_empty() {
            return Ok(detail);
        }
        for message in &updated_messages {
            store.append_message(conversation_id, message).await?;
        }
        detail.meta.updated_at = utc_now_rfc3339();
        store.append_meta(&detail.meta).await?;
        if let Err(error) = store.seal_active(conversation_id).await {
            tracing::warn!("agent conversation compression failed: {error}");
        }
        if let Err(error) = sync_conversation_index(&self.storage, &detail).await {
            tracing::warn!("agent conversation search index sync failed: {error}");
        }
        Ok(detail)
    }

    async fn persist_annotation_resolution(
        &self,
        conversation_id: &str,
        annotation_ids: &HashSet<String>,
        status: &str,
    ) -> Result<bool, AgentError> {
        let store = self.conversation_store();
        let mut detail = match store.load(conversation_id).await {
            Ok(detail) => detail,
            Err(AgentError::NotFound(_)) => return Ok(false),
            Err(error) => return Err(error),
        };
        let mut updated_messages = Vec::new();
        for message in &mut detail.messages {
            if update_message_annotation_status(message, annotation_ids, status) {
                updated_messages.push(message.clone());
            }
        }
        if updated_messages.is_empty() {
            return Ok(false);
        }
        for message in &updated_messages {
            store.append_message(conversation_id, message).await?;
        }
        detail.meta.updated_at = utc_now_rfc3339();
        store.append_meta(&detail.meta).await?;
        if let Err(error) = store.seal_active(conversation_id).await {
            tracing::warn!("agent conversation compression failed: {error}");
        }
        if let Err(error) = sync_conversation_index(&self.storage, &detail).await {
            tracing::warn!("agent conversation search index sync failed: {error}");
        }
        Ok(true)
    }

    fn emit_error(emit: &Arc<dyn Fn(AgentStreamChunk) + Send + Sync>, error: &AgentError) {
        emit(AgentStreamChunk::Error {
            error_text: error.to_string(),
            category: Some(error.category().to_owned()),
            usage: None,
            created_at: None,
            duration_ms: None,
            model: None,
            step_count: None,
            tool_call_count: None,
        });
    }

    fn emit_cancelled(emit: &Arc<dyn Fn(AgentStreamChunk) + Send + Sync>) {
        emit(AgentStreamChunk::Finish {
            message_id: None,
            finish_reason: Some("cancelled".to_owned()),
            usage: None,
            created_at: None,
            duration_ms: None,
            model: None,
            step_count: None,
            tool_call_count: None,
            follow_up_questions: None,
        });
    }

    async fn active_provider(
        &self,
        provider_id: Option<&str>,
        requested_model: Option<&str>,
    ) -> Result<AiProviderConfig, AgentError> {
        let provider_id = provider_id.map(str::trim).filter(|value| !value.is_empty());
        let secret = match provider_id {
            Some(provider_id) => self
                .storage
                .get_private_ai_provider(provider_id)
                .await
                .map_err(|error| match error {
                    StorageError::InvalidValue(_) => {
                        AgentError::validation("所选 AI Provider 不存在或不可用")
                    }
                    other => AgentError::from(other),
                })?,
            None => self
                .storage
                .get_active_ai_provider()
                .await?
                .ok_or_else(|| AgentError::validation("请先在“设置”中配置 AI Provider"))?,
        };
        let requested_model = requested_model
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let model = match requested_model {
            Some(requested) => {
                let available = if secret.models.is_empty() {
                    std::slice::from_ref(&secret.model)
                } else {
                    secret.models.as_slice()
                };
                if requested != secret.model && !available.iter().any(|item| item == requested) {
                    return Err(AgentError::validation(
                        "所选模型不在当前 Provider 的模型列表中",
                    ));
                }
                requested.to_owned()
            }
            None => secret.model.clone(),
        };
        let provider_type = AiProviderType::parse(&secret.provider_type)
            .map_err(|error| AgentError::validation(error.message))?;
        let (context_window, max_output_tokens) = secret
            .model_specs
            .iter()
            .find(|spec| spec.id.trim() == model)
            .map(|spec| (spec.context_window, spec.max_output_tokens))
            .unwrap_or((None, None));
        let config = AiProviderConfig::new(provider_type, secret.base_url, model, secret.api_key)
            .with_limits(context_window, max_output_tokens);
        config.validate()?;
        Ok(config)
    }

    async fn collect_prompt_images(
        &self,
        conversation_id: &str,
        message: &mut AgentStoredMessage,
        context: &AgentRunContext,
        artifacts: &ArtifactStore,
    ) -> Result<Vec<AgentPromptImage>, AgentError> {
        let mut images = Vec::new();
        let mut snapshot_artifact_id: Option<String> = None;
        if let Some(snapshot) = context
            .snapshot
            .as_ref()
            .filter(|snapshot| !snapshot.data.trim().is_empty())
        {
            let (bytes, detected_media_type) =
                decode_base64_image(&snapshot.data).map_err(AgentError::Validation)?;
            let media_type = snapshot
                .media_type
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .or(detected_media_type.as_deref())
                .unwrap_or("image/png");
            let artifact = artifacts
                .save_bytes(
                    conversation_id,
                    &bytes,
                    media_type,
                    snapshot.width,
                    snapshot.height,
                )
                .await?;
            snapshot_artifact_id = Some(artifact.artifact_id.clone());
            if !is_svg_media_type(&artifact.media_type) {
                images.push(AgentPromptImage {
                    data_base64: encode_base64(&bytes),
                    media_type: artifact.media_type.clone(),
                    label: snapshot
                        .page_index
                        .map(|page| format!("Page {} snapshot", page + 1)),
                });
            }
            let file_part = json!({
                "type": "file",
                "mediaType": artifact.media_type,
                "filename": artifact.file_name,
                "artifactId": artifact.artifact_id,
            });
            let exists = message.parts.iter().any(|part| {
                part.get("type").and_then(Value::as_str) == Some("file")
                    && part.get("artifactId").and_then(Value::as_str)
                        == Some(artifact.artifact_id.as_str())
            });
            if !exists {
                message.parts.push(file_part);
            }
        }

        let mut cleaned_parts = Vec::with_capacity(message.parts.len());
        for part in std::mem::take(&mut message.parts) {
            if part.get("type").and_then(Value::as_str) == Some("file") {
                if let Some(artifact_id) = part
                    .get("artifactId")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                {
                    let hint = part.get("filename").and_then(Value::as_str);
                    let mut resolved_media_type = part
                        .get("mediaType")
                        .and_then(Value::as_str)
                        .unwrap_or("image/png")
                        .to_owned();
                    if snapshot_artifact_id.as_deref() != Some(artifact_id.as_str())
                        && let Ok((bytes, media_type)) =
                            artifacts.read(conversation_id, &artifact_id, hint).await
                    {
                        resolved_media_type = media_type.clone();
                        if !is_svg_media_type(&media_type) {
                            images.push(AgentPromptImage {
                                data_base64: encode_base64(&bytes),
                                media_type,
                                label: hint.map(ToOwned::to_owned),
                            });
                        }
                    }
                    cleaned_parts.push(json!({
                        "type": "file",
                        "mediaType": resolved_media_type,
                        "filename": part.get("filename").and_then(Value::as_str),
                        "artifactId": artifact_id,
                    }));
                    continue;
                }
                let inline = part
                    .get("url")
                    .and_then(Value::as_str)
                    .filter(|value| value.starts_with("data:"))
                    .or_else(|| {
                        part.get("data")
                            .and_then(Value::as_str)
                            .filter(|value| !value.trim().is_empty())
                    })
                    .map(ToOwned::to_owned);
                if let Some(raw) = inline
                    && let Ok((bytes, detected_media_type)) = decode_base64_image(&raw)
                {
                    let media_type = part
                        .get("mediaType")
                        .and_then(Value::as_str)
                        .or(detected_media_type.as_deref())
                        .unwrap_or("image/png");
                    if let Ok(artifact) = artifacts
                        .save_bytes(conversation_id, &bytes, media_type, None, None)
                        .await
                    {
                        if !is_svg_media_type(&artifact.media_type) {
                            images.push(AgentPromptImage {
                                data_base64: encode_base64(&bytes),
                                media_type: artifact.media_type.clone(),
                                label: part
                                    .get("filename")
                                    .and_then(Value::as_str)
                                    .map(ToOwned::to_owned),
                            });
                        }
                        cleaned_parts.push(json!({
                            "type": "file",
                            "mediaType": artifact.media_type,
                            "filename": artifact.file_name,
                            "artifactId": artifact.artifact_id,
                        }));
                        continue;
                    }
                }
            }
            cleaned_parts.push(part);
        }
        message.parts = sanitize_parts(&cleaned_parts);
        Ok(images)
    }

    #[cfg(test)]
    async fn maybe_compact(
        &self,
        store: &ConversationStore,
        detail: &mut AgentConversationDetail,
        config: &AiProviderConfig,
    ) -> Result<(), AgentError> {
        self.maybe_compact_with_cancel(store, detail, config, 0, None)
            .await
    }

    #[cfg(test)]
    async fn maybe_compact_with_cancel(
        &self,
        store: &ConversationStore,
        detail: &mut AgentConversationDetail,
        config: &AiProviderConfig,
        overhead_tokens: u64,
        cancel: Option<&watch::Receiver<bool>>,
    ) -> Result<(), AgentError> {
        self.run_compaction(
            store,
            detail,
            config,
            CompactionMode::Auto,
            overhead_tokens,
            cancel,
            None,
        )
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_compaction(
        &self,
        store: &ConversationStore,
        detail: &mut AgentConversationDetail,
        config: &AiProviderConfig,
        mode: CompactionMode,
        overhead_tokens: u64,
        cancel: Option<&watch::Receiver<bool>>,
        emit: Option<&Arc<dyn Fn(AgentStreamChunk) + Send + Sync>>,
    ) -> Result<CompactionOutcome, AgentError> {
        let cancel_receiver = cancel.cloned();
        {
            let mut acquire_write = Box::pin(self.conversation_writes.lock());
            let write_guard = if let Some(mut receiver) = cancel_receiver.clone() {
                loop {
                    if *receiver.borrow() {
                        return Ok(CompactionOutcome::Cancelled);
                    }
                    tokio::select! {
                        biased;
                        changed = receiver.changed() => {
                            if changed.is_err() || *receiver.borrow() {
                                return Ok(CompactionOutcome::Cancelled);
                            }
                        }
                        guard = &mut acquire_write => break guard,
                    }
                }
            } else {
                acquire_write.await
            };
            drop(write_guard);
        }
        if cancel_receiver
            .as_ref()
            .is_some_and(|receiver| *receiver.borrow())
        {
            return Ok(CompactionOutcome::Cancelled);
        }
        let _status_guard = CompactionStatusGuard::acquire(
            &self.compacting_conversations,
            &detail.meta.conversation_id,
        );

        let mut request = CompactionRequest::new(
            &detail.meta.conversation_id,
            &detail.messages,
            latest_compaction(detail),
            config,
            mode,
        )
        .with_overhead_tokens(overhead_tokens)
        .with_protect_pending_user_message(mode != CompactionMode::Manual);
        if let Some(receiver) = cancel_receiver.clone() {
            request = request.with_cancel(receiver);
        }
        let engine = CompactionEngine::new();
        let plan = engine.plan(&request);
        let outcome = engine.compact(store, request).await?;
        if let CompactionOutcome::Compacted { compaction } = &outcome {
            let _write_guard = self.conversation_writes.lock().await;
            if store.exists(&detail.meta.conversation_id).await? {
                detail.compactions.push(compaction.clone());
                if compaction.created_at > detail.meta.updated_at {
                    detail.meta.updated_at = compaction.created_at.clone();
                }
                detail.meta.compacted_at = Some(compaction.created_at.clone());
                store.append_meta(&detail.meta).await?;
            }
            if let Some(emit) = emit {
                emit(AgentStreamChunk::CompactionStart {
                    conversation_id: detail.meta.conversation_id.clone(),
                    mode: match mode {
                        CompactionMode::Auto => "auto",
                        CompactionMode::Manual => "manual",
                        CompactionMode::Overflow => "overflow",
                    }
                    .to_owned(),
                    up_to_index: Some(plan.cutoff),
                    token_before: Some(plan.used_tokens),
                });
                emit(AgentStreamChunk::CompactionEnd {
                    conversation_id: detail.meta.conversation_id.clone(),
                    compaction: compaction.clone(),
                });
            }
        }
        Ok(outcome)
    }

    pub async fn run(
        &self,
        request: AgentRunRequest,
        emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync>,
    ) -> Result<(), AgentError> {
        let mut user_message = request
            .message
            .clone()
            .or_else(|| {
                request
                    .messages
                    .iter()
                    .rev()
                    .find(|message| message.role == "user")
                    .cloned()
            })
            .ok_or_else(|| AgentError::validation("缺少用户消息"))?;
        let question = user_question_text(&user_message);
        if question.trim().is_empty() {
            return Err(AgentError::validation("用户问题不能为空"));
        }
        if user_message.id.trim().is_empty() {
            user_message.id = unique_id("user");
        }
        if user_message.role.trim().is_empty() {
            user_message.role = "user".to_owned();
        }
        if user_message.created_at.as_deref().is_none_or(str::is_empty) {
            user_message.created_at = Some(utc_now_rfc3339());
        }

        let store = self.conversation_store();
        let artifacts = self.artifact_store();
        let requested_conversation_id = request
            .conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let conversation_id = requested_conversation_id
            .clone()
            .unwrap_or_else(|| unique_id("conversation"));
        let run_id = unique_id("run");
        let (cancel_sender, mut cancel_receiver) = watch::channel(false);
        self.runs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                run_id.clone(),
                ActiveRun {
                    conversation_id: conversation_id.clone(),
                    cancel: cancel_sender,
                },
            );
        let _guard = RunGuard {
            runs: &self.runs,
            snapshots: &self.snapshots,
            run_id: run_id.clone(),
        };
        emit(AgentStreamChunk::RunStart {
            run_id: run_id.clone(),
            conversation_id: conversation_id.clone(),
        });
        let conversation_run_lock = self.conversation_run_lock(&conversation_id);
        let mut acquire_run_lock = Box::pin(conversation_run_lock.lock_owned());
        let _conversation_run_guard = loop {
            if *cancel_receiver.borrow() {
                Self::emit_cancelled(&emit);
                return Ok(());
            }
            tokio::select! {
                biased;
                changed = cancel_receiver.changed() => {
                    if changed.is_err() || *cancel_receiver.borrow() {
                        Self::emit_cancelled(&emit);
                        return Ok(());
                    }
                }
                guard = &mut acquire_run_lock => break guard,
            }
        };
        if *cancel_receiver.borrow() {
            Self::emit_cancelled(&emit);
            return Ok(());
        }
        let existing_detail = if requested_conversation_id.is_some() {
            match store.load(&conversation_id).await {
                Ok(detail) => Some(detail),
                Err(_) if *cancel_receiver.borrow() => {
                    Self::emit_cancelled(&emit);
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };

        let active_pdf = match resolve_active_pdf(&self.pdf, &self.storage, &request.context).await
        {
            Ok(active) => active,
            Err(error) => {
                Self::emit_error(&emit, &error);
                return Ok(());
            }
        };
        let paper_id = active_pdf
            .paper_id
            .clone()
            .or_else(|| request.context.paper_id.clone());
        let attachment_id = active_pdf
            .attachment_id
            .clone()
            .or_else(|| request.context.attachment_id.clone());

        if let Some(detail) = existing_detail.as_ref()
            && let (Some(existing_paper), Some(current_paper)) =
                (detail.meta.paper_id.as_deref(), paper_id.as_deref())
            && !existing_paper.trim().is_empty()
            && existing_paper != current_paper
        {
            let error = AgentError::validation("该对话属于另一篇论文，请新建对话");
            Self::emit_error(&emit, &error);
            return Ok(());
        }
        let config = match self
            .active_provider(request.provider_id.as_deref(), request.model.as_deref())
            .await
        {
            Ok(config) => config,
            Err(error) => {
                Self::emit_error(&emit, &error);
                return Ok(());
            }
        };
        let features = match self.storage.ai_features().await {
            Ok(features) => features,
            Err(error) => {
                Self::emit_error(&emit, &AgentError::Storage(error));
                return Ok(());
            }
        };
        let agent = match self.agent_cache.agent_for(&config) {
            Ok(agent) => agent,
            Err(error) => {
                Self::emit_error(&emit, &AgentError::Ai(error));
                return Ok(());
            }
        };
        let references = match paper_references(&self.storage, paper_id.as_deref()).await {
            Ok(references) => references,
            Err(error) => {
                Self::emit_error(&emit, &error);
                return Ok(());
            }
        };
        let prompt_images = match self
            .collect_prompt_images(
                &conversation_id,
                &mut user_message,
                &request.context,
                &artifacts,
            )
            .await
        {
            Ok(images) => images,
            Err(error) => {
                Self::emit_error(&emit, &error);
                return Ok(());
            }
        };
        let (system_prefix, paper_workspace) =
            build_system_prefix_and_paper_context_with_follow_ups(
                &active_pdf,
                features.agent_follow_ups,
            );
        let preamble = format!("{system_prefix}\n\n{paper_workspace}");
        let base_user_prompt = build_user_prompt(
            &question,
            &request.context,
            &active_pdf,
            &prompt_images,
            references.len(),
        );
        let budget_policy = BudgetPolicy::from_config(&config);
        let active_tools = active_tools_for_run(
            self.agent_cache.tool_names(),
            features.agent_memory,
            &question,
        );
        let tool_tokens = self
            .agent_cache
            .tool_token_estimate_for(active_tools.as_deref());
        let memory_query = if features.agent_memory {
            memory_recall_query(
                &question,
                &active_pdf,
                existing_detail.as_ref(),
                &request.context,
            )
        } else {
            String::new()
        };
        let mut recalled_memories = Vec::new();
        let memory_block = if features.agent_memory && !memory_query.is_empty() {
            let search_query = AgentMemorySearchQuery {
                query: memory_query.clone(),
                scopes: vec![
                    AgentMemoryScope::User,
                    AgentMemoryScope::Paper,
                    AgentMemoryScope::Conversation,
                ],
                paper_id: paper_id.clone(),
                conversation_id: Some(conversation_id.clone()),
                limit: usize::try_from(budget_policy.max_memory_items)
                    .unwrap_or(8)
                    .max(1),
                ..AgentMemorySearchQuery::default()
            };
            match self.storage.agent_search_memories(&search_query).await {
                Ok(hits) => {
                    let records = hits.into_iter().map(|hit| hit.memory).collect::<Vec<_>>();
                    match build_memory_context(&records, budget_policy.memory_budget) {
                        Some(block) => {
                            let used = block.memory_ids.iter().cloned().collect::<HashSet<_>>();
                            recalled_memories = records
                                .into_iter()
                                .filter(|record| used.contains(&record.id))
                                .collect();
                            Some(block)
                        }
                        None => None,
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        conversation_id = %conversation_id,
                        "agent memory recall failed: {error}"
                    );
                    None
                }
            }
        } else {
            None
        };
        let memory_content = memory_block.as_ref().map(|block| block.content.as_str());
        let used_memory_ids = memory_block
            .as_ref()
            .map(|block| block.memory_ids.clone())
            .unwrap_or_default();
        let usage_anchor = Arc::new(Mutex::new(UsageAnchor::default()));
        let default_page_index = request
            .context
            .page_index
            .unwrap_or(0)
            .min(active_pdf.page_count().saturating_sub(1));
        let read_cache =
            prewarm_cache_for_attachment(existing_detail.as_ref(), &active_pdf, default_page_index);

        let now = utc_now_rfc3339();
        let is_new_conversation = existing_detail.is_none();
        let mut detail = existing_detail.unwrap_or_else(|| AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: conversation_id.clone(),
                paper_id: paper_id.clone(),
                attachment_id: attachment_id.clone(),
                title: truncate_chars(question.trim(), 48),
                created_at: now.clone(),
                updated_at: now.clone(),
                message_count: 0,
                compacted_at: None,
            },
            messages: Vec::new(),
            compactions: Vec::new(),
        });
        if detail.meta.paper_id.is_none() {
            detail.meta.paper_id = paper_id.clone();
        }
        if detail.meta.attachment_id.is_none() {
            detail.meta.attachment_id = attachment_id.clone();
        }
        if detail.meta.title.trim().is_empty() {
            detail.meta.title = truncate_chars(question.trim(), 48);
        }
        let pinned_state = pinned_state_summary(&detail, &question, &budget_policy);
        let user_prompt = build_user_prompt_with_pinned_state(
            &question,
            &request.context,
            &active_pdf,
            &prompt_images,
            references.len(),
            Some(&pinned_state),
        );
        let prompt = build_prompt_message_with_memory(&user_prompt, &prompt_images, memory_content);
        let request_overhead = estimate_request_overhead_tokens(&preamble, &prompt, tool_tokens);
        set_user_model_prompt(&mut user_message, &user_prompt);
        let history_budget = ContextManager::new(budget_policy, UsageAnchor::default())
            .raw_history_budget_for_raw_overhead(request_overhead);
        let run_started = Instant::now();
        if !is_new_conversation && features.agent_auto_compact {
            if let Err(error) = self
                .run_compaction(
                    &store,
                    &mut detail,
                    &config,
                    CompactionMode::Auto,
                    request_overhead,
                    Some(&cancel_receiver),
                    Some(&emit),
                )
                .await
            {
                tracing::warn!("agent conversation compaction failed: {error}");
            }
            if *cancel_receiver.borrow() {
                Self::emit_cancelled(&emit);
                return Ok(());
            }
        }
        let mut conversation_persisted = true;
        {
            let _write_guard = self.conversation_writes.lock().await;
            if is_new_conversation {
                store.create(&detail.meta).await?;
            } else if !store.exists(&conversation_id).await? {
                conversation_persisted = false;
            }
            if conversation_persisted
                && !detail
                    .messages
                    .iter()
                    .any(|message| message.id == user_message.id)
            {
                if let Err(error) = store.append_message(&conversation_id, &user_message).await {
                    if is_new_conversation
                        && let Ok(path) = store.conversation_path(&conversation_id)
                    {
                        let _ = tokio::fs::remove_file(path).await;
                    }
                    Self::emit_error(&emit, &error);
                    return Ok(());
                }
                detail.messages.push(user_message.clone());
            }
        }
        if !conversation_persisted {
            Self::emit_cancelled(&emit);
            return Ok(());
        }
        detail.meta.message_count = u32::try_from(detail.messages.len()).unwrap_or(u32::MAX);
        detail.meta.updated_at = utc_now_rfc3339();

        if features.agent_memory && !used_memory_ids.is_empty() {
            if let Err(error) = self
                .storage
                .agent_record_memory_recall(&used_memory_ids)
                .await
            {
                tracing::warn!("agent memory recall record failed: {error}");
            }
            let mut event = ContextEvent::new(ContextEventKind::MemoryRecalled);
            event.message_ids = vec![user_message.id.clone()];
            event.payload = Some(json!({
                "query": memory_query,
                "memoryIds": used_memory_ids,
                "paperId": paper_id,
                "conversationId": conversation_id,
            }));
            append_context_event_best_effort(&store, &conversation_id, &event).await;
        }
        let mut pinned_event = ContextEvent::new(ContextEventKind::PinnedState);
        pinned_event.message_ids = vec![user_message.id.clone()];
        pinned_event.payload = Some(json!({
            "summary": pinned_state.clone(),
        }));
        append_context_event_best_effort(&store, &conversation_id, &pinned_event).await;

        let history = history_messages_with_budget(&detail, Some(&user_message.id), history_budget);
        let mut context_history = history.clone();
        let anchor = usage_anchor
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        emit(AgentStreamChunk::ContextStatus {
            status: project_context_status(
                &detail,
                &config,
                &budget_policy,
                &anchor,
                &system_prefix,
                &paper_workspace,
                &history,
                memory_content,
                &base_user_prompt,
                tool_tokens,
                features.agent_memory,
                &used_memory_ids,
                false,
                None,
            ),
        });
        let reasoning = request.reasoning;
        let use_cache_retention = config.supports_prompt_cache_retention();
        let max_tokens = effective_max_tokens(&config, budget_policy);
        let sink = Arc::new(RunEventSink::new(Arc::clone(&emit)));
        let run_ledger = Arc::new(RunLedger::new());
        let runtime = Arc::new(ToolRuntime {
            storage: Arc::clone(&self.storage),
            pdf: Arc::clone(&self.pdf),
            artifacts,
            conversation_store: store.clone(),
            active_pdf: active_pdf.clone(),
            references,
            conversation_id: conversation_id.clone(),
            run_id: run_id.clone(),
            default_page_index,
            allow_highlight: user_requests_highlight(&question),
            allow_update_annotation: user_requests_annotation_update(&question),
            allow_delete_annotation: user_requests_annotation_delete(&question),
            literature_search: self.literature_search.clone(),
            context: request.context.clone(),
            emit: sink.emitter(),
            snapshots: Arc::clone(&self.snapshots),
            cancel: cancel_receiver.clone(),
            read_cache,
            figure_locations: Arc::new(Mutex::new(None)),
            sections_cache: Arc::new(Mutex::new(None)),
            run_ledger: Arc::clone(&run_ledger),
            tool_result_inline_limit: usize::try_from(budget_policy.inline_tool_result_limit)
                .unwrap_or(4_000),
            memory_enabled: features.agent_memory,
            user_message_id: user_message.id.clone(),
        });
        let runtime_scope: Arc<dyn std::any::Any + Send + Sync> = runtime.clone();
        let mut output = execute_agent_run_with_context(
            agent.clone(),
            ToolContext::new().with_scope(runtime_scope),
            &preamble,
            RunContextBudget {
                policy: budget_policy,
                tool_tokens,
                usage_anchor: Arc::clone(&usage_anchor),
                active_tools: active_tools.clone(),
            },
            history.clone(),
            prompt.clone(),
            reasoning,
            use_cache_retention,
            max_tokens,
            &conversation_id,
            &run_id,
            Arc::clone(&sink),
            cancel_receiver.clone(),
        )
        .await;
        let mut overflow_recovery = OverflowRecoveryState::new();
        let overflow_kind = output
            .error
            .as_ref()
            .and_then(|error| match error {
                AgentError::Ai(error) => Some(error),
                _ => None,
            })
            .and_then(|error| overflow_recovery.take_recovery(error));
        if let Some(kind) = overflow_kind {
            tracing::warn!(
                conversation_id = %conversation_id,
                run_id = %run_id,
                kind = ?kind,
                "agent context overflow; applying one recovery attempt"
            );
            let mut event = ContextEvent::new(ContextEventKind::ContextOverflow);
            event.message_ids = vec![user_message.id.clone()];
            event.payload = Some(json!({
                "kind": format!("{kind:?}"),
                "runId": run_id,
                "conversationId": conversation_id,
            }));
            append_context_event_best_effort(&store, &conversation_id, &event).await;
            usage_anchor
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .record_overflow();
            let recovery_overhead = estimate_request_overhead_tokens(
                &preamble,
                &prompt,
                tool_tokens.saturating_add(tool_tokens.min(1_024)),
            );
            if let Err(error) = self
                .run_compaction(
                    &store,
                    &mut detail,
                    &config,
                    CompactionMode::Overflow,
                    recovery_overhead,
                    Some(&cancel_receiver),
                    Some(&emit),
                )
                .await
            {
                tracing::warn!("agent overflow compaction failed: {error}");
            }
            let anchor = usage_anchor
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone();
            let retry_budget = ContextManager::new(budget_policy, anchor.clone())
                .raw_history_budget_for_raw_overhead(request_overhead);
            let retry_history =
                history_messages_with_budget(&detail, Some(&user_message.id), retry_budget);
            context_history = retry_history.clone();
            emit(AgentStreamChunk::ContextStatus {
                status: project_context_status(
                    &detail,
                    &config,
                    &budget_policy,
                    &anchor,
                    &system_prefix,
                    &paper_workspace,
                    &retry_history,
                    memory_content,
                    &base_user_prompt,
                    tool_tokens,
                    features.agent_memory,
                    &used_memory_ids,
                    false,
                    None,
                ),
            });
            let retry_max_tokens = shrink_output_tokens(max_tokens, config.context_window);
            run_ledger.begin_recovery();
            let retry_runtime_scope: Arc<dyn std::any::Any + Send + Sync> = runtime;
            output = execute_agent_run_with_context(
                agent,
                ToolContext::new().with_scope(retry_runtime_scope),
                &preamble,
                RunContextBudget {
                    policy: budget_policy,
                    tool_tokens,
                    usage_anchor: Arc::clone(&usage_anchor),
                    active_tools: active_tools.clone(),
                },
                retry_history,
                prompt,
                reasoning,
                use_cache_retention,
                retry_max_tokens,
                &conversation_id,
                &run_id,
                Arc::clone(&sink),
                cancel_receiver,
            )
            .await;
        }
        let duration_ms = u64::try_from(run_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let finished_at = utc_now_rfc3339();
        apply_run_telemetry(
            &mut output.message,
            &output.usage,
            &output.finish_reason,
            &config.model,
            &finished_at,
            duration_ms,
            output.step_count,
            output.tool_call_count,
        );
        let actual_prompt_tokens = usage_prompt_tokens(&output.usage);
        let anchor = usage_anchor
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let final_status = project_context_status(
            &detail,
            &config,
            &budget_policy,
            &anchor,
            &system_prefix,
            &paper_workspace,
            &context_history,
            memory_content,
            &base_user_prompt,
            tool_tokens,
            features.agent_memory,
            &used_memory_ids,
            false,
            actual_prompt_tokens,
        );
        apply_context_usage_metadata(
            &mut output.message,
            &used_memory_ids,
            &recalled_memories,
            final_status.estimated_input_tokens,
            actual_prompt_tokens,
            latest_compaction(&detail).map(|compaction| compaction.id.clone()),
        );
        let raw_inline_follow_ups = output.follow_up_questions.take();
        let inline_follow_ups = if features.agent_follow_ups {
            apply_inline_follow_up_questions(&mut output.message, raw_inline_follow_ups)
        } else {
            Vec::new()
        };

        {
            let _write_guard = self.conversation_writes.lock().await;
            if !store.exists(&conversation_id).await? {
                conversation_persisted = false;
            } else {
                if let Some(assistant_message) = output.message.as_ref() {
                    if let Err(error) = store
                        .append_message(&conversation_id, assistant_message)
                        .await
                    {
                        Self::emit_error(&emit, &error);
                        return Ok(());
                    }
                    detail.messages.push(assistant_message.clone());
                }
                detail.meta.message_count =
                    u32::try_from(detail.messages.len()).unwrap_or(u32::MAX);
                detail.meta.updated_at = utc_now_rfc3339();
                if let Err(error) = store.append_meta(&detail.meta).await {
                    Self::emit_error(&emit, &error);
                    return Ok(());
                }
                if let Err(error) = store.seal_active(&conversation_id).await {
                    tracing::warn!("agent conversation compression failed: {error}");
                }
                if let Err(error) = sync_conversation_index(&self.storage, &detail).await {
                    tracing::warn!("agent conversation search index sync failed: {error}");
                }
            }
        }
        if !conversation_persisted {
            emit(AgentStreamChunk::Finish {
                message_id: None,
                finish_reason: Some("cancelled".to_owned()),
                usage: Some(output.usage.clone()),
                created_at: Some(finished_at),
                duration_ms: Some(duration_ms),
                model: Some(config.model.clone()),
                step_count: Some(output.step_count),
                tool_call_count: Some(output.tool_call_count),
                follow_up_questions: None,
            });
            return Ok(());
        }
        emit(AgentStreamChunk::ContextStatus {
            status: final_status,
        });

        let message_id = output.message.as_ref().map(|message| message.id.clone());
        let usage = output.usage;
        let finish_reason = output.finish_reason;
        let model = config.model;
        let step_count = output.step_count;
        let tool_call_count = output.tool_call_count;
        if let Some(error) = output.error {
            if finish_reason == "cancelled" {
                emit(AgentStreamChunk::Finish {
                    message_id,
                    finish_reason: Some("cancelled".to_owned()),
                    usage: Some(usage),
                    created_at: Some(finished_at),
                    duration_ms: Some(duration_ms),
                    model: Some(model),
                    step_count: Some(step_count),
                    tool_call_count: Some(tool_call_count),
                    follow_up_questions: None,
                });
            } else {
                emit(AgentStreamChunk::Error {
                    error_text: error.to_string(),
                    category: Some(error.category().to_owned()),
                    usage: Some(usage),
                    created_at: Some(finished_at),
                    duration_ms: Some(duration_ms),
                    model: Some(model),
                    step_count: Some(step_count),
                    tool_call_count: Some(tool_call_count),
                });
            }
            return Ok(());
        }
        emit(AgentStreamChunk::Finish {
            message_id,
            finish_reason: Some("stop".to_owned()),
            usage: Some(usage),
            created_at: Some(finished_at),
            duration_ms: Some(duration_ms),
            model: Some(model),
            step_count: Some(step_count),
            tool_call_count: Some(tool_call_count),
            follow_up_questions: (!inline_follow_ups.is_empty()).then_some(inline_follow_ups),
        });
        Ok(())
    }

    pub async fn run_with_post_turn(
        self: &Arc<Self>,
        request: AgentRunRequest,
        emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync>,
    ) -> Result<(), AgentError> {
        let provider_id = request.provider_id.clone();
        let model = request.model.clone();
        let language = request.context.language.clone();
        let terminal = Arc::new(Mutex::new(RunTerminalState::default()));
        let terminal_for_emit = Arc::clone(&terminal);
        let tracking_emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync> = Arc::new(move |chunk| {
            {
                let mut state = terminal_for_emit
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                match &chunk {
                    AgentStreamChunk::RunStart {
                        conversation_id, ..
                    } => {
                        state.conversation_id = Some(conversation_id.clone());
                    }
                    AgentStreamChunk::Finish {
                        message_id,
                        finish_reason,
                        ..
                    } => {
                        state.message_id = message_id.clone();
                        state.finish_reason = finish_reason.clone();
                    }
                    AgentStreamChunk::Error { .. } => {
                        state.message_id = None;
                        state.finish_reason = None;
                    }
                    _ => {}
                }
            }
            emit(chunk);
        });
        self.run(request, tracking_emit).await?;
        let (finish_reason, conversation_id, message_id) = {
            let state = terminal.lock().unwrap_or_else(|error| error.into_inner());
            (
                state.finish_reason.clone(),
                state.conversation_id.clone(),
                state.message_id.clone(),
            )
        };
        if finish_reason.as_deref() == Some("stop")
            && let (Some(conversation_id), Some(message_id)) = (conversation_id, message_id)
        {
            self.schedule_post_turn_maintenance(
                conversation_id,
                message_id,
                provider_id,
                model,
                language,
            );
        }
        Ok(())
    }

    fn schedule_post_turn_maintenance(
        self: &Arc<Self>,
        conversation_id: String,
        message_id: String,
        provider_id: Option<String>,
        model: Option<String>,
        language: Option<String>,
    ) {
        let service = Arc::clone(self);
        tokio::spawn(async move {
            let features = match service.storage.ai_features().await {
                Ok(features) => features,
                Err(error) => {
                    tracing::warn!(
                        conversation_id = %conversation_id,
                        "post-turn maintenance feature check failed: {error}"
                    );
                    return;
                }
            };
            if !features.agent_follow_ups && !features.agent_memory {
                return;
            }
            let questions = match service
                .generate_follow_up_questions(
                    &conversation_id,
                    &message_id,
                    provider_id.as_deref(),
                    model.as_deref(),
                    language.as_deref(),
                )
                .await
            {
                Ok(questions) => questions,
                Err(error) => {
                    tracing::warn!(
                        conversation_id = %conversation_id,
                        message_id = %message_id,
                        "post-turn maintenance failed: {error}"
                    );
                    return;
                }
            };
            if questions.is_empty() {
                return;
            }
            let follow_ups_enabled = match service.storage.ai_features().await {
                Ok(features) => features.agent_follow_ups,
                Err(error) => {
                    tracing::warn!(
                        conversation_id = %conversation_id,
                        "post-turn event feature check failed: {error}"
                    );
                    false
                }
            };
            if !follow_ups_enabled {
                return;
            }
            service.emit_follow_up_questions_ready(AgentFollowUpQuestionsReadyEvent {
                conversation_id,
                message_id,
                questions,
            });
        });
    }

    fn emit_follow_up_questions_ready(&self, event: AgentFollowUpQuestionsReadyEvent) {
        let listener = self
            .post_turn_listener
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(listener) = listener {
            listener(event);
        }
    }
}

fn parse_compaction_mode(mode: Option<&str>) -> Result<CompactionMode, AgentError> {
    let mode = mode
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("manual")
        .to_ascii_lowercase();
    match mode.as_str() {
        "auto" => Ok(CompactionMode::Auto),
        "manual" => Ok(CompactionMode::Manual),
        "overflow" => Ok(CompactionMode::Overflow),
        _ => Err(AgentError::validation(
            "压缩模式无效，仅支持 auto、manual 或 overflow",
        )),
    }
}

fn compaction_explanation(outcome: AgentCompactionOutcome) -> (Option<String>, Option<String>) {
    match outcome {
        AgentCompactionOutcome::Compacted => (None, None),
        AgentCompactionOutcome::Skipped => (
            Some("below_threshold".to_owned()),
            Some("当前上下文低于压缩阈值，无需压缩。".to_owned()),
        ),
        AgentCompactionOutcome::NoEligibleMessages => (
            Some("no_eligible_messages".to_owned()),
            Some("当前没有可压缩的已完成消息。".to_owned()),
        ),
        AgentCompactionOutcome::Busy => (
            Some("busy".to_owned()),
            Some("对话正在运行或压缩中，请稍后再试。".to_owned()),
        ),
        AgentCompactionOutcome::Cancelled => (
            Some("cancelled".to_owned()),
            Some("压缩已取消，原始消息保持不变。".to_owned()),
        ),
        AgentCompactionOutcome::Failed => (
            Some("failed".to_owned()),
            Some("上下文压缩失败，请重试。".to_owned()),
        ),
    }
}

fn active_tools_for_run(
    tool_names: Vec<String>,
    memory_enabled: bool,
    question: &str,
) -> Option<Vec<String>> {
    let allow_highlight = user_requests_highlight(question);
    let allow_update_annotation = user_requests_annotation_update(question);
    let allow_delete_annotation = user_requests_annotation_delete(question);
    let all = tool_names.clone();
    let filtered = tool_names
        .into_iter()
        .filter(|name| {
            let name = name.as_str();
            if MEMORY_TOOL_NAMES.contains(&name) {
                return memory_enabled;
            }
            match name {
                "highlight_passage" => allow_highlight,
                "update_annotation" => allow_update_annotation,
                "delete_annotation" => allow_delete_annotation,
                _ => true,
            }
        })
        .collect::<Vec<_>>();
    (filtered != all).then_some(filtered)
}

fn memory_recall_query(
    question: &str,
    active: &IndexedPdf,
    detail: Option<&AgentConversationDetail>,
    context: &AgentRunContext,
) -> String {
    let mut parts = vec![question.trim().to_owned()];
    if let Some(detail) = detail {
        for message in detail
            .messages
            .iter()
            .rev()
            .filter(|message| matches!(message.role.as_str(), "user" | "assistant"))
            .take(4)
        {
            let text = message_text(message, false, false);
            let text = text.trim();
            if !text.is_empty() {
                parts.push(format!(
                    "Recent {}: {}",
                    message.role,
                    truncate_chars(text, 420)
                ));
            }
        }
    }
    if let Some(page_index) = context.page_index {
        parts.push(format!("Current page: {}", page_index.saturating_add(1)));
    }
    if let Some(selection) = context.selection.as_ref() {
        if let Some(quote) = selection
            .get("quote")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            parts.push(format!("Selected text: {}", truncate_chars(quote, 500)));
        }
        if let Some(page_index) = selection.get("pageIndex").and_then(Value::as_u64) {
            parts.push(format!("Selection page: {}", page_index.saturating_add(1)));
        }
    }
    if let Some(focus) = context.focus.as_ref() {
        if let Some(quote) = focus
            .get("quote")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            parts.push(format!("Focused text: {}", truncate_chars(quote, 500)));
        }
        if let Some(figure_number) = focus
            .get("figureNumber")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            parts.push(format!(
                "Focused figure: {}",
                truncate_chars(figure_number, 40)
            ));
        }
        if let Some(page_index) = focus.get("pageIndex").and_then(Value::as_u64) {
            parts.push(format!("Focused page: {}", page_index.saturating_add(1)));
        }
    }
    let title = active.display_title();
    let title = title.trim();
    if !title.is_empty() {
        parts.push(truncate_chars(title, 240));
    }
    if let Some(doi) = active
        .doi
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        parts.push(doi.to_owned());
    }
    truncate_chars(&parts.join("\n"), 2_000)
}

async fn append_context_event_best_effort(
    store: &ConversationStore,
    conversation_id: &str,
    event: &ContextEvent,
) {
    if let Err(error) = store.append_context_event(conversation_id, event).await {
        tracing::warn!(
            conversation_id,
            event = ?event.event,
            "agent context event append failed: {error}"
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_context_usage_metadata(
    message: &mut Option<AgentStoredMessage>,
    used_memory_ids: &[String],
    used_memories: &[AgentMemoryRecord],
    estimated_input_tokens: u64,
    actual_prompt_tokens: Option<u64>,
    latest_checkpoint_id: Option<String>,
) {
    let Some(message) = message.as_mut() else {
        return;
    };
    if !message.metadata.as_ref().is_some_and(Value::is_object) {
        message.metadata = Some(json!({}));
    }
    let Some(metadata) = message.metadata.as_mut().and_then(Value::as_object_mut) else {
        return;
    };
    metadata.insert("usedMemoryIds".to_owned(), json!(used_memory_ids));
    metadata.insert(
        "usedMemories".to_owned(),
        serde_json::to_value(used_memories).unwrap_or_else(|_| json!([])),
    );
    let mut context = serde_json::Map::new();
    context.insert(
        "estimatedInputTokens".to_owned(),
        json!(estimated_input_tokens),
    );
    if let Some(actual_prompt_tokens) = actual_prompt_tokens {
        context.insert("actualPromptTokens".to_owned(), json!(actual_prompt_tokens));
    }
    context.insert("usedMemoryIds".to_owned(), json!(used_memory_ids));
    if let Some(checkpoint_id) = latest_checkpoint_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        context.insert("latestCheckpointId".to_owned(), json!(checkpoint_id));
    }
    metadata.insert("context".to_owned(), Value::Object(context));
}

#[allow(clippy::too_many_arguments)]
fn project_context_status(
    detail: &AgentConversationDetail,
    config: &AiProviderConfig,
    policy: &BudgetPolicy,
    anchor: &UsageAnchor,
    system_prefix: &str,
    paper_workspace: &str,
    history: &[Message],
    memory_content: Option<&str>,
    current_turn: &str,
    tool_schema_tokens: u64,
    memory_enabled: bool,
    used_memory_ids: &[String],
    compacting: bool,
    actual_prompt_tokens: Option<u64>,
) -> ContextStatus {
    let input = build_context_projection_input(
        detail,
        policy,
        system_prefix,
        paper_workspace,
        history,
        memory_content,
        current_turn,
        tool_schema_tokens,
    );
    let model = config.model.trim();
    let manager = ContextManager::new(*policy, anchor.clone());
    let mut status = manager
        .project(&input)
        .status()
        .with_identity(
            Some(detail.meta.conversation_id.clone()),
            detail.meta.paper_id.clone(),
            (!model.is_empty()).then(|| model.to_owned()),
        )
        .with_budget(policy)
        .with_compaction_state(compacting, context_checkpoint_summary(detail))
        .with_memory_state(memory_enabled, used_memory_ids.to_vec())
        .with_memory_count(used_memory_ids.len());
    if let Some(prompt_tokens) = actual_prompt_tokens {
        status = status.with_actual_prompt_tokens(prompt_tokens);
    }
    status
}

#[allow(clippy::too_many_arguments)]
fn build_context_projection_input(
    detail: &AgentConversationDetail,
    policy: &BudgetPolicy,
    system_prefix: &str,
    paper_workspace: &str,
    history: &[Message],
    memory_content: Option<&str>,
    current_turn: &str,
    tool_schema_tokens: u64,
) -> ContextProjectionInput {
    let (compaction_checkpoint, recent_history) = projection_history_layers(history);
    ContextProjectionInput {
        system_prefix: system_prefix.to_owned(),
        paper_workspace: paper_workspace.to_owned(),
        pinned_state: pinned_state_summary(detail, current_turn, policy),
        memories: memory_content
            .map(|content| vec![content.to_owned()])
            .unwrap_or_default(),
        compaction_checkpoint,
        recent_history,
        current_turn: current_turn.to_owned(),
        tool_schema_tokens,
    }
}

fn projection_history_layers(history: &[Message]) -> (Option<String>, Vec<String>) {
    const COMPACTION_PREFIX: &str =
        "[Summary of earlier conversation; original turns remain stored in history]";
    let mut texts = history
        .iter()
        .map(projection_message_text)
        .collect::<Vec<_>>();
    let compaction_checkpoint = if texts
        .first()
        .is_some_and(|text| text.trim_start().starts_with(COMPACTION_PREFIX))
    {
        Some(texts.remove(0))
    } else {
        None
    };
    (compaction_checkpoint, texts)
}

#[allow(clippy::too_many_arguments)]
fn projected_history_budget(
    detail: &AgentConversationDetail,
    policy: &BudgetPolicy,
    anchor: &UsageAnchor,
    system_prefix: &str,
    paper_workspace: &str,
    memory_content: Option<&str>,
    current_turn: &str,
    tool_schema_tokens: u64,
) -> usize {
    let input = build_context_projection_input(
        detail,
        policy,
        system_prefix,
        paper_workspace,
        &[],
        memory_content,
        current_turn,
        tool_schema_tokens,
    );
    let manager = ContextManager::new(*policy, anchor.clone());
    let scaled_budget = manager.project(&input).history_budget_tokens;
    let scale = anchor.estimate_scale();
    let raw_budget = if scale > 0.0 {
        (scaled_budget as f64 / scale).floor() as u64
    } else {
        scaled_budget
    };
    usize::try_from(raw_budget).unwrap_or(usize::MAX)
}

fn projection_message_text(message: &Message) -> String {
    match message {
        Message::System { content } => content.clone(),
        Message::User { content } => content
            .iter()
            .map(|item| match item {
                UserContent::Text(text) => text.text.clone(),
                UserContent::ToolResult(result) => result
                    .content
                    .iter()
                    .map(|content| match content {
                        ToolResultContent::Text(text) => text.text.clone(),
                        ToolResultContent::Json { value } => value.to_string(),
                        ToolResultContent::Image(_) => "[tool image]".to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
                UserContent::Image(_) => "[image]".to_owned(),
                UserContent::Audio(_) => "[audio]".to_owned(),
                UserContent::Video(_) => "[video]".to_owned(),
                UserContent::Document(_) => "[document]".to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Message::Assistant(turn) => turn
            .content
            .iter()
            .map(|item| match item {
                AssistantContent::Text(text) => text.text.clone(),
                AssistantContent::Reasoning(reasoning) => reasoning.text.clone(),
                AssistantContent::ToolCall(call) => format!(
                    "tool_call:{} {}",
                    call.function.name,
                    serde_json::to_string(&call.function.arguments).unwrap_or_default()
                ),
                AssistantContent::Image(_) => "[image]".to_owned(),
                AssistantContent::Opaque(value) => serde_json::to_string(value).unwrap_or_default(),
                _ => "[content]".to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn conversation_workspace_summary(detail: &AgentConversationDetail) -> String {
    let mut lines = Vec::new();
    let title = detail.meta.title.trim();
    if !title.is_empty() {
        lines.push(format!("Conversation: {}", truncate_chars(title, 240)));
    }
    if let Some(paper_id) = detail
        .meta
        .paper_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        lines.push(format!("Paper ID: {paper_id}"));
    }
    if let Some(attachment_id) = detail
        .meta
        .attachment_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        lines.push(format!("Attachment ID: {attachment_id}"));
    }
    lines.join("\n")
}

fn pinned_state_summary(
    detail: &AgentConversationDetail,
    _current_turn: &str,
    policy: &BudgetPolicy,
) -> String {
    let mut lines = Vec::new();
    let goal = detail.meta.title.trim();
    if !goal.is_empty() {
        lines.push(format!("Reading goal: {}", truncate_chars(goal, 160)));
    }
    lines.push(
        "Constraints: answer from the current paper and its explicitly attached files only; respond in the user's language."
            .to_owned(),
    );
    let budget_chars = usize::try_from(policy.pinned_state_budget)
        .unwrap_or(300)
        .clamp(32, 300);
    truncate_chars(&lines.join("\n"), budget_chars)
}

fn context_checkpoint_summary(
    detail: &AgentConversationDetail,
) -> Option<ContextCheckpointSummary> {
    let compaction = latest_compaction(detail)?;
    Some(ContextCheckpointSummary {
        id: compaction.id.clone(),
        summary: truncate_chars(compaction.summary.trim(), 600),
        up_to_index: compaction.up_to_index,
        covered_message_count: if compaction.covered_message_ids.is_empty() {
            compaction.up_to_index
        } else {
            compaction.covered_message_ids.len()
        },
        token_before: compaction.token_before,
        token_after: compaction.token_after,
        model: compaction.model.clone(),
        created_at: compaction.created_at.clone(),
        status: compaction.status.clone(),
    })
}

fn latest_used_memory_ids(detail: &AgentConversationDetail) -> Vec<String> {
    let Some(metadata) = detail
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant")
        .and_then(|message| message.metadata.as_ref())
    else {
        return Vec::new();
    };
    let candidates = [
        metadata.get("usedMemoryIds"),
        metadata.get("used_memory_ids"),
        metadata
            .get("context")
            .and_then(|context| context.get("usedMemoryIds")),
        metadata
            .get("context")
            .and_then(|context| context.get("used_memory_ids")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(parse_memory_ids)
        .unwrap_or_default()
}

fn parse_memory_ids(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for item in items {
        let Some(id) = item.as_str().map(str::trim).filter(|id| !id.is_empty()) else {
            continue;
        };
        if seen.insert(id.to_owned()) {
            ids.push(id.to_owned());
        }
    }
    Some(ids)
}

fn usage_prompt_tokens(usage: &Value) -> Option<u64> {
    usage
        .get("inputTokens")
        .or_else(|| usage.get("input_tokens"))
        .or_else(|| usage.get("promptTokens"))
        .or_else(|| usage.get("prompt_tokens"))
        .and_then(Value::as_u64)
}

fn post_turn_memory_extracted(metadata: Option<&Value>) -> bool {
    metadata
        .and_then(|metadata| metadata.get(POST_TURN_MAINTENANCE_MARKER))
        .and_then(|marker| marker.get("memoryExtracted"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn post_turn_questions_done(metadata: Option<&Value>) -> bool {
    metadata
        .and_then(|metadata| metadata.get(POST_TURN_MAINTENANCE_MARKER))
        .and_then(|marker| marker.get("questionsDone"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn set_post_turn_memory_extracted(message: &mut AgentStoredMessage) -> bool {
    set_post_turn_marker(message, "memoryExtracted")
}

fn set_post_turn_questions_done(message: &mut AgentStoredMessage) -> bool {
    set_post_turn_marker(message, "questionsDone")
}

fn apply_inline_follow_up_questions(
    message: &mut Option<AgentStoredMessage>,
    raw_questions: Option<Vec<String>>,
) -> Vec<String> {
    let Some(raw_questions) = raw_questions else {
        return Vec::new();
    };
    let questions = clean_questions(raw_questions);
    if let Some(message) = message.as_mut() {
        if !questions.is_empty() {
            set_follow_up_questions(message, &questions);
        }
        set_post_turn_questions_done(message);
    }
    questions
}

fn set_post_turn_marker(message: &mut AgentStoredMessage, key: &str) -> bool {
    if !message.metadata.as_ref().is_some_and(Value::is_object) {
        message.metadata = Some(json!({}));
    }
    let Some(metadata) = message.metadata.as_mut().and_then(Value::as_object_mut) else {
        return false;
    };
    let marker = metadata
        .entry(POST_TURN_MAINTENANCE_MARKER.to_owned())
        .or_insert_with(|| json!({}));
    if !marker.is_object() {
        *marker = json!({});
    }
    let Some(marker) = marker.as_object_mut() else {
        return false;
    };
    if marker.get(key).and_then(Value::as_bool) == Some(true) {
        return false;
    }
    marker.insert(key.to_owned(), Value::Bool(true));
    true
}

#[allow(clippy::too_many_arguments)]
fn build_maintenance_memory_input(
    detail: &AgentConversationDetail,
    target_index: usize,
    active_pdf: Option<&IndexedPdf>,
    allowed_attachment_ids: &[String],
    config: &AiProviderConfig,
    candidate: &MaintenanceMemoryCandidate,
) -> Option<AgentMemoryInput> {
    let target = detail
        .messages
        .get(target_index)
        .filter(|message| message.role == "assistant")?;
    let text = candidate.text.trim();
    if text.is_empty() {
        return None;
    }
    let conversation_id = detail.meta.conversation_id.trim();
    if conversation_id.is_empty() {
        return None;
    }
    let run_id = target
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("runId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let mut metadata = json!({
        "origin": "post_turn_maintenance",
        "sourceType": "post_turn_maintenance",
        "model": config.model,
        "conversationId": conversation_id,
        "messageId": target.id,
        "paperId": detail.meta.paper_id,
    });

    let (scope_id, source) = match candidate.scope {
        AgentMemoryScope::Paper => {
            let active_pdf = active_pdf?;
            let paper_id = detail
                .meta
                .paper_id
                .clone()
                .or_else(|| active_pdf.paper_id.clone())?;
            if active_pdf
                .paper_id
                .as_deref()
                .is_some_and(|value| value != paper_id)
            {
                return None;
            }
            let page_index = candidate.page_index?;
            if paper_id.trim().is_empty() || page_index as usize >= active_pdf.page_count() {
                return None;
            }
            let quote = candidate
                .quote
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())?;
            let normalized_quote = normalize_maintenance_whitespace(quote);
            if normalized_quote.chars().count() < 4 || normalized_quote.chars().count() > 4_000 {
                return None;
            }
            let attachment_id = match candidate.attachment_id.as_deref() {
                Some(attachment_id) => {
                    if !allowed_attachment_ids
                        .iter()
                        .any(|allowed| allowed == attachment_id)
                        || active_pdf.attachment_id.as_deref() != Some(attachment_id)
                    {
                        return None;
                    }
                    Some(attachment_id.to_owned())
                }
                None => active_pdf.attachment_id.clone(),
            };
            let document = active_pdf.page_document(page_index as usize).ok()?;
            let page_text = normalize_maintenance_whitespace(&maintenance_page_text(&document));
            if !page_text.contains(&normalized_quote) {
                return None;
            }
            metadata["pageIndex"] = json!(page_index);
            if let Some(attachment_id) = attachment_id.as_ref() {
                metadata["attachmentId"] = json!(attachment_id);
            }
            (
                paper_id.clone(),
                AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::PaperPage,
                    paper_id: Some(paper_id),
                    conversation_id: Some(conversation_id.to_owned()),
                    run_id,
                    message_id: Some(target.id.clone()),
                    attachment_id,
                    source_id: candidate.source_id.clone(),
                    page_index: Some(page_index),
                    section: candidate.section.clone(),
                    locator: candidate.locator.clone(),
                    quote: Some(quote.to_owned()),
                    url: None,
                },
            )
        }
        AgentMemoryScope::Conversation => {
            metadata["sourceType"] = json!("post_turn_conversation");
            (
                conversation_id.to_owned(),
                AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::Message,
                    paper_id: detail.meta.paper_id.clone(),
                    conversation_id: Some(conversation_id.to_owned()),
                    run_id,
                    message_id: Some(target.id.clone()),
                    attachment_id: None,
                    source_id: None,
                    page_index: None,
                    section: None,
                    locator: None,
                    quote: None,
                    url: None,
                },
            )
        }
        AgentMemoryScope::User => {
            metadata["sourceType"] = json!("post_turn_user");
            (
                "global".to_owned(),
                AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::Message,
                    paper_id: detail.meta.paper_id.clone(),
                    conversation_id: Some(conversation_id.to_owned()),
                    run_id,
                    message_id: Some(target.id.clone()),
                    attachment_id: None,
                    source_id: None,
                    page_index: None,
                    section: None,
                    locator: None,
                    quote: None,
                    url: None,
                },
            )
        }
    };

    Some(AgentMemoryInput {
        scope: candidate.scope,
        scope_id,
        kind: candidate.kind,
        text: text.to_owned(),
        importance: candidate.importance.clamp(0.0, 1.0),
        confidence: candidate.confidence.clamp(0.0, 1.0),
        status: AgentMemoryStatus::Active,
        metadata,
        sources: vec![source],
        entities: Vec::new(),
        conflicts_with: Vec::new(),
        superseded_by: None,
    })
}

fn normalize_maintenance_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn maintenance_page_text(document: &PdfPageDocument) -> String {
    let mut parts = Vec::new();
    if !document.markdown.trim().is_empty() {
        parts.push(document.markdown.as_str());
    }
    let span_text = document
        .page
        .spans
        .iter()
        .map(|span| span.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !span_text.is_empty() {
        parts.push(span_text.as_str());
    }
    parts.join("\n")
}

#[allow(clippy::too_many_arguments)]
fn apply_run_telemetry(
    message: &mut Option<AgentStoredMessage>,
    usage: &Value,
    finish_reason: &str,
    model: &str,
    finished_at: &str,
    duration_ms: u64,
    step_count: usize,
    tool_call_count: usize,
) {
    let Some(message) = message.as_mut() else {
        return;
    };
    message.created_at = Some(finished_at.to_owned());
    let metadata = message.metadata.get_or_insert_with(|| json!({}));
    let Some(metadata) = metadata.as_object_mut() else {
        message.metadata = Some(json!({
            "finishReason": finish_reason,
            "durationMs": duration_ms,
            "usage": usage,
            "model": model,
            "stepCount": step_count,
            "toolCallCount": tool_call_count,
        }));
        return;
    };
    metadata.insert("finishReason".to_owned(), json!(finish_reason));
    metadata.insert("durationMs".to_owned(), json!(duration_ms));
    metadata.insert("usage".to_owned(), usage.clone());
    metadata.insert("model".to_owned(), json!(model));
    metadata.insert("stepCount".to_owned(), json!(step_count));
    metadata.insert("toolCallCount".to_owned(), json!(tool_call_count));
}

fn set_user_model_prompt(message: &mut AgentStoredMessage, prompt: &str) {
    let metadata = message.metadata.get_or_insert_with(|| json!({}));
    let Some(metadata) = metadata.as_object_mut() else {
        message.metadata = Some(json!({ "modelPrompt": prompt }));
        return;
    };
    metadata.insert("modelPrompt".to_owned(), json!(prompt));
}

fn prewarm_cache_for_attachment(
    existing: Option<&AgentConversationDetail>,
    active_pdf: &IndexedPdf,
    default_page_index: usize,
) -> Arc<Mutex<HashMap<String, Value>>> {
    let same_attachment = existing.is_none_or(|detail| {
        detail.meta.attachment_id.as_deref() == active_pdf.attachment_id.as_deref()
    });
    if !same_attachment {
        return Arc::new(Mutex::new(HashMap::new()));
    }
    let messages = existing
        .map(|detail| detail.messages.as_slice())
        .unwrap_or(&[]);
    prewarm_read_cache(messages, default_page_index, active_pdf.page_count())
}

fn message_has_pending_highlight(message: &AgentStoredMessage) -> bool {
    message.parts.iter().any(|part| {
        part.get("type").and_then(Value::as_str) == Some("dynamic-tool")
            && part.get("toolName").and_then(Value::as_str) == Some("highlight_passage")
            && part
                .get("output")
                .and_then(|output| output.get("status"))
                .and_then(Value::as_str)
                == Some("pending")
    })
}

fn update_message_annotation_status(
    message: &mut AgentStoredMessage,
    annotation_ids: &HashSet<String>,
    status: &str,
) -> bool {
    let mut changed = false;
    for part in &mut message.parts {
        let Some(part) = part.as_object_mut() else {
            continue;
        };
        if part.get("type").and_then(Value::as_str) != Some("dynamic-tool")
            || part.get("toolName").and_then(Value::as_str) != Some("highlight_passage")
        {
            continue;
        }
        let Some(output) = part.get_mut("output") else {
            continue;
        };
        changed |= apply_annotation_status(output, annotation_ids, status);
    }
    changed
}

fn output_annotation_id(output: &Value) -> Option<&str> {
    output
        .get("annotationId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            output
                .get("annotation")
                .and_then(|annotation| annotation.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
}

fn apply_annotation_status(
    output: &mut Value,
    annotation_ids: &HashSet<String>,
    status: &str,
) -> bool {
    let Some(annotation_id) = output_annotation_id(output) else {
        return false;
    };
    if !annotation_ids.contains(annotation_id) {
        return false;
    }
    let Some(output) = output.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    if output.get("status").and_then(Value::as_str) != Some(status) {
        output.insert("status".to_owned(), Value::String(status.to_owned()));
        changed = true;
    }
    if let Some(annotation) = output.get_mut("annotation").and_then(Value::as_object_mut)
        && annotation.get("status").and_then(Value::as_str) != Some(status)
    {
        annotation.insert("status".to_owned(), Value::String(status.to_owned()));
        changed = true;
    }
    if output.contains_key("annotationStatus")
        && output.get("annotationStatus").and_then(Value::as_str) != Some(status)
    {
        output.insert(
            "annotationStatus".to_owned(),
            Value::String(status.to_owned()),
        );
        changed = true;
    }
    changed
}

fn user_question_text(message: &AgentStoredMessage) -> String {
    message
        .parts
        .iter()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn effective_max_tokens(config: &AiProviderConfig, policy: BudgetPolicy) -> Option<u64> {
    config
        .max_output_tokens
        .or(policy.max_output_tokens)
        .filter(|value| *value > 0)
        .map(u64::from)
}

#[cfg(test)]
fn summarize_messages(messages: &[AgentStoredMessage]) -> String {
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
    let fixed_chars = entries
        .iter()
        .map(|(role, _)| role.chars().count() + 2)
        .fold(0usize, usize::saturating_add)
        .saturating_add(entries.len().saturating_sub(1));
    let content_budget = FALLBACK_SUMMARY_MAX_CHARS.saturating_sub(fixed_chars);
    let base_chars = content_budget / entries.len();
    let extra_chars = content_budget % entries.len();
    let summary = entries
        .into_iter()
        .enumerate()
        .map(|(index, (role, text))| {
            let limit = base_chars + usize::from(index < extra_chars);
            format!("{role}: {}", truncate_summary_text(&text, limit))
        })
        .collect::<Vec<_>>()
        .join("\n");
    if summary.chars().count() > FALLBACK_SUMMARY_MAX_CHARS {
        truncate_chars(&summary, FALLBACK_SUMMARY_MAX_CHARS - 1)
    } else {
        summary
    }
}

#[cfg(test)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compact::compaction_cutoff;
    use crate::prompt::estimate_stored_messages_tokens;
    use crate::{
        pdf_context::IndexedPdf, protocol::AgentContextSnapshot, tools::build_tools_with_runtime,
    };
    use dailypaper_storage::{AgentMemoryKind, AiProviderModelSpec, AiProviderPatch};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    type TestEmitter = Arc<dyn Fn(AgentStreamChunk) + Send + Sync>;

    async fn test_service() -> (tempfile::TempDir, AgentService) {
        let temp = tempfile::tempdir().expect("tempdir");
        let storage = Arc::new(
            Storage::open(temp.path().join("radar.db"))
                .await
                .expect("storage"),
        );
        let pdf = Arc::new(PdfService::new(
            Arc::clone(&storage),
            temp.path().join("pdfs"),
        ));
        (temp, AgentService::new(storage, pdf))
    }

    fn recording_emitter() -> (Arc<Mutex<Vec<AgentStreamChunk>>>, TestEmitter) {
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&chunks);
        let emit: TestEmitter = Arc::new(move |chunk| {
            sink.lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(chunk);
        });
        (chunks, emit)
    }

    async fn seed_compaction_detail(store: &ConversationStore, detail: &AgentConversationDetail) {
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message(&detail.meta.conversation_id, message)
                .await
                .expect("append message");
        }
    }

    #[tokio::test]
    async fn conversation_run_locks_are_scoped_per_conversation_and_serialize() {
        let (_temp, service) = test_service().await;
        let first = service.conversation_run_lock("conv-a");
        let second = service.conversation_run_lock("conv-a");
        let other = service.conversation_run_lock("conv-b");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &other));

        let guard = first.lock().await;
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), second.lock())
                .await
                .is_err()
        );
        drop(guard);
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(1), second.lock())
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn conversation_run_locks_prune_dropped_entries() {
        let (_temp, service) = test_service().await;
        let dropped = service.conversation_run_lock("conv-pruned");
        assert_eq!(service.conversation_run_locks.lock().unwrap().len(), 1);
        drop(dropped);

        let retained = service.conversation_run_lock("conv-retained");
        {
            let locks = service.conversation_run_locks.lock().unwrap();
            assert_eq!(locks.len(), 1);
            assert!(!locks.contains_key("conv-pruned"));
            assert!(
                locks
                    .get("conv-retained")
                    .is_some_and(|lock| lock.strong_count() > 0)
            );
        }
        drop(retained);

        let _next = service.conversation_run_lock("conv-next");
        let locks = service.conversation_run_locks.lock().unwrap();
        assert_eq!(locks.len(), 1);
        assert!(!locks.contains_key("conv-retained"));
        assert!(locks.contains_key("conv-next"));
    }

    #[tokio::test]
    async fn run_cancels_while_waiting_for_conversation_lock() {
        let (_temp, service) = test_service().await;
        let service = Arc::new(service);
        let held_lock = service.conversation_run_lock("conv-lock-cancel");
        let _held_guard = held_lock.lock().await;

        let chunks = Arc::new(Mutex::new(Vec::new()));
        let chunk_sink = Arc::clone(&chunks);
        let emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync> = Arc::new(move |chunk| {
            chunk_sink
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(chunk);
        });
        let request = AgentRunRequest {
            conversation_id: Some("conv-lock-cancel".to_owned()),
            message: Some(stored_message("user-1", "user", "hello")),
            messages: Vec::new(),
            reasoning: Default::default(),
            provider_id: None,
            model: None,
            context: AgentRunContext::default(),
        };
        let run_service = Arc::clone(&service);
        let run_task = tokio::spawn(async move { run_service.run(request, emit).await });

        let run_id = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let run_id = chunks
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .iter()
                    .find_map(|chunk| match chunk {
                        AgentStreamChunk::RunStart { run_id, .. } => Some(run_id.clone()),
                        _ => None,
                    });
                if let Some(run_id) = run_id {
                    break run_id;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("run start emitted");
        service.cancel_run(&run_id).expect("cancel waiting run");

        let result = tokio::time::timeout(std::time::Duration::from_millis(500), run_task)
            .await
            .expect("run returns promptly after cancellation")
            .expect("join run task");
        assert!(result.is_ok());
        {
            let chunks = chunks.lock().unwrap_or_else(|error| error.into_inner());
            assert_eq!(
                chunks
                    .iter()
                    .filter(|chunk| matches!(chunk, AgentStreamChunk::RunStart { .. }))
                    .count(),
                1
            );
            assert!(chunks.iter().any(|chunk| matches!(
                chunk,
                AgentStreamChunk::Finish {
                    finish_reason: Some(reason),
                    ..
                } if reason == "cancelled"
            )));
        }
        assert_eq!(service.active_run_count(), 0);
    }

    fn stored_message(id: &str, role: &str, text: &str) -> AgentStoredMessage {
        AgentStoredMessage {
            id: id.to_owned(),
            role: role.to_owned(),
            parts: vec![json!({"type": "text", "text": text})],
            metadata: None,
            created_at: Some("2026-01-01T00:00:00.000Z".to_owned()),
        }
    }

    fn compact_config(
        context_window: Option<u32>,
        max_output_tokens: Option<u32>,
    ) -> AiProviderConfig {
        AiProviderConfig::new(
            AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "",
        )
        .with_limits(context_window, max_output_tokens)
    }

    fn compact_detail(
        conversation_id: &str,
        messages: Vec<AgentStoredMessage>,
    ) -> AgentConversationDetail {
        AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: conversation_id.to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: None,
                title: "Compaction".to_owned(),
                created_at: "2026-01-01T00:00:00.000Z".to_owned(),
                updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
                message_count: u32::try_from(messages.len()).unwrap_or(u32::MAX),
                compacted_at: None,
            },
            messages,
            compactions: Vec::new(),
        }
    }

    fn indexed_pdf_with_attachment(attachment_id: Option<&str>) -> IndexedPdf {
        IndexedPdf {
            source_id: "paper-1".to_owned(),
            pdf_sha1: "a".repeat(40),
            manifest: dailypaper_pdf::PdfIndexManifest {
                schema_version: 1,
                parser: "pdf_oxide".to_owned(),
                parser_version: "test".to_owned(),
                config_hash: "test".to_owned(),
                source_id: "paper-1".to_owned(),
                pdf_sha1: "a".repeat(40),
                page_count: 2,
                width: 612.0,
                height: 792.0,
                created_at: "2026-01-01T00:00:00Z".to_owned(),
            },
            index_store: dailypaper_pdf::PdfIndexStore::new(std::path::PathBuf::from("/tmp/index")),
            paper_id: Some("paper-1".to_owned()),
            attachment_id: attachment_id.map(str::to_owned),
            title: Some("Example".to_owned()),
            doi: None,
            in_library: true,
            cached: true,
        }
    }

    fn conversation_detail(
        attachment_id: Option<&str>,
        messages: Vec<AgentStoredMessage>,
    ) -> AgentConversationDetail {
        AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: "conv-cache".to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: attachment_id.map(str::to_owned),
                title: "Cache".to_owned(),
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                updated_at: "2026-01-01T00:00:00Z".to_owned(),
                message_count: u32::try_from(messages.len()).unwrap_or(u32::MAX),
                compacted_at: None,
            },
            messages,
            compactions: Vec::new(),
        }
    }

    #[test]
    fn read_cache_prewarms_only_within_the_same_attachment() {
        let active = indexed_pdf_with_attachment(Some("att-1"));
        let history = vec![AgentStoredMessage {
            id: "assistant-1".to_owned(),
            role: "assistant".to_owned(),
            parts: vec![json!({
                "type": "dynamic-tool",
                "toolName": "read_page",
                "toolCallId": "call-1",
                "state": "output-available",
                "input": {"pageIndex": 0},
                "output": {"pageIndex": 0, "markdown": "Cached text"},
            })],
            metadata: None,
            created_at: None,
        }];
        let same = conversation_detail(Some("att-1"), history.clone());
        let same_cache = prewarm_cache_for_attachment(Some(&same), &active, 0);
        assert!(
            same_cache
                .lock()
                .unwrap()
                .contains_key("read_page:0:200:16000")
        );

        let different = conversation_detail(Some("att-2"), history);
        let different_cache = prewarm_cache_for_attachment(Some(&different), &active, 0);
        assert!(different_cache.lock().unwrap().is_empty());
    }

    #[test]
    fn model_prompt_metadata_preserves_existing_fields() {
        let mut message = AgentStoredMessage {
            id: "user-1".to_owned(),
            role: "user".to_owned(),
            parts: vec![json!({"type": "text", "text": "Question"})],
            metadata: Some(json!({"existing": true})),
            created_at: None,
        };
        set_user_model_prompt(&mut message, "[User question]\nQuestion");
        let metadata = message.metadata.expect("metadata");
        assert_eq!(metadata["existing"], true);
        assert_eq!(
            metadata["modelPrompt"],
            Value::String("[User question]\nQuestion".to_owned())
        );
    }

    #[test]
    fn apply_run_telemetry_sets_completion_time_usage_and_model() {
        let mut message = Some(AgentStoredMessage {
            id: "assistant-1".to_owned(),
            role: "assistant".to_owned(),
            parts: vec![json!({"type": "text", "text": "Answer"})],
            metadata: Some(json!({"runId": "run-1"})),
            created_at: None,
        });
        let usage = json!({"inputTokens": 12, "outputTokens": 3, "totalTokens": 15});

        apply_run_telemetry(
            &mut message,
            &usage,
            "stop",
            "test-model",
            "2026-01-01T00:00:02.000Z",
            2000,
            3,
            2,
        );

        let message = message.expect("assistant message");
        assert_eq!(
            message.created_at.as_deref(),
            Some("2026-01-01T00:00:02.000Z")
        );
        let metadata = message.metadata.expect("metadata");
        assert_eq!(metadata["runId"], "run-1");
        assert_eq!(metadata["durationMs"], 2000);
        assert_eq!(metadata["usage"], usage);
        assert_eq!(metadata["model"], "test-model");
        assert_eq!(metadata["finishReason"], "stop");
        assert_eq!(metadata["stepCount"], 3);
        assert_eq!(metadata["toolCallCount"], 2);

        let mut no_message = None;
        apply_run_telemetry(
            &mut no_message,
            &usage,
            "stop",
            "test-model",
            "2026-01-01T00:00:02.000Z",
            2000,
            0,
            0,
        );
        assert!(no_message.is_none());
    }

    #[tokio::test]
    async fn maybe_compact_ignores_message_count_without_token_pressure() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-many-small",
            (0..120)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(&format!("m{index}"), role, &format!("message {index}"))
                })
                .collect(),
        );
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-many-small", message)
                .await
                .expect("append message");
        }
        let config = compact_config(None, None);
        assert!(
            estimate_stored_messages_tokens(&detail.messages)
                < BudgetPolicy::from_config(&config).threshold_tokens
        );

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("small history compaction check");
        assert!(detail.compactions.is_empty());
        assert_eq!(detail.meta.updated_at, "2026-01-01T00:00:00.000Z");
    }

    #[tokio::test]
    async fn run_compaction_emits_paired_start_and_end_with_compaction_payload() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-stream-compact",
            (0..24)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("m{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(140)),
                    )
                })
                .collect(),
        );
        seed_compaction_detail(&store, &detail).await;
        let config = compact_config(Some(4_096), None);
        let (chunks, emit) = recording_emitter();

        let outcome = service
            .run_compaction(
                &store,
                &mut detail,
                &config,
                CompactionMode::Auto,
                0,
                None,
                Some(&emit),
            )
            .await
            .expect("compaction succeeds");
        let CompactionOutcome::Compacted { compaction } = outcome else {
            panic!("expected compacted outcome, got {outcome:?}");
        };

        let chunks = chunks.lock().unwrap_or_else(|error| error.into_inner());
        assert_eq!(chunks.len(), 2, "expected one start/end pair: {chunks:?}");
        match &chunks[0] {
            AgentStreamChunk::CompactionStart {
                conversation_id,
                mode,
                up_to_index,
                token_before,
            } => {
                assert_eq!(conversation_id, "conv-stream-compact");
                assert_eq!(mode, "auto");
                assert_eq!(*up_to_index, Some(compaction.up_to_index));
                assert_eq!(*token_before, compaction.token_before);
            }
            other => panic!("expected compaction start, got {other:?}"),
        }
        match &chunks[1] {
            AgentStreamChunk::CompactionEnd {
                conversation_id,
                compaction: ended,
            } => {
                assert_eq!(conversation_id, "conv-stream-compact");
                assert_eq!(ended, &compaction);
            }
            other => panic!("expected compaction end, got {other:?}"),
        }
        assert_eq!(detail.compactions, vec![compaction]);
    }

    #[tokio::test]
    async fn run_compaction_emits_no_events_when_summary_fails() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-stream-failed",
            vec![
                stored_message("m0", "assistant", ""),
                stored_message("m1", "user", "pending question"),
            ],
        );
        seed_compaction_detail(&store, &detail).await;
        let config = compact_config(Some(1), None);
        let (chunks, emit) = recording_emitter();

        let outcome = service
            .run_compaction(
                &store,
                &mut detail,
                &config,
                CompactionMode::Manual,
                0,
                None,
                Some(&emit),
            )
            .await
            .expect("failed compaction returns outcome");

        assert_eq!(outcome, CompactionOutcome::Failed);
        assert!(detail.compactions.is_empty());
        assert!(
            chunks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_empty()
        );
    }

    #[tokio::test]
    async fn run_compaction_emits_no_events_when_cancelled() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-stream-cancel",
            vec![
                stored_message("m0", "assistant", "answer"),
                stored_message("m1", "user", &format!("pending {}", "detail ".repeat(400))),
            ],
        );
        seed_compaction_detail(&store, &detail).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let (request_tx, request_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept request");
            let _ = request_tx.send(());
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            drop(stream);
        });
        let config = AiProviderConfig::new(
            AiProviderType::OpenAiCompletions,
            format!("http://{address}/v1"),
            "test-model",
            "test-key",
        )
        .with_limits(Some(4_096), Some(512));
        let (cancel_sender, cancel_receiver) = watch::channel(false);
        let cancel_task = tokio::spawn(async move {
            request_rx.await.expect("provider request");
            cancel_sender
                .send(true)
                .expect("request cancellation during compaction");
        });
        let (chunks, emit) = recording_emitter();

        let outcome = service
            .run_compaction(
                &store,
                &mut detail,
                &config,
                CompactionMode::Manual,
                0,
                Some(&cancel_receiver),
                Some(&emit),
            )
            .await
            .expect("cancelled compaction returns outcome");
        cancel_task.await.expect("cancel task");
        server.abort();
        let _ = server.await;

        assert_eq!(outcome, CompactionOutcome::Cancelled);
        assert!(detail.compactions.is_empty());
        assert!(
            chunks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_empty()
        );
    }

    #[tokio::test]
    async fn run_compaction_emits_no_events_when_busy() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-stream-busy",
            vec![
                stored_message("m0", "assistant", "answer"),
                stored_message("m1", "user", "pending question"),
            ],
        );
        seed_compaction_detail(&store, &detail).await;
        let _lease = store
            .begin_compaction("conv-stream-busy", "external-lease")
            .await
            .expect("external compaction lease");
        let config = compact_config(Some(1), None);
        let (chunks, emit) = recording_emitter();

        let outcome = service
            .run_compaction(
                &store,
                &mut detail,
                &config,
                CompactionMode::Manual,
                0,
                None,
                Some(&emit),
            )
            .await
            .expect("busy compaction returns outcome");

        assert_eq!(outcome, CompactionOutcome::Busy);
        assert!(detail.compactions.is_empty());
        assert!(
            chunks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_empty()
        );
    }

    #[tokio::test]
    async fn run_compaction_emits_no_events_when_skipped_or_ineligible() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();

        let mut skipped = compact_detail(
            "conv-stream-skipped",
            vec![
                stored_message("m0", "user", "short"),
                stored_message("m1", "assistant", "short answer"),
            ],
        );
        seed_compaction_detail(&store, &skipped).await;
        let (skipped_chunks, skipped_emit) = recording_emitter();
        let skipped_outcome = service
            .run_compaction(
                &store,
                &mut skipped,
                &compact_config(Some(128_000), None),
                CompactionMode::Auto,
                0,
                None,
                Some(&skipped_emit),
            )
            .await
            .expect("skipped compaction returns outcome");
        assert!(matches!(skipped_outcome, CompactionOutcome::Skipped { .. }));
        assert!(
            skipped_chunks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_empty()
        );

        let mut ineligible = compact_detail(
            "conv-stream-ineligible",
            vec![stored_message("m0", "user", "pending question")],
        );
        seed_compaction_detail(&store, &ineligible).await;
        let (ineligible_chunks, ineligible_emit) = recording_emitter();
        let ineligible_outcome = service
            .run_compaction(
                &store,
                &mut ineligible,
                &compact_config(Some(1), None),
                CompactionMode::Manual,
                0,
                None,
                Some(&ineligible_emit),
            )
            .await
            .expect("ineligible compaction returns outcome");
        assert_eq!(ineligible_outcome, CompactionOutcome::NoEligibleMessages);
        assert!(
            ineligible_chunks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_empty()
        );
    }

    #[tokio::test]
    async fn maybe_compact_appends_one_compaction_and_advances_updated_at() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-compact",
            (0..24)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("m{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(140)),
                    )
                })
                .collect(),
        );
        detail.messages[5].parts.push(json!({
            "type": "dynamic-tool",
            "toolName": "read_page",
            "toolCallId": "call-5",
            "state": "output-available",
            "input": {"pageIndex": 2},
            "output": {"markdown": "cached page"}
        }));
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-compact", message)
                .await
                .expect("append message");
        }
        let config = compact_config(Some(4_096), None);
        let policy = BudgetPolicy::from_config(&config);
        assert!(estimate_stored_messages_tokens(&detail.messages) >= policy.threshold_tokens);
        let expected_cutoff = compaction_cutoff(&detail.messages, 0, policy.retain_tail);
        assert!(expected_cutoff > 0 && expected_cutoff < detail.messages.len());

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("compact");
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.compactions[0].up_to_index, expected_cutoff);
        assert_eq!(detail.compactions[0].model.as_deref(), Some("test-model"));
        let compacted_at = detail.meta.compacted_at.clone().expect("compacted_at");
        assert_eq!(detail.meta.updated_at, compacted_at);
        assert!(detail.meta.updated_at.as_str() > "2026-01-01T00:00:00.000Z");

        let loaded = store.load("conv-compact").await.expect("load");
        assert_eq!(loaded.compactions.len(), 1);
        assert!(loaded.compactions[0].summary.contains("message 0"));
        assert!(loaded.compactions[0].summary.contains("message 5"));
        assert!(loaded.compactions[0].summary.contains("[tool read_page]"));
        assert!(!loaded.compactions[0].summary.contains("message 23"));

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("no-op compaction");
        assert_eq!(detail.compactions.len(), 1);

        for index in 24..36 {
            let role = if index % 2 == 0 { "user" } else { "assistant" };
            detail.messages.push(stored_message(
                &format!("m{index}"),
                role,
                &format!("message {index} {}", "detail ".repeat(140)),
            ));
        }
        detail.meta.message_count = u32::try_from(detail.messages.len()).unwrap_or(u32::MAX);
        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("second compaction");
        assert_eq!(detail.compactions.len(), 2);
        assert!(detail.compactions[1].up_to_index > detail.compactions[0].up_to_index);
        assert!(detail.compactions[1].summary.contains("message 0"));
        assert!(detail.compactions[1].summary.contains("message 24"));
    }

    #[tokio::test]
    async fn maybe_compact_skips_fallback_write_when_cancelled_while_waiting_for_write_lock() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-compact-cancel",
            (0..24)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("m{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(140)),
                    )
                })
                .collect(),
        );
        let config = compact_config(Some(4_096), None);
        let policy = BudgetPolicy::from_config(&config);
        assert!(estimate_stored_messages_tokens(&detail.messages) >= policy.threshold_tokens);
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-compact-cancel", message)
                .await
                .expect("append message");
        }

        let original_detail = detail.clone();
        let write_guard = service.conversation_writes.lock().await;
        let (cancel_sender, cancel_receiver) = watch::channel(false);
        let mut compact = Box::pin(service.maybe_compact_with_cancel(
            &store,
            &mut detail,
            &config,
            0,
            Some(&cancel_receiver),
        ));
        assert!(futures::poll!(&mut compact).is_pending());
        cancel_sender.send(true).expect("send cancellation");
        drop(write_guard);

        compact.await.expect("cancelled compaction returns ok");
        assert_eq!(detail, original_detail);
        let loaded = store
            .load("conv-compact-cancel")
            .await
            .expect("load conversation");
        assert!(loaded.compactions.is_empty());
    }

    #[tokio::test]
    async fn maybe_compact_triggers_for_oversized_token_history() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-compact-tokens",
            (0..16)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("huge-{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(2200)),
                    )
                })
                .collect(),
        );
        let config = compact_config(None, None);
        let policy = BudgetPolicy::from_config(&config);
        assert!(estimate_stored_messages_tokens(&detail.messages) >= policy.threshold_tokens);
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-compact-tokens", message)
                .await
                .expect("append message");
        }

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("token compaction");
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.compactions[0].up_to_index, 13);
        assert!(detail.compactions[0].summary.contains("message 0"));
        assert!(detail.compactions[0].summary.contains("message 12"));
        assert!(!detail.compactions[0].summary.contains("message 13"));

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("no duplicate compaction");
        assert_eq!(detail.compactions.len(), 1);
    }

    #[tokio::test]
    async fn maybe_compact_requires_an_assistant_message_in_the_compacted_range() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-user-only",
            (0..12)
                .map(|index| {
                    stored_message(
                        &format!("user-{index}"),
                        "user",
                        &format!("message {index} {}", "detail ".repeat(2400)),
                    )
                })
                .collect(),
        );
        let config = compact_config(None, None);
        let policy = BudgetPolicy::from_config(&config);
        assert!(estimate_stored_messages_tokens(&detail.messages) >= policy.threshold_tokens);
        store
            .create(&detail.meta)
            .await
            .expect("create conversation");

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("assistant check");
        assert!(detail.compactions.is_empty());
    }

    #[test]
    fn summarize_messages_covers_all_messages_within_budget() {
        let messages = (0..40)
            .map(|index| {
                let role = if index % 2 == 0 { "user" } else { "assistant" };
                stored_message(
                    &format!("m{index}"),
                    role,
                    &format!("marker-{index:02} {}", "detail ".repeat(200)),
                )
            })
            .collect::<Vec<_>>();
        let summary = summarize_messages(&messages);

        assert!(summary.chars().count() <= FALLBACK_SUMMARY_MAX_CHARS);
        assert_eq!(summary.lines().count(), messages.len());
        for index in 0..messages.len() {
            assert!(
                summary.contains(&format!("marker-{index:02}")),
                "message {index} missing from summary"
            );
        }
    }

    #[tokio::test]
    async fn maybe_compact_fallback_covers_more_than_24_compacted_messages() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut messages = (0..40)
            .map(|index| {
                let role = if index % 2 == 0 { "user" } else { "assistant" };
                stored_message(
                    &format!("m{index}"),
                    role,
                    &format!("message-{index:02} {}", "detail ".repeat(140)),
                )
            })
            .collect::<Vec<_>>();
        messages.push(stored_message(
            "retained",
            "user",
            &format!("message-40 {}", "detail ".repeat(3_000)),
        ));
        let mut detail = compact_detail("conv-wide-fallback", messages);
        let config = compact_config(Some(4_096), Some(512));
        let policy = BudgetPolicy::from_config(&config);
        let expected_cutoff = compaction_cutoff(&detail.messages, 0, policy.retain_tail);
        assert_eq!(expected_cutoff, 41);

        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-wide-fallback", message)
                .await
                .expect("append message");
        }
        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("wide fallback compaction");

        assert_eq!(detail.compactions.len(), 1);
        let compaction = &detail.compactions[0];
        assert_eq!(compaction.up_to_index, 40);
        assert!(compaction.summary.chars().count() <= FALLBACK_SUMMARY_MAX_CHARS);
        for index in [0, 19, 39] {
            assert!(
                compaction.summary.contains(&format!("message-{index:02}")),
                "message {index} missing from fallback summary"
            );
        }
        assert!(
            !compaction.summary.contains("message-40"),
            "pending user message must remain outside the checkpoint"
        );
    }

    #[tokio::test]
    async fn maybe_compact_triggers_when_request_overhead_exceeds_history_budget() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = compact_detail(
            "conv-overhead",
            (0..12)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("m{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(70)),
                    )
                })
                .collect(),
        );
        let config = compact_config(Some(4_096), Some(512));
        let policy = BudgetPolicy::from_config(&config);
        let used_tokens = estimate_stored_messages_tokens(&detail.messages);
        assert!(used_tokens < policy.history_budget_for_overhead(0));
        let request_overhead = policy.input_budget.saturating_sub(used_tokens);
        assert!(request_overhead > 0);
        assert!(used_tokens > policy.history_budget_for_overhead(request_overhead));

        store
            .create(&detail.meta)
            .await
            .expect("create conversation");
        for message in &detail.messages {
            store
                .append_message("conv-overhead", message)
                .await
                .expect("append message");
        }
        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("message-only compaction check");
        assert!(detail.compactions.is_empty());

        service
            .maybe_compact_with_cancel(&store, &mut detail, &config, request_overhead, None)
            .await
            .expect("overhead compaction");
        assert_eq!(detail.compactions.len(), 1);
    }

    #[test]
    fn effective_max_tokens_filters_zero_values() {
        let zero_config = compact_config(Some(32_000), Some(0));
        let zero_policy = BudgetPolicy::from_config(&zero_config);
        assert_eq!(effective_max_tokens(&zero_config, zero_policy), None);

        let valid_config = compact_config(Some(32_000), Some(1_024));
        let valid_policy = BudgetPolicy::from_config(&valid_config);
        assert_eq!(
            effective_max_tokens(&valid_config, valid_policy),
            Some(1_024)
        );

        let fallback_config = compact_config(Some(32_000), None);
        let fallback_policy = BudgetPolicy::from_config(&fallback_config);
        assert_eq!(
            effective_max_tokens(&fallback_config, fallback_policy),
            fallback_policy.max_output_tokens.map(u64::from)
        );
    }

    #[tokio::test]
    async fn collect_prompt_images_does_not_duplicate_snapshot_images() {
        let (temp, service) = test_service().await;
        let artifacts = ArtifactStore::new(temp.path().join("artifacts"));
        let encoded = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            [137_u8, 80, 78, 71],
        );
        let context = AgentRunContext {
            snapshot: Some(AgentContextSnapshot {
                page_index: Some(2),
                data: format!("data:image/png;base64,{encoded}"),
                media_type: Some("image/png".to_owned()),
                width: Some(100),
                height: Some(200),
                rect: None,
                reason: None,
            }),
            ..AgentRunContext::default()
        };
        let mut message = AgentStoredMessage {
            id: "user-1".to_owned(),
            role: "user".to_owned(),
            parts: vec![json!({"type": "text", "text": "What is this?"})],
            metadata: None,
            created_at: None,
        };

        let images = service
            .collect_prompt_images("conv-1", &mut message, &context, &artifacts)
            .await
            .expect("collect");
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].label.as_deref(), Some("Page 3 snapshot"));
        let file_parts = message
            .parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("file"))
            .collect::<Vec<_>>();
        assert_eq!(file_parts.len(), 1);
        assert!(
            file_parts[0]
                .get("artifactId")
                .and_then(Value::as_str)
                .is_some()
        );

        let images = service
            .collect_prompt_images("conv-1", &mut message, &context, &artifacts)
            .await
            .expect("collect again");
        assert_eq!(images.len(), 1);
        let file_parts = message
            .parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("file"))
            .collect::<Vec<_>>();
        assert_eq!(file_parts.len(), 1);
    }

    #[tokio::test]
    async fn active_provider_uses_a_model_from_the_provider_list() {
        let (_temp, service) = test_service().await;
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Multi Model".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://api.example.com/v1".to_owned()),
                model: Some("model-x".to_owned()),
                models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
                model_specs: Some(vec![
                    AiProviderModelSpec {
                        id: "model-x".to_owned(),
                        context_window: Some(128_000),
                        max_output_tokens: Some(8_192),
                    },
                    AiProviderModelSpec {
                        id: "model-b".to_owned(),
                        context_window: Some(64_000),
                        max_output_tokens: None,
                    },
                ]),
                api_key: Some("sk-test".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create provider");

        let default_config = service
            .active_provider(None, None)
            .await
            .expect("default model");
        assert_eq!(default_config.model, "model-x");
        assert_eq!(default_config.context_window, Some(128_000));
        assert_eq!(default_config.max_output_tokens, Some(8_192));
        let selected = service
            .active_provider(None, Some("  model-b  "))
            .await
            .expect("selected model");
        assert_eq!(selected.model, "model-b");
        assert_eq!(selected.context_window, Some(64_000));
        assert_eq!(selected.max_output_tokens, None);
        let unspecced = service
            .active_provider(None, Some("model-a"))
            .await
            .expect("model without limits");
        assert_eq!(unspecced.context_window, None);
        assert_eq!(unspecced.max_output_tokens, None);

        let error = service
            .active_provider(None, Some("missing-model"))
            .await
            .expect_err("unknown model");
        assert!(matches!(error, AgentError::Validation(_)));
    }

    #[tokio::test]
    async fn active_provider_selects_non_default_provider_and_its_default_model() {
        let (_temp, service) = test_service().await;
        let default = service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Default".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://default.example.com/v1".to_owned()),
                model: Some("default-model".to_owned()),
                models: Some(vec!["default-alt".to_owned()]),
                model_specs: None,
                api_key: Some("sk-default".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create default provider");
        let selected = service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Secondary".to_owned()),
                provider_type: Some("anthropic".to_owned()),
                base_url: Some("https://api.anthropic.com".to_owned()),
                model: Some("claude-default".to_owned()),
                models: Some(vec!["claude-alt".to_owned()]),
                model_specs: None,
                api_key: Some("sk-ant-test".to_owned()),
                is_default: Some(false),
                clear_api_key: None,
            })
            .await
            .expect("create secondary provider");
        assert_ne!(selected.id, default.id);

        let lookup_id = format!("  {}  ", selected.id);
        let config = service
            .active_provider(Some(&lookup_id), None)
            .await
            .expect("selected provider default model");
        assert_eq!(config.provider_type, AiProviderType::Anthropic);
        assert_eq!(config.base_url, "https://api.anthropic.com");
        assert_eq!(config.model, "claude-default");

        let config = service
            .active_provider(Some(&selected.id), Some("claude-alt"))
            .await
            .expect("selected provider explicit model");
        assert_eq!(config.model, "claude-alt");
    }

    #[tokio::test]
    async fn active_provider_falls_back_to_default_when_provider_id_is_omitted_or_blank() {
        let (_temp, service) = test_service().await;
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Default".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://default.example.com/v1".to_owned()),
                model: Some("default-model".to_owned()),
                models: None,
                model_specs: None,
                api_key: Some("sk-default".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create default provider");
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Secondary".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://secondary.example.com/v1".to_owned()),
                model: Some("secondary-model".to_owned()),
                models: None,
                model_specs: None,
                api_key: Some("sk-secondary".to_owned()),
                is_default: Some(false),
                clear_api_key: None,
            })
            .await
            .expect("create secondary provider");

        for provider_id in [None, Some("   ")] {
            let config = service
                .active_provider(provider_id, None)
                .await
                .expect("default provider fallback");
            assert_eq!(config.base_url, "https://default.example.com/v1");
            assert_eq!(config.model, "default-model");
        }
    }

    #[tokio::test]
    async fn active_provider_rejects_unknown_provider_id_with_safe_validation_error() {
        let (_temp, service) = test_service().await;
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Default".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://default.example.com/v1".to_owned()),
                model: Some("default-model".to_owned()),
                models: None,
                model_specs: None,
                api_key: Some("sk-default".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create default provider");

        let error = service
            .active_provider(Some("prov-missing"), None)
            .await
            .expect_err("unknown provider");
        assert!(matches!(error, AgentError::Validation(_)));
        assert_eq!(error.to_string(), "所选 AI Provider 不存在或不可用");
    }

    #[tokio::test]
    async fn active_provider_rejects_model_from_another_provider() {
        let (_temp, service) = test_service().await;
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Default".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://default.example.com/v1".to_owned()),
                model: Some("default-model".to_owned()),
                models: None,
                model_specs: None,
                api_key: Some("sk-default".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create default provider");
        let secondary = service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Secondary".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some("https://secondary.example.com/v1".to_owned()),
                model: Some("secondary-model".to_owned()),
                models: Some(vec!["secondary-alt".to_owned()]),
                model_specs: None,
                api_key: Some("sk-secondary".to_owned()),
                is_default: Some(false),
                clear_api_key: None,
            })
            .await
            .expect("create secondary provider");

        let error = service
            .active_provider(Some(&secondary.id), Some("default-model"))
            .await
            .expect_err("model belongs to default provider");
        assert!(matches!(error, AgentError::Validation(_)));

        let error = service
            .active_provider(Some(&secondary.id), Some("secondary-missing"))
            .await
            .expect_err("unknown model in selected provider");
        assert!(matches!(error, AgentError::Validation(_)));
    }

    #[tokio::test]
    async fn collect_prompt_images_saves_svg_without_attaching_it_to_the_model() {
        let (temp, service) = test_service().await;
        let artifacts = ArtifactStore::new(temp.path().join("artifacts"));
        let encoded = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>",
        );
        let context = AgentRunContext {
            snapshot: Some(AgentContextSnapshot {
                page_index: Some(0),
                data: format!("data:image/svg+xml;base64,{encoded}"),
                media_type: Some("image/svg+xml".to_owned()),
                width: Some(200),
                height: Some(120),
                rect: None,
                reason: None,
            }),
            ..AgentRunContext::default()
        };
        let mut message = AgentStoredMessage {
            id: "user-1".to_owned(),
            role: "user".to_owned(),
            parts: vec![json!({"type": "text", "text": "Describe the figure"})],
            metadata: None,
            created_at: None,
        };

        let images = service
            .collect_prompt_images("conv-svg", &mut message, &context, &artifacts)
            .await
            .expect("collect");
        assert!(
            images.is_empty(),
            "SVG must not be sent as a vision prompt image"
        );
        let file_part = message
            .parts
            .iter()
            .find(|part| part.get("type").and_then(Value::as_str) == Some("file"))
            .expect("svg file part");
        assert_eq!(
            file_part.get("mediaType").and_then(Value::as_str),
            Some("image/svg+xml")
        );
        assert!(
            file_part
                .get("filename")
                .and_then(Value::as_str)
                .is_some_and(|name| name.ends_with(".svg"))
        );
    }

    fn test_tool_runtime(
        service: &AgentService,
        temp: &tempfile::TempDir,
        allow_highlight: bool,
    ) -> Arc<ToolRuntime> {
        let active_pdf = IndexedPdf {
            source_id: "paper-1".to_owned(),
            pdf_sha1: "a".repeat(40),
            manifest: dailypaper_pdf::PdfIndexManifest {
                schema_version: 1,
                parser: "pdf_oxide".to_owned(),
                parser_version: "test".to_owned(),
                config_hash: "test".to_owned(),
                source_id: "paper-1".to_owned(),
                pdf_sha1: "a".repeat(40),
                page_count: 1,
                width: 612.0,
                height: 792.0,
                created_at: "2026-01-01T00:00:00Z".to_owned(),
            },
            index_store: dailypaper_pdf::PdfIndexStore::new(temp.path().join("index")),
            paper_id: Some("paper-1".to_owned()),
            attachment_id: None,
            title: Some("Example".to_owned()),
            doi: None,
            in_library: true,
            cached: true,
        };
        let (_cancel_sender, cancel) = watch::channel(false);
        Arc::new(ToolRuntime {
            storage: Arc::clone(&service.storage),
            pdf: Arc::clone(&service.pdf),
            artifacts: ArtifactStore::new(temp.path().join("artifacts")),
            conversation_store: service.conversation_store(),
            active_pdf,
            references: Vec::new(),
            conversation_id: "conv".to_owned(),
            run_id: "run".to_owned(),
            default_page_index: 0,
            allow_highlight,
            allow_update_annotation: false,
            allow_delete_annotation: false,
            literature_search: None,
            context: AgentRunContext::default(),
            emit: Arc::new(|_| {}),
            snapshots: Arc::new(SnapshotHub::new()),
            cancel,
            read_cache: prewarm_read_cache(&[], 0, 1),
            figure_locations: Arc::new(Mutex::new(None)),
            sections_cache: Arc::new(Mutex::new(None)),
            run_ledger: Arc::new(crate::run_ledger::RunLedger::new()),
            tool_result_inline_limit: 4_000,
            memory_enabled: true,
            user_message_id: "user-test".to_owned(),
        })
    }

    #[tokio::test]
    async fn highlight_tool_is_registered_but_gated_for_current_turn_requests() {
        let (temp, service) = test_service().await;
        let ordinary = test_tool_runtime(
            &service,
            &temp,
            user_requests_highlight("这张图讲的是什么？"),
        );
        let ordinary_tools = build_tools_with_runtime(ordinary);
        let names = ordinary_tools
            .iter()
            .map(|tool| tool.name().to_string())
            .collect::<Vec<_>>();
        assert!(names.iter().any(|name| name == "highlight_passage"));
        assert!(names.iter().any(|name| name == "read_page"));
        assert!(names.iter().any(|name| name == "list_paper_conversations"));
        assert!(names.iter().any(|name| name == "read_paper_conversation"));

        let error = dynamic_tool(&ordinary_tools, "highlight_passage")
            .run(json!({"quote": "Example passage"}))
            .await
            .expect_err("ordinary turn highlight");
        assert_eq!(error.kind(), rig::tool::ToolErrorKind::InvalidArgs);

        let explicit =
            test_tool_runtime(&service, &temp, user_requests_highlight("请帮我标记关键点"));
        let explicit_tools = build_tools_with_runtime(explicit);
        let names = explicit_tools
            .iter()
            .map(|tool| tool.name().to_string())
            .collect::<Vec<_>>();
        assert!(names.iter().any(|name| name == "highlight_passage"));
    }

    fn dynamic_tool<'a>(
        tools: &'a [rig::tool::DynamicTool],
        name: &str,
    ) -> &'a rig::tool::DynamicTool {
        tools
            .iter()
            .find(|tool| tool.name().as_str() == name)
            .unwrap_or_else(|| panic!("missing tool {name}"))
    }

    fn conversation_meta(
        conversation_id: &str,
        paper_id: &str,
        title: &str,
        updated_at: &str,
    ) -> AgentConversationMeta {
        AgentConversationMeta {
            conversation_id: conversation_id.to_owned(),
            paper_id: Some(paper_id.to_owned()),
            attachment_id: Some("att-1".to_owned()),
            title: title.to_owned(),
            created_at: "2026-01-01T00:00:00.000Z".to_owned(),
            updated_at: updated_at.to_owned(),
            message_count: 0,
            compacted_at: None,
        }
    }

    #[tokio::test]
    async fn paper_conversation_tools_list_and_read_only_same_paper_history() {
        let (temp, service) = test_service().await;
        let store = service.conversation_store();
        store
            .create(&conversation_meta(
                "conv",
                "paper-1",
                "Current",
                "2026-01-04T00:00:00.000Z",
            ))
            .await
            .expect("current");
        store
            .create(&conversation_meta(
                "conv-other",
                "paper-1",
                "Earlier methods",
                "2026-01-03T00:00:00.000Z",
            ))
            .await
            .expect("other");
        store
            .append_message(
                "conv-other",
                &AgentStoredMessage {
                    id: "o1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "What method did they use?"})],
                    metadata: None,
                    created_at: Some("2026-01-03T00:00:01.000Z".to_owned()),
                },
            )
            .await
            .expect("append user");
        store
            .append_message(
                "conv-other",
                &AgentStoredMessage {
                    id: "o2".to_owned(),
                    role: "assistant".to_owned(),
                    parts: vec![
                        json!({"type": "reasoning", "text": "SECRET_REASONING"}),
                        json!({"type": "text", "text": "They used a sparse attention kernel."}),
                        json!({
                            "type": "dynamic-tool",
                            "toolName": "read_page",
                            "input": {},
                            "output": {"secret": "TOOL_PAYLOAD"}
                        }),
                    ],
                    metadata: None,
                    created_at: Some("2026-01-03T00:00:02.000Z".to_owned()),
                },
            )
            .await
            .expect("append assistant");
        store
            .create(&conversation_meta(
                "conv-foreign",
                "paper-2",
                "Other paper",
                "2026-01-05T00:00:00.000Z",
            ))
            .await
            .expect("foreign");
        store
            .append_message(
                "conv-foreign",
                &stored_message("f1", "user", "foreign secret"),
            )
            .await
            .expect("append foreign");
        store
            .create(&conversation_meta(
                "conv-long",
                "paper-1",
                "Long answer",
                "2026-01-02T00:00:00.000Z",
            ))
            .await
            .expect("long");
        store
            .append_message(
                "conv-long",
                &stored_message("l1", "assistant", &"x".repeat(600)),
            )
            .await
            .expect("append long");

        let runtime = test_tool_runtime(&service, &temp, false);
        let tools = build_tools_with_runtime(runtime);

        let listed = dynamic_tool(&tools, "list_paper_conversations")
            .run(json!({}))
            .await
            .expect("list");
        let listed = listed.as_json().expect("json").clone();
        assert_eq!(listed["paperId"], "paper-1");
        assert_eq!(listed["total"], 2);
        let ids = listed["conversations"]
            .as_array()
            .expect("conversations")
            .iter()
            .map(|item| item["conversationId"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["conv-other", "conv-long"]);
        assert!(
            !ids.contains(&"conv"),
            "current conversation is excluded by default"
        );
        assert!(
            !ids.contains(&"conv-foreign"),
            "foreign paper conversation is excluded"
        );

        let listed = dynamic_tool(&tools, "list_paper_conversations")
            .run(json!({"includeCurrent": true, "limit": 1}))
            .await
            .expect("list include current");
        let listed = listed.as_json().expect("json").clone();
        assert_eq!(listed["count"], 1);
        assert_eq!(listed["total"], 3);
        assert_eq!(listed["conversations"][0]["conversationId"], "conv");

        let read = dynamic_tool(&tools, "read_paper_conversation")
            .run(json!({"conversationId": "conv-other"}))
            .await
            .expect("read other");
        let read = read.as_json().expect("json").clone();
        assert_eq!(read["title"], "Earlier methods");
        assert_eq!(read["messageCount"], 2);
        assert_eq!(read["returnedMessages"], 2);
        assert_eq!(read["truncated"], false);
        assert_eq!(read["isCurrent"], false);
        let serialized = read.to_string();
        assert!(serialized.contains("sparse attention kernel"));
        assert!(!serialized.contains("SECRET_REASONING"));
        assert!(!serialized.contains("TOOL_PAYLOAD"));

        let trimmed = dynamic_tool(&tools, "read_paper_conversation")
            .run(json!({"conversationId": "conv-other", "maxMessages": 1}))
            .await
            .expect("read latest");
        let trimmed = trimmed.as_json().expect("json").clone();
        assert_eq!(trimmed["returnedMessages"], 1);
        assert_eq!(trimmed["truncated"], true);
        assert_eq!(trimmed["messages"][0]["role"], "assistant");

        let clipped = dynamic_tool(&tools, "read_paper_conversation")
            .run(json!({"conversationId": "conv-long", "maxChars": 500}))
            .await
            .expect("read clipped");
        let clipped = clipped.as_json().expect("json").clone();
        assert_eq!(clipped["returnedMessages"], 1);
        assert_eq!(clipped["truncated"], true);
        let text = clipped["messages"][0]["text"].as_str().expect("text");
        assert_eq!(text.chars().count(), 501);
        assert!(text.ends_with('…'));

        let error = dynamic_tool(&tools, "read_paper_conversation")
            .run(json!({"conversationId": "conv-foreign"}))
            .await
            .expect_err("foreign conversation");
        assert_eq!(error.kind(), rig::tool::ToolErrorKind::NotFound);

        let error = dynamic_tool(&tools, "read_paper_conversation")
            .run(json!({"conversationId": "conv-missing"}))
            .await
            .expect_err("missing conversation");
        assert_eq!(error.kind(), rig::tool::ToolErrorKind::NotFound);
    }

    #[tokio::test]
    async fn lists_conversation_user_messages_for_outline() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        store
            .create(&conversation_meta(
                "conv-outline",
                "paper-1",
                "Outline",
                "2026-01-04T00:00:00.000Z",
            ))
            .await
            .expect("create");
        for (id, role, parts) in [
            (
                "u1",
                "user",
                json!([{"type": "text", "text": "First question"}]),
            ),
            (
                "a1",
                "assistant",
                json!([{"type": "text", "text": "Answer"}]),
            ),
            (
                "u2",
                "user",
                json!([{"type": "file", "filename": "figure.png"}]),
            ),
        ] {
            store
                .append_message(
                    "conv-outline",
                    &AgentStoredMessage {
                        id: id.to_owned(),
                        role: role.to_owned(),
                        parts: parts.as_array().cloned().unwrap_or_default(),
                        metadata: None,
                        created_at: None,
                    },
                )
                .await
                .expect("append");
        }

        let messages = service
            .list_conversation_user_messages(" conv-outline ")
            .await
            .expect("outline");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].id, "u1");
        assert_eq!(messages[0].text, "First question");
        assert_eq!(messages[1].text, "[图片] figure.png");

        assert!(matches!(
            service.list_conversation_user_messages("  ").await,
            Err(AgentError::Validation(_))
        ));
    }

    #[tokio::test]
    async fn follow_up_generation_stays_off_without_a_provider_when_disabled() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        store
            .create(&conversation_meta(
                "conv-follow-up-off",
                "paper-1",
                "Follow-up disabled",
                "2026-01-04T00:00:00.000Z",
            ))
            .await
            .expect("create");
        store
            .append_message(
                "conv-follow-up-off",
                &stored_message("a1", "assistant", "An answer grounded in the paper."),
            )
            .await
            .expect("append");

        let mut updates = serde_json::Map::new();
        updates.insert("agentFollowUps".to_owned(), json!(false));
        service
            .storage
            .update_ai_features(&updates)
            .await
            .expect("disable follow-ups");

        let questions = service
            .generate_follow_up_questions("conv-follow-up-off", "a1", None, None, Some("zh-CN"))
            .await
            .expect("disabled follow-ups are a no-op");
        assert!(questions.is_empty());
    }

    #[tokio::test]
    async fn follow_up_generation_reuses_persisted_metadata_and_validates_targets() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        store
            .create(&conversation_meta(
                "conv-follow-up-reuse",
                "paper-1",
                "Follow-up reuse",
                "2026-01-04T00:00:00.000Z",
            ))
            .await
            .expect("create");
        store
            .append_message(
                "conv-follow-up-reuse",
                &stored_message("u1", "user", "What did the study find?"),
            )
            .await
            .expect("append user");
        let mut assistant =
            stored_message("a1", "assistant", "The intervention improved outcomes.");
        assistant.metadata = Some(json!({
            "followUpQuestions": ["One?", "Two?", "Three?", "Four?"]
        }));
        store
            .append_message("conv-follow-up-reuse", &assistant)
            .await
            .expect("append assistant");

        let questions = service
            .generate_follow_up_questions("conv-follow-up-reuse", "a1", None, None, None)
            .await
            .expect("existing questions");
        assert_eq!(questions, vec!["One?", "Two?", "Three?"]);

        assert!(matches!(
            service
                .generate_follow_up_questions("conv-follow-up-reuse", "u1", None, None, None)
                .await,
            Err(AgentError::Validation(_))
        ));
        assert!(matches!(
            service
                .generate_follow_up_questions("conv-follow-up-reuse", "missing", None, None, None)
                .await,
            Err(AgentError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn follow_up_persistence_updates_assistant_metadata_without_duplicating_messages() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        store
            .create(&conversation_meta(
                "conv-follow-up-persist",
                "paper-1",
                "Follow-up persist",
                "2026-01-04T00:00:00.000Z",
            ))
            .await
            .expect("create");
        let mut assistant = stored_message("a1", "assistant", "Grounded answer.");
        assistant.metadata = Some(json!({"runId": "run-1"}));
        store
            .append_message("conv-follow-up-persist", &assistant)
            .await
            .expect("append");

        let persisted = service
            .persist_follow_up_questions(
                "conv-follow-up-persist",
                "a1",
                &[
                    "One?".to_owned(),
                    "Two?".to_owned(),
                    "Three?".to_owned(),
                    "Four?".to_owned(),
                ],
            )
            .await
            .expect("persist");
        assert!(persisted);

        let detail = store.load("conv-follow-up-persist").await.expect("reload");
        assert_eq!(detail.messages.len(), 1);
        assert_eq!(detail.messages[0].id, "a1");
        let metadata = detail.messages[0].metadata.as_ref().expect("metadata");
        assert_eq!(metadata["runId"], "run-1");
        assert_eq!(
            metadata["followUpQuestions"],
            json!(["One?", "Two?", "Three?"])
        );
    }

    #[test]
    fn active_tools_gate_memory_and_annotation_tools_for_current_turn() {
        let tool_names = [
            "read_page",
            "search",
            "highlight_passage",
            "update_annotation",
            "delete_annotation",
            "search_memory",
            "read_memory",
            "remember",
            "search_history",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();

        let ordinary = active_tools_for_run(tool_names.clone(), true, "解释这张图")
            .expect("some tools are gated");
        assert!(ordinary.iter().any(|name| name == "read_page"));
        assert!(ordinary.iter().any(|name| name == "search"));
        assert!(ordinary.iter().any(|name| name == "search_memory"));
        assert!(ordinary.iter().any(|name| name == "read_memory"));
        assert!(ordinary.iter().any(|name| name == "remember"));
        assert!(ordinary.iter().any(|name| name == "search_history"));
        assert!(!ordinary.iter().any(|name| name == "highlight_passage"));
        assert!(!ordinary.iter().any(|name| name == "update_annotation"));
        assert!(!ordinary.iter().any(|name| name == "delete_annotation"));

        let memory_disabled =
            active_tools_for_run(tool_names, false, "解释这张图").expect("memory tools are gated");
        assert!(memory_disabled.iter().any(|name| name == "read_page"));
        assert!(!memory_disabled.iter().any(|name| name == "search_memory"));
        assert!(!memory_disabled.iter().any(|name| name == "read_memory"));
        assert!(!memory_disabled.iter().any(|name| name == "remember"));
        assert!(!memory_disabled.iter().any(|name| name == "search_history"));
    }

    #[tokio::test]
    async fn context_status_hides_history_memory_ids_when_memory_is_disabled() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let mut detail = compact_detail("conv-status-memory", vec![]);
        detail.meta.paper_id = None;
        detail.meta.attachment_id = None;
        let mut assistant = stored_message("a1", "assistant", "Grounded answer.");
        assistant.metadata = Some(json!({"usedMemoryIds": []}));
        detail.messages.push(assistant);
        seed_compaction_detail(&store, &detail).await;

        let memory = service
            .storage
            .agent_upsert_memory(&AgentMemoryInput {
                scope: AgentMemoryScope::Conversation,
                scope_id: "conv-status-memory".to_owned(),
                kind: AgentMemoryKind::Fact,
                text: "The trial reported reduced readmission after treatment.".to_owned(),
                importance: 0.7,
                confidence: 0.8,
                status: AgentMemoryStatus::Active,
                metadata: json!({}),
                sources: vec![AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::Message,
                    paper_id: None,
                    conversation_id: Some("conv-status-memory".to_owned()),
                    run_id: Some("run-1".to_owned()),
                    message_id: Some("a1".to_owned()),
                    attachment_id: None,
                    source_id: None,
                    page_index: None,
                    section: None,
                    locator: None,
                    quote: None,
                    url: None,
                }],
                entities: Vec::new(),
                conflicts_with: Vec::new(),
                superseded_by: None,
            })
            .await
            .expect("store memory");
        let mut detail = store
            .load("conv-status-memory")
            .await
            .expect("reload conversation");
        detail.messages[0].metadata = Some(json!({"usedMemoryIds": [memory.id]}));
        store
            .append_message("conv-status-memory", &detail.messages[0])
            .await
            .expect("update assistant memory metadata");

        let mut updates = serde_json::Map::new();
        updates.insert("agentMemory".to_owned(), json!(false));
        service
            .storage
            .update_ai_features(&updates)
            .await
            .expect("disable memory");
        let disabled = service
            .get_context_status("conv-status-memory", None, None)
            .await
            .expect("disabled status");
        assert_eq!(disabled.memory_enabled, Some(false));
        assert_eq!(disabled.memory_count, 0);
        assert!(disabled.used_memory_ids.is_empty());
        assert_eq!(
            disabled
                .layers
                .iter()
                .find(|layer| layer.kind == crate::context::ContextLayerKind::Memory)
                .map(|layer| layer.tokens),
            Some(0)
        );

        updates.insert("agentMemory".to_owned(), json!(true));
        service
            .storage
            .update_ai_features(&updates)
            .await
            .expect("enable memory");
        let enabled = service
            .get_context_status("conv-status-memory", None, None)
            .await
            .expect("enabled status");
        assert_eq!(enabled.memory_enabled, Some(true));
        assert_eq!(enabled.memory_count, 1);
        assert_eq!(enabled.used_memory_ids, vec![memory.id]);
        assert!(
            enabled
                .layers
                .iter()
                .find(|layer| layer.kind == crate::context::ContextLayerKind::Memory)
                .is_some_and(|layer| layer.tokens > 0)
        );
    }

    #[tokio::test]
    async fn delete_conversation_cleans_conversation_memory_and_paper_sources() {
        let (_temp, service) = test_service().await;
        let store = service.conversation_store();
        let detail = compact_detail(
            "conv-delete-memory",
            vec![stored_message("a1", "assistant", "Answer")],
        );
        seed_compaction_detail(&store, &detail).await;

        let conversation_memory = service
            .storage
            .agent_upsert_memory(&AgentMemoryInput {
                scope: AgentMemoryScope::Conversation,
                scope_id: "conv-delete-memory".to_owned(),
                kind: AgentMemoryKind::Decision,
                text: "Conversation-only decision.".to_owned(),
                importance: 0.5,
                confidence: 0.7,
                status: AgentMemoryStatus::Active,
                metadata: json!({}),
                sources: vec![AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::Message,
                    paper_id: Some("paper-1".to_owned()),
                    conversation_id: Some("conv-delete-memory".to_owned()),
                    run_id: Some("run-1".to_owned()),
                    message_id: Some("a1".to_owned()),
                    attachment_id: None,
                    source_id: None,
                    page_index: None,
                    section: None,
                    locator: None,
                    quote: None,
                    url: None,
                }],
                entities: Vec::new(),
                conflicts_with: Vec::new(),
                superseded_by: None,
            })
            .await
            .expect("conversation memory");
        let paper_memory = service
            .storage
            .agent_upsert_memory(&AgentMemoryInput {
                scope: AgentMemoryScope::Paper,
                scope_id: "paper-1".to_owned(),
                kind: AgentMemoryKind::Fact,
                text: "Paper fact sourced only from this conversation.".to_owned(),
                importance: 0.6,
                confidence: 0.8,
                status: AgentMemoryStatus::Active,
                metadata: json!({}),
                sources: vec![AgentMemorySourceInput {
                    kind: AgentMemorySourceKind::PaperPage,
                    paper_id: Some("paper-1".to_owned()),
                    conversation_id: Some("conv-delete-memory".to_owned()),
                    run_id: Some("run-1".to_owned()),
                    message_id: Some("a1".to_owned()),
                    attachment_id: None,
                    source_id: None,
                    page_index: Some(0),
                    section: None,
                    locator: None,
                    quote: Some("Verified paper quote.".to_owned()),
                    url: None,
                }],
                entities: Vec::new(),
                conflicts_with: Vec::new(),
                superseded_by: None,
            })
            .await
            .expect("paper memory");

        service
            .delete_conversation("conv-delete-memory")
            .await
            .expect("delete conversation");
        assert!(
            service
                .storage
                .agent_get_memory(&conversation_memory.id)
                .await
                .expect("load conversation memory")
                .is_none()
        );
        let archived = service
            .storage
            .agent_get_memory(&paper_memory.id)
            .await
            .expect("load paper memory")
            .expect("paper memory remains archived");
        assert_eq!(archived.status, AgentMemoryStatus::Archived);
        assert_eq!(archived.source_count, 0);
        assert!(archived.sources.is_empty());
    }

    struct MockCompletionServer {
        base_url: String,
        requests: Arc<Mutex<Vec<String>>>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl MockCompletionServer {
        async fn start(response_text: String) -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind mock provider");
            let address = listener.local_addr().expect("mock address");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let recorded = Arc::clone(&requests);
            let response_body = json!({
                "id": "chatcmpl-1",
                "object": "chat.completion",
                "created": 1,
                "model": "test-model",
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": response_text},
                    "finish_reason": "stop"
                }],
                "usage": {"prompt_tokens": 12, "completion_tokens": 8, "total_tokens": 20}
            })
            .to_string();
            let handle = tokio::spawn(async move {
                loop {
                    let Ok((mut stream, _)) = listener.accept().await else {
                        break;
                    };
                    let body = read_test_http_body(&mut stream).await.unwrap_or_default();
                    recorded
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(body);
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        response_body.len(),
                        response_body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                }
            });
            Self {
                base_url: format!("http://{address}/v1"),
                requests,
                handle,
            }
        }

        fn requests(&self) -> Vec<String> {
            self.requests
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }
    }

    impl Drop for MockCompletionServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    async fn read_test_http_body(stream: &mut tokio::net::TcpStream) -> Option<String> {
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

    async fn configure_mock_provider(service: &AgentService, base_url: &str) {
        service
            .storage
            .create_ai_provider(AiProviderPatch {
                name: Some("Mock Provider".to_owned()),
                provider_type: Some("openai-completions".to_owned()),
                base_url: Some(base_url.to_owned()),
                model: Some("test-model".to_owned()),
                models: None,
                model_specs: None,
                api_key: Some("test-key".to_owned()),
                is_default: Some(true),
                clear_api_key: None,
            })
            .await
            .expect("create mock provider");
    }

    #[tokio::test]
    async fn post_turn_maintenance_persists_questions_and_memories_once() {
        let (_temp, service) = test_service().await;
        let payload = json!({
            "questions": ["Question one?", "Question two?", "Question three?", "Question four?"],
            "memories": [{
                "scope": "conversation",
                "kind": "decision",
                "text": "The user prefers methods grounded in direct evidence.",
                "importance": 0.8,
                "confidence": 0.9
            }]
        })
        .to_string();
        let server = MockCompletionServer::start(payload).await;
        configure_mock_provider(&service, &server.base_url).await;

        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-post-turn",
            vec![
                stored_message("u1", "user", "What did the study find?"),
                stored_message("a1", "assistant", "The intervention improved outcomes."),
            ],
        );
        detail.meta.paper_id = None;
        detail.meta.attachment_id = None;
        detail.messages[1].metadata = Some(json!({"runId": "run-1"}));
        seed_compaction_detail(&store, &detail).await;

        let questions = service
            .generate_follow_up_questions("conv-post-turn", "a1", None, None, Some("zh-CN"))
            .await
            .expect("post-turn maintenance");
        assert_eq!(questions.len(), 3);
        assert_eq!(
            server.requests().len(),
            1,
            "two logical fields share one request"
        );
        let request = &server.requests()[0];
        assert!(request.contains("post-turn maintenance"));
        assert!(request.contains("durable memory candidates"));

        let loaded = store
            .load("conv-post-turn")
            .await
            .expect("reload conversation");
        let metadata = loaded.messages[1].metadata.as_ref().expect("metadata");
        assert_eq!(
            metadata["followUpQuestions"].as_array().map(Vec::len),
            Some(3)
        );
        assert_eq!(metadata["postTurnMaintenance"]["questionsDone"], true);
        assert_eq!(metadata["postTurnMaintenance"]["memoryExtracted"], true);
        let memories = service
            .storage
            .agent_list_memories(&AgentMemoryListQuery {
                scope: Some(AgentMemoryScope::Conversation),
                scope_id: Some("conv-post-turn".to_owned()),
                ..AgentMemoryListQuery::default()
            })
            .await
            .expect("list memories");
        assert_eq!(memories.len(), 1);
        assert!(memories[0].text.contains("direct evidence"));

        let repeated = service
            .generate_follow_up_questions("conv-post-turn", "a1", None, None, Some("zh-CN"))
            .await
            .expect("repeat post-turn maintenance");
        assert_eq!(repeated, questions);
        assert_eq!(
            server.requests().len(),
            1,
            "completed maintenance must not issue another provider request"
        );
    }

    #[tokio::test]
    async fn post_turn_maintenance_skips_memory_when_memory_feature_is_disabled() {
        let (_temp, service) = test_service().await;
        let payload = json!({
            "questions": ["Follow-up question?"],
            "memories": [{
                "scope": "conversation",
                "kind": "decision",
                "text": "This memory must not be persisted."
            }]
        })
        .to_string();
        let server = MockCompletionServer::start(payload).await;
        configure_mock_provider(&service, &server.base_url).await;

        let mut updates = serde_json::Map::new();
        updates.insert("agentMemory".to_owned(), json!(false));
        service
            .storage
            .update_ai_features(&updates)
            .await
            .expect("disable memory");

        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-post-turn-no-memory",
            vec![
                stored_message("u1", "user", "Summarize the result."),
                stored_message("a1", "assistant", "The result was positive."),
            ],
        );
        detail.meta.paper_id = None;
        detail.meta.attachment_id = None;
        seed_compaction_detail(&store, &detail).await;

        let questions = service
            .generate_follow_up_questions(
                "conv-post-turn-no-memory",
                "a1",
                None,
                None,
                Some("en-US"),
            )
            .await
            .expect("questions only");
        assert_eq!(questions, vec!["Follow-up question?"]);
        assert_eq!(server.requests().len(), 1);
        assert!(!server.requests()[0].contains("durable memory candidates"));
        let loaded = store
            .load("conv-post-turn-no-memory")
            .await
            .expect("reload conversation");
        let metadata = loaded.messages[1].metadata.as_ref().expect("metadata");
        assert_eq!(metadata["postTurnMaintenance"]["questionsDone"], true);
        assert_ne!(
            metadata["postTurnMaintenance"]["memoryExtracted"].as_bool(),
            Some(true)
        );
        let memories = service
            .storage
            .agent_list_memories(&AgentMemoryListQuery {
                scope: Some(AgentMemoryScope::Conversation),
                scope_id: Some("conv-post-turn-no-memory".to_owned()),
                ..AgentMemoryListQuery::default()
            })
            .await
            .expect("list memories");
        assert!(memories.is_empty());
    }

    #[tokio::test]
    async fn post_turn_maintenance_makes_no_request_when_both_features_are_disabled() {
        let (_temp, service) = test_service().await;
        let server = MockCompletionServer::start("{}".to_owned()).await;
        configure_mock_provider(&service, &server.base_url).await;

        let mut updates = serde_json::Map::new();
        updates.insert("agentFollowUps".to_owned(), json!(false));
        updates.insert("agentMemory".to_owned(), json!(false));
        service
            .storage
            .update_ai_features(&updates)
            .await
            .expect("disable post-turn features");

        let store = service.conversation_store();
        let mut detail = compact_detail(
            "conv-post-turn-off",
            vec![stored_message("a1", "assistant", "Answer.")],
        );
        detail.meta.paper_id = None;
        detail.meta.attachment_id = None;
        seed_compaction_detail(&store, &detail).await;

        let questions = service
            .generate_follow_up_questions("conv-post-turn-off", "a1", None, None, None)
            .await
            .expect("disabled maintenance is a no-op");
        assert!(questions.is_empty());
        assert!(server.requests().is_empty());
    }
}
