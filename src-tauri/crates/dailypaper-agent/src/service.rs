use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::Instant,
};

use dailypaper_ai::{AiProviderConfig, AiProviderType};
use dailypaper_pdf::PdfService;
use dailypaper_storage::{AgentSearchHit, PdfAnnotation, Storage, StorageError};
use rig::tool::ToolContext;
use serde_json::{Value, json};
use tokio::sync::{Mutex as TokioMutex, watch};

use crate::{
    artifacts::ArtifactStore,
    compact::{
        CompactPolicy, compaction_cutoff, llm_compaction_summary_with_cancel,
        merge_compaction_summary, range_has_assistant,
    },
    conversation::{
        AgentCompaction, AgentConversationDetail, AgentConversationMeta, AgentConversationSummary,
        AgentConversationUserMessage, AgentConversationWindow, AgentStoredMessage,
        ConversationStore, conversation_user_messages, ensure_search_index_ready,
        latest_compaction, paginate_conversation, sanitize_parts, sync_conversation_index,
    },
    error::AgentError,
    followups::{
        FollowUpPaperContext, MAX_FOLLOW_UP_QUESTIONS, follow_up_questions_from_metadata,
        generate_follow_up_questions, set_follow_up_questions,
    },
    pdf_context::{IndexedPdf, paper_references, resolve_active_pdf},
    prompt::{
        AgentPromptImage, build_prompt_message, build_system_prompt, build_user_prompt,
        estimate_compaction_summary_tokens, estimate_request_overhead_tokens,
        estimate_stored_messages_tokens, history_messages_with_budget, summary_text,
        user_requests_annotation_delete, user_requests_annotation_update, user_requests_highlight,
    },
    protocol::{AgentRunContext, AgentRunRequest, AgentSnapshotSubmission, AgentStreamChunk},
    runner::{AgentCache, RunContextBudget, RunEventSink, execute_agent_run_with_context},
    search::LiteratureSearch,
    tools::{SnapshotHub, ToolRuntime, build_tools, prewarm_read_cache},
    util::{
        decode_base64_image, encode_base64, is_svg_media_type, truncate_chars, unique_id,
        utc_now_rfc3339,
    },
};

const MAX_SEARCH_LIMIT: usize = 100;
const FALLBACK_SUMMARY_MAX_CHARS: usize = 6_000;

struct ActiveRun {
    conversation_id: String,
    cancel: watch::Sender<bool>,
}

pub struct AgentService {
    storage: Arc<Storage>,
    pdf: Arc<PdfService>,
    snapshots: Arc<SnapshotHub>,
    agent_cache: AgentCache,
    literature_search: Option<Arc<dyn LiteratureSearch>>,
    runs: Mutex<HashMap<String, ActiveRun>>,
    follow_ups: Mutex<HashSet<(String, String)>>,
    conversation_writes: TokioMutex<()>,
    conversation_run_locks: Mutex<HashMap<String, Weak<TokioMutex<()>>>>,
}

struct RunGuard<'a> {
    runs: &'a Mutex<HashMap<String, ActiveRun>>,
    snapshots: &'a SnapshotHub,
    run_id: String,
}

struct FollowUpGuard<'a> {
    follow_ups: &'a Mutex<HashSet<(String, String)>>,
    key: (String, String),
}

