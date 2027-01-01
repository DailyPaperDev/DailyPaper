use std::{str::FromStr, sync::Arc};

use dailypaper_agent::{
    AgentCompaction, AgentCompactionOutcome, AgentConversationDetail, AgentConversationSummary,
    AgentConversationUserMessage, AgentRunRequest, AgentService, AgentSnapshotSubmission,
    AgentStreamChunk, ContextStatus,
};
use dailypaper_storage::{
    AgentMemoryKind, AgentMemoryListQuery, AgentMemoryRecord, AgentMemoryScope,
    AgentMemorySearchHit, AgentMemorySearchQuery, AgentSearchHit, PdfAnnotation,
};
use serde::{Deserialize, Serialize};
use tauri::{State, ipc::Channel};

use crate::validation::clean_paper_id;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationsResponse {
    pub ok: bool,
    pub conversations: Vec<AgentConversationSummary>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationUserMessagesResponse {
    pub ok: bool,
    pub messages: Vec<AgentConversationUserMessage>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentFollowUpQuestionsResponse {
    pub ok: bool,
    pub questions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationResponse {
    pub ok: bool,
    pub conversation: AgentConversationDetail,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_more: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentDeleteConversationResponse {
    pub ok: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSearchResponse {
    pub ok: bool,
    pub hits: Vec<AgentSearchHit>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentResolveAnnotationsResponse {
    pub ok: bool,
    pub annotations: Vec<PdfAnnotation>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentContextStatusResponse {
    pub ok: bool,
    pub status: ContextStatus,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentCompactConversationResponse {
    pub ok: bool,
    pub outcome: AgentCompactionOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction: Option<AgentCompaction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub status: ContextStatus,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSearchMemoriesResponse {
    pub ok: bool,
    pub hits: Vec<AgentMemorySearchHit>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentListMemoriesResponse {
    pub ok: bool,
    pub memories: Vec<AgentMemoryRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentDeleteMemoryResponse {
    pub ok: bool,
    pub deleted: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentResetMemoriesResponse {
    pub ok: bool,
    pub deleted: u64,
}

#[tauri::command]
pub async fn start_agent_run(
    service: State<'_, Arc<AgentService>>,
    request: AgentRunRequest,
    on_event: Channel<AgentStreamChunk>,
) -> Result<(), String> {
    let emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync> = Arc::new(move |chunk| {
        if let Err(error) = on_event.send(chunk) {
            eprintln!("failed to forward agent stream event: {error}");
        }
    });
    service
        .inner()
        .run_with_post_turn(request, emit)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn cancel_agent_run(
    service: State<'_, Arc<AgentService>>,
    run_id: String,
) -> Result<(), String> {
    service
        .inner()
        .cancel_run(&run_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn submit_agent_snapshot(
    service: State<'_, Arc<AgentService>>,
    snapshot: AgentSnapshotSubmission,
) -> Result<(), String> {
    service
        .inner()
        .submit_snapshot(snapshot)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_agent_conversations(
    service: State<'_, Arc<AgentService>>,
    paper_id: Option<String>,
) -> Result<AgentConversationsResponse, String> {
    let paper_id = paper_id.as_deref().map(clean_paper_id).transpose()?;
    let conversations = service
        .inner()
        .list_conversations(paper_id.as_deref())
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentConversationsResponse {
        ok: true,
        conversations,
    })
}

#[tauri::command]
pub async fn get_agent_conversation(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
    before_message_id: Option<String>,
    limit: Option<usize>,
) -> Result<AgentConversationResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let before_message_id = match before_message_id.as_deref().map(str::trim) {
        Some("") => return Err("beforeMessageId 不能为空".to_owned()),
        other => other,
    };
    let window = service
        .inner()
        .get_conversation_window(conversation_id, before_message_id, limit)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentConversationResponse {
        ok: true,
        conversation: window.conversation,
        has_more: window.has_more,
    })
}

#[tauri::command]
pub async fn list_agent_conversation_user_messages(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
) -> Result<AgentConversationUserMessagesResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let messages = service
        .inner()
        .list_conversation_user_messages(conversation_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentConversationUserMessagesResponse { ok: true, messages })
}

#[tauri::command]
pub async fn rename_agent_conversation(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
    title: String,
) -> Result<AgentConversationResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let conversation = service
        .inner()
        .rename_conversation(conversation_id, &title)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentConversationResponse {
        ok: true,
        conversation,
        has_more: false,
    })
}

#[tauri::command]
pub async fn delete_agent_conversation(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
) -> Result<AgentDeleteConversationResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    service
        .inner()
        .delete_conversation(conversation_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentDeleteConversationResponse { ok: true })
}

#[tauri::command]
pub async fn search_agent_conversations(
    service: State<'_, Arc<AgentService>>,
    query: String,
    paper_id: Option<String>,
    limit: Option<usize>,
) -> Result<AgentSearchResponse, String> {
    let paper_id = paper_id.as_deref().map(clean_paper_id).transpose()?;
    let hits = service
        .inner()
        .search_conversations(&query, paper_id.as_deref(), limit)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentSearchResponse { ok: true, hits })
}

#[tauri::command]
pub async fn resolve_agent_annotations(
    service: State<'_, Arc<AgentService>>,
    paper_id: String,
    action: String,
    annotation_ids: Option<Vec<String>>,
    conversation_id: Option<String>,
) -> Result<AgentResolveAnnotationsResponse, String> {
    let paper_id = clean_paper_id(&paper_id)?;
    let annotations = service
        .inner()
        .resolve_annotations(
            &paper_id,
            &action,
            annotation_ids.as_deref(),
            conversation_id.as_deref(),
        )
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentResolveAnnotationsResponse {
        ok: true,
        annotations,
    })
}

#[tauri::command]
pub async fn generate_agent_follow_up_questions(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
    message_id: String,
    provider_id: Option<String>,
    model: Option<String>,
    language: Option<String>,
) -> Result<AgentFollowUpQuestionsResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let message_id = message_id.trim();
    if message_id.is_empty() {
        return Err("messageId 不能为空".to_owned());
    }
    let questions = service
        .inner()
        .generate_follow_up_questions(
            conversation_id,
            message_id,
            provider_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
            model
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
            language
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        )
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentFollowUpQuestionsResponse {
        ok: true,
        questions,
    })
}

#[tauri::command]
pub async fn get_agent_context_status(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
    provider_id: Option<String>,
    model: Option<String>,
) -> Result<AgentContextStatusResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let provider_id = clean_agent_filter(provider_id);
    let model = clean_agent_filter(model);
    let status = service
        .inner()
        .get_context_status(conversation_id, provider_id.as_deref(), model.as_deref())
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentContextStatusResponse { ok: true, status })
}

#[tauri::command]
pub async fn compact_agent_conversation(
    service: State<'_, Arc<AgentService>>,
    conversation_id: String,
    mode: Option<String>,
    provider_id: Option<String>,
    model: Option<String>,
) -> Result<AgentCompactConversationResponse, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("conversationId 不能为空".to_owned());
    }
    let mode = clean_agent_filter(mode);
    let provider_id = clean_agent_filter(provider_id);
    let model = clean_agent_filter(model);
    let result = service
        .inner()
        .compact_conversation(
            conversation_id,
            mode.as_deref(),
            provider_id.as_deref(),
            model.as_deref(),
        )
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentCompactConversationResponse {
        ok: true,
        outcome: result.outcome,
        compaction: result.compaction,
        reason: result.reason,
        message: result.message,
        status: result.status,
    })
}

