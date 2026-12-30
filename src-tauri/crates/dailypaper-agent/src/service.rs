use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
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
    conversation::{
        AgentCompaction, AgentConversationDetail, AgentConversationMeta, AgentConversationSummary,
        AgentConversationWindow, AgentStoredMessage, ConversationStore, ensure_search_index_ready,
        paginate_conversation, sanitize_parts, sync_conversation_index,
    },
    error::AgentError,
    pdf_context::{IndexedPdf, paper_references, resolve_active_pdf},
    prompt::{
        AgentPromptImage, build_prompt_message, build_system_prompt, build_user_prompt,
        estimate_stored_message_tokens, estimate_stored_messages_tokens, history_messages,
        summary_text, user_requests_annotation_delete, user_requests_annotation_update,
        user_requests_highlight,
    },
    protocol::{AgentRunContext, AgentRunRequest, AgentSnapshotSubmission, AgentStreamChunk},
    runner::{AgentCache, RunEventSink, execute_agent_run_with_context},
    search::LiteratureSearch,
    tools::{SnapshotHub, ToolRuntime, build_tools, prewarm_read_cache},
    util::{
        decode_base64_image, encode_base64, is_svg_media_type, truncate_chars, unique_id,
        utc_now_rfc3339,
    },
};

const MAX_SEARCH_LIMIT: usize = 100;
const AUTOMATIC_COMPACT_AFTER: usize = 24;
const AUTOMATIC_COMPACT_TOKENS: u64 = 48_000;
const COMPACT_KEEP_RECENT: usize = 8;
const COMPACT_KEEP_RECENT_TOKENS: u64 = 12_000;
const COMPACT_MIN_NEW_MESSAGES: usize = 16;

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
    conversation_writes: TokioMutex<()>,
}