impl Drop for FollowUpGuard<'_> {
    fn drop(&mut self) {
        self.follow_ups
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.key);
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
            runs: Mutex::new(HashMap::new()),
            follow_ups: Mutex::new(HashSet::new()),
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

    pub fn with_literature_search(mut self, literature_search: Arc<dyn LiteratureSearch>) -> Self {
        self.literature_search = Some(literature_search);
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
        let key = (conversation_id.to_owned(), message_id.to_owned());
        {
            let mut follow_ups = self
                .follow_ups
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if !follow_ups.insert(key.clone()) {
                return Ok(Vec::new());
            }
        }
        let _guard = FollowUpGuard {
            follow_ups: &self.follow_ups,
            key,
        };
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
        let existing =
            follow_up_questions_from_metadata(detail.messages[target_index].metadata.as_ref());
        if !existing.is_empty() {
            return Ok(existing);
        }
        if !self.storage.ai_features().await?.agent_follow_ups {
            return Ok(Vec::new());
        }
        let config = self.active_provider(provider_id, model).await?;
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
        let questions =
            generate_follow_up_questions(&config, &detail, target_index, context, language).await;
        let questions = questions
            .into_iter()
            .take(MAX_FOLLOW_UP_QUESTIONS)
            .collect::<Vec<_>>();
        if questions.is_empty() {
            return Ok(Vec::new());
        }
        self.persist_follow_up_questions(conversation_id, message_id, &questions)
            .await?;
        Ok(questions)
    }

    async fn persist_follow_up_questions(
        &self,
        conversation_id: &str,
        message_id: &str,
        questions: &[String],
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
        if !set_follow_up_questions(message, questions) {
            return Ok(true);
        }
        store.append_message(conversation_id, message).await?;
        if let Err(error) = store.seal_active(conversation_id).await {
            tracing::warn!("agent conversation compression failed: {error}");
        }
        Ok(true)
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

    async fn maybe_compact_with_cancel(
        &self,
        store: &ConversationStore,
        detail: &mut AgentConversationDetail,
        config: &AiProviderConfig,
        overhead_tokens: u64,
        cancel: Option<&watch::Receiver<bool>>,
    ) -> Result<(), AgentError> {
        let policy = CompactPolicy::from_config(config);
        let last_compaction = latest_compaction(detail).cloned();
        let already_covered = last_compaction
            .as_ref()
            .map(|compaction| compaction.up_to_index.min(detail.messages.len()))
            .unwrap_or(0);
        let summary_tokens = last_compaction
            .as_ref()
            .map(|compaction| estimate_compaction_summary_tokens(&compaction.summary))
            .unwrap_or(0);
        let uncovered_tokens = detail
            .messages
            .get(already_covered..)
            .map(estimate_stored_messages_tokens)
            .unwrap_or(0);
        let used_tokens = summary_tokens.saturating_add(uncovered_tokens);
        let should_compact = if policy.context_window.is_some() {
            let history_budget = u64::try_from(policy.history_budget_for_overhead(overhead_tokens))
                .unwrap_or(u64::MAX);
            used_tokens > history_budget
        } else {
            used_tokens >= policy.threshold_tokens
        };
        if !should_compact {
            return Ok(());
        }
        let cutoff = compaction_cutoff(&detail.messages, already_covered, policy.retain_tail);
        if cutoff <= already_covered
            || !range_has_assistant(&detail.messages, already_covered, cutoff)
        {
            return Ok(());
        }
        let previous_summary = last_compaction
            .as_ref()
            .map(|compaction| compaction.summary.as_str());
        let compacted = &detail.messages[already_covered..cutoff];
        let summary = match llm_compaction_summary_with_cancel(
            config,
            previous_summary,
            compacted,
            cancel.cloned(),
        )
        .await
        {
            Some(summary) => summary,
            None => {
                if cancel.is_some_and(|receiver| *receiver.borrow()) {
                    return Ok(());
                }
                tracing::warn!(
                    conversation_id = %detail.meta.conversation_id,
                    model = %config.model,
                    "agent compaction LLM summary unavailable; using deterministic fallback"
                );
                let fresh = summarize_messages(compacted);
                if fresh.trim().is_empty() {
                    return Ok(());
                }
                merge_compaction_summary(previous_summary, &fresh)
            }
        };
        if summary.trim().is_empty() {
            return Ok(());
        }
        let now = utc_now_rfc3339();
        let compaction = AgentCompaction {
            id: unique_id("compact"),
            summary,
            up_to_index: cutoff,
            created_at: now.clone(),
            model: Some(config.model.clone()),
        };
        let _write_guard = self.conversation_writes.lock().await;
        if cancel.is_some_and(|receiver| *receiver.borrow()) {
            return Ok(());
        }
        if !store.exists(&detail.meta.conversation_id).await? {
            return Ok(());
        }
        let latest_covered = latest_compaction(detail)
            .map(|item| item.up_to_index)
            .unwrap_or(0);
        if cutoff <= latest_covered {
            return Ok(());
        }
        if cancel.is_some_and(|receiver| *receiver.borrow()) {
            return Ok(());
        }
        store
            .append_compaction(&detail.meta.conversation_id, &compaction)
            .await?;
        detail.compactions.push(compaction);
        if now > detail.meta.updated_at {
            detail.meta.updated_at = now.clone();
        }
        detail.meta.compacted_at = Some(now);
        Ok(())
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
        let preamble = build_system_prompt(&active_pdf);
        let user_prompt = build_user_prompt(
            &question,
            &request.context,
            &active_pdf,
            &prompt_images,
            references.len(),
        );
        let prompt = build_prompt_message(&user_prompt, &prompt_images);
        let compact_policy = CompactPolicy::from_config(&config);
        let tool_tokens = self.agent_cache.tool_token_estimate();
        let request_overhead = estimate_request_overhead_tokens(&preamble, &prompt, tool_tokens);
        let default_page_index = request
            .context
            .page_index
            .unwrap_or(0)
            .min(active_pdf.page_count().saturating_sub(1));
        let read_cache =
            prewarm_cache_for_attachment(existing_detail.as_ref(), &active_pdf, default_page_index);
        set_user_model_prompt(&mut user_message, &user_prompt);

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
        let run_started = Instant::now();
        if !is_new_conversation {
            if let Err(error) = self
                .maybe_compact_with_cancel(
                    &store,
                    &mut detail,
                    &config,
                    request_overhead,
                    Some(&cancel_receiver),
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

        let history_budget = compact_policy.history_budget_for_overhead(request_overhead);
        let history = history_messages_with_budget(&detail, Some(&user_message.id), history_budget);
        let reasoning = request.reasoning;
        let use_cache_retention = config.supports_prompt_cache_retention();
        let max_tokens = effective_max_tokens(&config, compact_policy);
        let sink = Arc::new(RunEventSink::new(Arc::clone(&emit)));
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
        });
        let tool_context = ToolContext::new().with_scope(runtime);
        let mut output = execute_agent_run_with_context(
            agent,
            tool_context,
            &preamble,
            RunContextBudget {
                policy: compact_policy,
                tool_tokens,
            },
            history,
            prompt,
            reasoning,
            use_cache_retention,
            max_tokens,
            &conversation_id,
            &run_id,
            Arc::clone(&sink),
            cancel_receiver,
        )
        .await;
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
            });
            return Ok(());
        }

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
        });
        Ok(())
    }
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