#[tauri::command]
pub async fn search_agent_memories(
    service: State<'_, Arc<AgentService>>,
    mut query: AgentMemorySearchQuery,
) -> Result<AgentSearchMemoriesResponse, String> {
    query.query = query.query.trim().to_owned();
    query.scope_id = clean_agent_filter(query.scope_id);
    query.paper_id = clean_optional_paper_id(query.paper_id)?;
    query.conversation_id = clean_agent_filter(query.conversation_id);
    let hits = service
        .inner()
        .search_memories(&query)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentSearchMemoriesResponse { ok: true, hits })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn list_agent_memories(
    service: State<'_, Arc<AgentService>>,
    paper_id: Option<String>,
    conversation_id: Option<String>,
    scope: Option<String>,
    scope_id: Option<String>,
    kind: Option<String>,
    include_inactive: Option<bool>,
    limit: Option<usize>,
) -> Result<AgentListMemoriesResponse, String> {
    let scope = parse_agent_memory_scope(scope)?;
    let kind = parse_agent_memory_kind(kind)?;
    let paper_id = clean_optional_paper_id(paper_id)?;
    let conversation_id = clean_agent_filter(conversation_id);
    let mut scope_id = clean_agent_filter(scope_id);
    if scope_id.is_none() {
        scope_id = match scope {
            Some(AgentMemoryScope::Paper) => paper_id.clone(),
            Some(AgentMemoryScope::Conversation) => conversation_id.clone(),
            _ => None,
        };
    }
    let query = AgentMemoryListQuery {
        scope,
        scope_id,
        paper_id,
        conversation_id,
        kind,
        status: None,
        include_inactive: include_inactive.unwrap_or(false),
        limit: limit.unwrap_or(50),
    };
    let memories = service
        .inner()
        .list_memories(&query)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentListMemoriesResponse { ok: true, memories })
}

