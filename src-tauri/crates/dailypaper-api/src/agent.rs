use std::sync::Arc;

use dailypaper_agent::{
    AgentConversationDetail, AgentConversationSummary, AgentConversationUserMessage,
    AgentRunRequest, AgentService, AgentSnapshotSubmission, AgentStreamChunk,
};
use dailypaper_storage::{AgentSearchHit, PdfAnnotation};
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
        .run(request, emit)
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