fn effective_max_tokens(config: &AiProviderConfig, policy: CompactPolicy) -> Option<u64> {
    config
        .max_output_tokens
        .or(policy.max_output_tokens)
        .filter(|value| *value > 0)
        .map(u64::from)
}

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
    use crate::{
        pdf_context::IndexedPdf, protocol::AgentContextSnapshot, tools::build_tools_with_runtime,
    };
    use dailypaper_storage::{AiProviderModelSpec, AiProviderPatch};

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
                < CompactPolicy::from_config(&config).threshold_tokens
        );

        service
            .maybe_compact(&store, &mut detail, &config)
            .await
            .expect("small history compaction check");
        assert!(detail.compactions.is_empty());
        assert_eq!(detail.meta.updated_at, "2026-01-01T00:00:00.000Z");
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
        let policy = CompactPolicy::from_config(&config);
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
        let policy = CompactPolicy::from_config(&config);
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
        let policy = CompactPolicy::from_config(&config);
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
        let policy = CompactPolicy::from_config(&config);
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
        let policy = CompactPolicy::from_config(&config);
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
        assert_eq!(compaction.up_to_index, 41);
        assert!(compaction.summary.chars().count() <= FALLBACK_SUMMARY_MAX_CHARS);
        for index in [0, 19, 39, 40] {
            assert!(
                compaction.summary.contains(&format!("message-{index:02}")),
                "message {index} missing from fallback summary"
            );
        }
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
        let policy = CompactPolicy::from_config(&config);
        let used_tokens = estimate_stored_messages_tokens(&detail.messages);
        assert!(
            used_tokens < u64::try_from(policy.history_budget_for_overhead(0)).unwrap_or(u64::MAX)
        );
        let request_overhead = policy.input_budget.saturating_sub(used_tokens);
        assert!(request_overhead > 0);
        assert!(
            used_tokens
                > u64::try_from(policy.history_budget_for_overhead(request_overhead))
                    .unwrap_or(u64::MAX)
        );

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
        let zero_policy = CompactPolicy::from_config(&zero_config);
        assert_eq!(effective_max_tokens(&zero_config, zero_policy), None);

        let valid_config = compact_config(Some(32_000), Some(1_024));
        let valid_policy = CompactPolicy::from_config(&valid_config);
        assert_eq!(
            effective_max_tokens(&valid_config, valid_policy),
            Some(1_024)
        );

        let fallback_config = compact_config(Some(32_000), None);
        let fallback_policy = CompactPolicy::from_config(&fallback_config);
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
}