struct RunGuard<'a> {
    runs: &'a Mutex<HashMap<String, ActiveRun>>,
    snapshots: &'a SnapshotHub,
    run_id: String,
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
            conversation_writes: TokioMutex::new(()),
        }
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
        let config = AiProviderConfig::new(provider_type, secret.base_url, model, secret.api_key);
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

    async fn maybe_compact(
        &self,
        store: &ConversationStore,
        detail: &mut AgentConversationDetail,
        model: &str,
    ) -> Result<(), AgentError> {
        let last_compaction = detail.compactions.last().cloned();
        let already_covered = last_compaction
            .as_ref()
            .map(|compaction| compaction.up_to_index)
            .unwrap_or(0);
        let uncovered_count = detail.messages.len().saturating_sub(already_covered);
        let uncovered_tokens = detail
            .messages
            .get(already_covered..)
            .map(estimate_stored_messages_tokens)
            .unwrap_or(0);
        let message_trigger = detail.messages.len() >= AUTOMATIC_COMPACT_AFTER
            && uncovered_count >= COMPACT_MIN_NEW_MESSAGES;
        let token_trigger = uncovered_tokens > AUTOMATIC_COMPACT_TOKENS;
        if !message_trigger && !token_trigger {
            return Ok(());
        }
        let cutoff = compaction_cutoff(&detail.messages, already_covered);
        if cutoff <= already_covered {
            return Ok(());
        }
        let mut summary = last_compaction
            .as_ref()
            .map(|compaction| truncate_chars(&compaction.summary, 3000))
            .unwrap_or_default();
        let fresh = summarize_messages(&detail.messages[already_covered..cutoff]);
        if !summary.is_empty() && !fresh.is_empty() {
            summary.push('\n');
        }
        summary.push_str(&fresh);
        if summary.trim().is_empty() {
            return Ok(());
        }
        let now = utc_now_rfc3339();
        let compaction = AgentCompaction {
            id: unique_id("compact"),
            summary: truncate_chars(&summary, 8000),
            up_to_index: cutoff,
            created_at: now.clone(),
            model: Some(model.to_owned()),
        };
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
        let existing_detail = if let Some(conversation_id) = request
            .conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(store.load(conversation_id).await?)
        } else {
            None
        };
        let conversation_id = existing_detail
            .as_ref()
            .map(|detail| detail.meta.conversation_id.clone())
            .unwrap_or_else(|| unique_id("conversation"));
        let run_id = unique_id("run");
        let (cancel_sender, cancel_receiver) = watch::channel(false);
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
            return Ok(());
        }
        detail.meta.message_count = u32::try_from(detail.messages.len()).unwrap_or(u32::MAX);
        detail.meta.updated_at = utc_now_rfc3339();

        let prompt = build_prompt_message(&user_prompt, &prompt_images);
        let history = history_messages(&detail, Some(&user_message.id));
        let reasoning = request.reasoning;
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
        });
        let tool_context = ToolContext::new().with_scope(runtime);
        let run_started = Instant::now();
        let mut output = execute_agent_run_with_context(
            agent,
            tool_context,
            &preamble,
            history,
            prompt,
            reasoning,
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
                if let Err(error) = self.maybe_compact(&store, &mut detail, &config.model).await {
                    tracing::warn!("agent conversation compaction failed: {error}");
                }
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

fn compaction_cutoff(messages: &[AgentStoredMessage], already_covered: usize) -> usize {
    let mut cutoff = messages.len();
    let mut kept_messages = 0usize;
    let mut kept_tokens = 0u64;
    for (index, message) in messages.iter().enumerate().rev() {
        if index < already_covered || kept_messages >= COMPACT_KEEP_RECENT {
            break;
        }
        let cost = estimate_stored_message_tokens(message);
        if kept_messages > 0 && kept_tokens.saturating_add(cost) > COMPACT_KEEP_RECENT_TOKENS {
            break;
        }
        kept_messages += 1;
        kept_tokens = kept_tokens.saturating_add(cost);
        cutoff = index;
    }
    cutoff.max(already_covered)
}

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

fn summarize_messages(messages: &[AgentStoredMessage]) -> String {
    let mut lines = Vec::new();
    for message in messages {
        let text = summary_text(message);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let role = if message.role == "user" {
            "User"
        } else {
            "Assistant"
        };
        lines.push(format!("{role}: {}", truncate_chars(text, 1200)));
        if lines.len() >= 24 {
            break;
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pdf_context::IndexedPdf, protocol::AgentContextSnapshot, tools::build_tools_with_runtime,
    };
    use dailypaper_storage::AiProviderPatch;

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

    fn stored_message(id: &str, role: &str, text: &str) -> AgentStoredMessage {
        AgentStoredMessage {
            id: id.to_owned(),
            role: role.to_owned(),
            parts: vec![json!({"type": "text", "text": text})],
            metadata: None,
            created_at: Some("2026-01-01T00:00:00.000Z".to_owned()),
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
    async fn maybe_compact_appends_compaction_and_advances_updated_at() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: "conv-compact".to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: None,
                title: "Compaction".to_owned(),
                created_at: "2026-01-01T00:00:00.000Z".to_owned(),
                updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
                message_count: 24,
                compacted_at: None,
            },
            messages: (0..24)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(&format!("m{index}"), role, &format!("message {index}"))
                })
                .collect(),
            compactions: Vec::new(),
        };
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
        detail.messages[5].parts.push(json!({
            "type": "dynamic-tool",
            "toolName": "read_page",
            "toolCallId": "call-5",
            "state": "output-available",
            "input": {"pageIndex": 2},
            "output": {"markdown": "cached page"}
        }));

        service
            .maybe_compact(&store, &mut detail, "test-model")
            .await
            .expect("compact");
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.compactions[0].up_to_index, 16);
        assert_eq!(detail.compactions[0].model.as_deref(), Some("test-model"));
        let compacted_at = detail.meta.compacted_at.clone().expect("compacted_at");
        assert_eq!(detail.meta.updated_at, compacted_at);
        assert!(detail.meta.updated_at.as_str() > "2026-01-01T00:00:00.000Z");

        let loaded = store.load("conv-compact").await.expect("load");
        assert_eq!(loaded.compactions.len(), 1);
        assert!(loaded.compactions[0].summary.contains("message 0"));
        assert!(loaded.compactions[0].summary.contains("message 15"));
        assert!(loaded.compactions[0].summary.contains("[tool read_page]"));
        assert!(!loaded.compactions[0].summary.contains("message 16"));

        service
            .maybe_compact(&store, &mut detail, "test-model")
            .await
            .expect("no-op compaction");
        assert_eq!(detail.compactions.len(), 1);

        for index in 24..32 {
            let role = if index % 2 == 0 { "user" } else { "assistant" };
            detail.messages.push(stored_message(
                &format!("m{index}"),
                role,
                &format!("message {index}"),
            ));
        }
        service
            .maybe_compact(&store, &mut detail, "test-model")
            .await
            .expect("second compaction");
        assert_eq!(detail.compactions.len(), 2);
        assert_eq!(detail.compactions[1].up_to_index, 24);
        assert!(detail.compactions[1].summary.contains("message 16"));
        assert!(detail.compactions[1].summary.contains("message 23"));
    }

    #[tokio::test]
    async fn maybe_compact_triggers_for_oversized_token_history() {
        let (temp, service) = test_service().await;
        let store = ConversationStore::new(temp.path().join("conversations"));
        let mut detail = AgentConversationDetail {
            meta: AgentConversationMeta {
                conversation_id: "conv-compact-tokens".to_owned(),
                paper_id: Some("paper-1".to_owned()),
                attachment_id: None,
                title: "Token compaction".to_owned(),
                created_at: "2026-01-01T00:00:00.000Z".to_owned(),
                updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
                message_count: 16,
                compacted_at: None,
            },
            messages: (0..16)
                .map(|index| {
                    let role = if index % 2 == 0 { "user" } else { "assistant" };
                    stored_message(
                        &format!("huge-{index}"),
                        role,
                        &format!("message {index} {}", "detail ".repeat(2200)),
                    )
                })
                .collect(),
            compactions: Vec::new(),
        };
        assert!(estimate_stored_messages_tokens(&detail.messages) > AUTOMATIC_COMPACT_TOKENS);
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
            .maybe_compact(&store, &mut detail, "test-model")
            .await
            .expect("token compaction");
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.compactions[0].up_to_index, 13);
        assert!(detail.compactions[0].summary.contains("message 0"));
        assert!(detail.compactions[0].summary.contains("message 12"));
        assert!(!detail.compactions[0].summary.contains("message 13"));

        service
            .maybe_compact(&store, &mut detail, "test-model")
            .await
            .expect("no duplicate compaction");
        assert_eq!(detail.compactions.len(), 1);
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
        let selected = service
            .active_provider(None, Some("  model-b  "))
            .await
            .expect("selected model");
        assert_eq!(selected.model, "model-b");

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
}