#[tauri::command]
pub async fn delete_agent_memory(
    service: State<'_, Arc<AgentService>>,
    memory_id: String,
) -> Result<AgentDeleteMemoryResponse, String> {
    let memory_id = memory_id.trim();
    if memory_id.is_empty() {
        return Err("memoryId 不能为空".to_owned());
    }
    let deleted = service
        .inner()
        .delete_memory(memory_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(AgentDeleteMemoryResponse { ok: true, deleted })
}

#[tauri::command]
pub async fn reset_agent_memories(
    service: State<'_, Arc<AgentService>>,
    scope: Option<String>,
    scope_id: Option<String>,
    paper_id: Option<String>,
    conversation_id: Option<String>,
) -> Result<AgentResetMemoriesResponse, String> {
    let scope = parse_agent_memory_scope(scope)?;
    let scope_id = clean_agent_filter(scope_id);
    let paper_id = clean_optional_paper_id(paper_id)?;
    let conversation_id = clean_agent_filter(conversation_id);
    let deleted = if let Some(scope) = scope {
        let scoped_id = match scope {
            AgentMemoryScope::Paper => scope_id
                .or(paper_id)
                .ok_or_else(|| "重置论文记忆时必须提供 scopeId 或 paperId".to_owned())?,
            AgentMemoryScope::Conversation => scope_id
                .or(conversation_id)
                .ok_or_else(|| "重置对话记忆时必须提供 scopeId 或 conversationId".to_owned())?,
            AgentMemoryScope::User => scope_id.unwrap_or_default(),
        };
        service
            .inner()
            .reset_memories(Some(scope), Some(scoped_id.as_str()))
            .await
            .map_err(|error| error.to_string())?
    } else if scope_id.is_some() {
        service
            .inner()
            .reset_memories(None, scope_id.as_deref())
            .await
            .map_err(|error| error.to_string())?
    } else if paper_id.is_some() || conversation_id.is_some() {
        let mut total = 0u64;
        if let Some(paper_id) = paper_id.as_deref() {
            total = total.saturating_add(
                service
                    .inner()
                    .reset_memories(Some(AgentMemoryScope::Paper), Some(paper_id))
                    .await
                    .map_err(|error| error.to_string())?,
            );
        }
        if let Some(conversation_id) = conversation_id.as_deref() {
            total = total.saturating_add(
                service
                    .inner()
                    .reset_memories(Some(AgentMemoryScope::Conversation), Some(conversation_id))
                    .await
                    .map_err(|error| error.to_string())?,
            );
        }
        total
    } else {
        service
            .inner()
            .reset_memories(None, None)
            .await
            .map_err(|error| error.to_string())?
    };
    Ok(AgentResetMemoriesResponse { ok: true, deleted })
}

fn clean_agent_filter(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn clean_optional_paper_id(value: Option<String>) -> Result<Option<String>, String> {
    clean_agent_filter(value)
        .map(|value| clean_paper_id(&value))
        .transpose()
}

fn parse_agent_memory_scope(value: Option<String>) -> Result<Option<AgentMemoryScope>, String> {
    let Some(value) = clean_agent_filter(value) else {
        return Ok(None);
    };
    if value.eq_ignore_ascii_case("all") {
        return Ok(None);
    }
    AgentMemoryScope::from_str(&value.to_ascii_lowercase())
        .map(Some)
        .map_err(|error| error.to_string())
}

fn parse_agent_memory_kind(value: Option<String>) -> Result<Option<AgentMemoryKind>, String> {
    let Some(value) = clean_agent_filter(value) else {
        return Ok(None);
    };
    AgentMemoryKind::from_str(&value.to_ascii_lowercase())
        .map(Some)
        .map_err(|error| error.to_string())
}
