use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use dailypaper_paths::set_private_directory_permissions;
use dailypaper_storage::{AgentConversationIndexRow, AgentMessageIndexEntry, Storage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::{
    error::AgentError,
    util::{truncate_chars, utc_now_rfc3339},
};

const MAX_CONVERSATION_ID_CHARS: usize = 128;
const MAX_CONVERSATION_TITLE_CHARS: usize = 120;
const MAX_PREVIEW_CHARS: usize = 120;
const MAX_SEARCH_TEXT_CHARS: usize = 12_000;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationMeta {
    pub conversation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub message_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compacted_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationSummary {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub preview: String,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compacted_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentStoredMessage {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub parts: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentCompaction {
    pub id: String,
    pub summary: String,
    pub up_to_index: usize,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationDetail {
    pub meta: AgentConversationMeta,
    pub messages: Vec<AgentStoredMessage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compactions: Vec<AgentCompaction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum ConversationLine {
    Meta { meta: AgentConversationMeta },
    Message { message: AgentStoredMessage },
    Compaction { compaction: AgentCompaction },
}

#[derive(Clone, Debug)]
pub struct ConversationStore {
    root: PathBuf,
}

impl ConversationStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn conversation_path(&self, conversation_id: &str) -> Result<PathBuf, AgentError> {
        validate_conversation_id(conversation_id)?;
        Ok(self.root.join(format!("{conversation_id}.jsonl")))
    }

    pub async fn create(&self, meta: &AgentConversationMeta) -> Result<(), AgentError> {
        validate_conversation_id(&meta.conversation_id)?;
        ensure_private_dir(&self.root)?;
        self.append_line(
            &meta.conversation_id,
            &ConversationLine::Meta { meta: meta.clone() },
        )
        .await
    }

    pub async fn append_meta(&self, meta: &AgentConversationMeta) -> Result<(), AgentError> {
        self.append_line(
            &meta.conversation_id,
            &ConversationLine::Meta { meta: meta.clone() },
        )
        .await
    }

    pub async fn rename(
        &self,
        conversation_id: &str,
        title: &str,
    ) -> Result<AgentConversationDetail, AgentError> {
        let title = normalize_conversation_title(title)?;
        let mut detail = self.load(conversation_id).await?;
        detail.meta.title = title;
        self.append_meta(&detail.meta).await?;
        Ok(detail)
    }

    pub async fn append_message(
        &self,
        conversation_id: &str,
        message: &AgentStoredMessage,
    ) -> Result<(), AgentError> {
        self.append_line(
            conversation_id,
            &ConversationLine::Message {
                message: message.clone(),
            },
        )
        .await
    }

    pub async fn append_compaction(
        &self,
        conversation_id: &str,
        compaction: &AgentCompaction,
    ) -> Result<(), AgentError> {
        self.append_line(
            conversation_id,
            &ConversationLine::Compaction {
                compaction: compaction.clone(),
            },
        )
        .await
    }

    async fn append_line(
        &self,
        conversation_id: &str,
        line: &ConversationLine,
    ) -> Result<(), AgentError> {
        let path = self.conversation_path(conversation_id)?;
        let mut payload = serde_json::to_vec(line)?;
        payload.push(b'\n');
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .await?;
        file.write_all(&payload).await?;
        file.flush().await?;
        file.sync_data().await?;
        dailypaper_paths::set_private_file_permissions(&path)?;
        Ok(())
    }

    pub async fn load(&self, conversation_id: &str) -> Result<AgentConversationDetail, AgentError> {
        let path = self.conversation_path(conversation_id)?;
        let content = match tokio::fs::read_to_string(&path).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(AgentError::not_found("对话不存在"));
            }
            Err(error) => return Err(AgentError::Io(error)),
        };
        conversation_from_jsonl(conversation_id, &content)
    }

    pub async fn exists(&self, conversation_id: &str) -> Result<bool, AgentError> {
        let path = self.conversation_path(conversation_id)?;
        match tokio::fs::metadata(&path).await {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(AgentError::Io(error)),
        }
    }

    pub async fn delete(&self, conversation_id: &str) -> Result<bool, AgentError> {
        let path = self.conversation_path(conversation_id)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(AgentError::Io(error)),
        }
    }

    pub async fn list(&self) -> Result<Vec<AgentConversationSummary>, AgentError> {
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(AgentError::Io(error)),
        };
        let mut summaries = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(conversation_id) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            let Ok(detail) = self.load(conversation_id).await else {
                continue;
            };
            summaries.push(summary_from_detail(&detail));
        }
        summaries.sort_by(|left, right| {
            right
                .updated_at
                .cmp(&left.updated_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(summaries)
    }
}

pub fn conversation_from_jsonl(
    conversation_id: &str,
    content: &str,
) -> Result<AgentConversationDetail, AgentError> {
    let now = utc_now_rfc3339();
    let mut meta: Option<AgentConversationMeta> = None;
    let mut messages: Vec<AgentStoredMessage> = Vec::new();
    let mut compactions: Vec<AgentCompaction> = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(parsed) = serde_json::from_str::<ConversationLine>(trimmed) else {
            continue;
        };
        match parsed {
            ConversationLine::Meta { meta: next } => meta = Some(next),
            ConversationLine::Message { message } => {
                if let Some(existing) = messages.iter_mut().find(|item| item.id == message.id) {
                    *existing = message;
                } else {
                    messages.push(message);
                }
            }
            ConversationLine::Compaction { compaction } => {
                if !compactions.iter().any(|item| item.id == compaction.id) {
                    compactions.push(compaction);
                }
            }
        }
    }
    let mut meta = meta.unwrap_or_else(|| AgentConversationMeta {
        conversation_id: conversation_id.to_owned(),
        paper_id: None,
        attachment_id: None,
        title: String::new(),
        created_at: now.clone(),
        updated_at: now.clone(),
        message_count: 0,
        compacted_at: None,
    });
    meta.conversation_id = conversation_id.to_owned();
    meta.message_count = u32::try_from(messages.len()).unwrap_or(u32::MAX);
    if meta.title.trim().is_empty() {
        meta.title = derive_title(&messages);
    }
    for message in &mut messages {
        if message.created_at.as_deref().is_none_or(str::is_empty) {
            message.created_at = Some(meta.updated_at.clone());
        }
    }
    if let Some(latest) = messages
        .iter()
        .filter_map(|item| item.created_at.as_deref())
        .max()
        && latest > meta.updated_at.as_str()
    {
        meta.updated_at = latest.to_owned();
    }
    if let Some(last) = compactions.last() {
        if last.created_at > meta.updated_at {
            meta.updated_at = last.created_at.clone();
        }
        if meta.compacted_at.is_none()
            || meta.compacted_at.as_deref() < Some(last.created_at.as_str())
        {
            meta.compacted_at = Some(last.created_at.clone());
        }
    }
    Ok(AgentConversationDetail {
        meta,
        messages,
        compactions,
    })
}

fn summary_from_detail(detail: &AgentConversationDetail) -> AgentConversationSummary {
    AgentConversationSummary {
        id: detail.meta.conversation_id.clone(),
        paper_id: detail.meta.paper_id.clone(),
        attachment_id: detail.meta.attachment_id.clone(),
        title: detail.meta.title.clone(),
        preview: conversation_preview(&detail.messages),
        created_at: detail.meta.created_at.clone(),
        updated_at: detail.meta.updated_at.clone(),
        message_count: detail.meta.message_count,
        compacted_at: detail.meta.compacted_at.clone(),
    }
}

fn derive_title(messages: &[AgentStoredMessage]) -> String {
    let first_user = messages.iter().find(|message| message.role == "user");
    let text = first_user
        .map(|message| message_text(message, false, false))
        .unwrap_or_default();
    let title = truncate_chars(text.trim(), 48);
    if title.is_empty() {
        "新对话".to_owned()
    } else {
        title
    }
}

fn normalize_conversation_title(title: &str) -> Result<String, AgentError> {
    let collapsed = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return Err(AgentError::validation("对话标题不能为空"));
    }
    Ok(truncate_chars(&collapsed, MAX_CONVERSATION_TITLE_CHARS))
}

fn conversation_preview(messages: &[AgentStoredMessage]) -> String {
    let first_user = messages.iter().find(|message| message.role == "user");
    truncate_chars(
        first_user
            .map(|message| message_text(message, false, false))
            .unwrap_or_default()
            .trim(),
        MAX_PREVIEW_CHARS,
    )
}

pub fn message_text(
    message: &AgentStoredMessage,
    include_reasoning: bool,
    include_tools: bool,
) -> String {
    let mut chunks = Vec::new();
    for part in &message.parts {
        let Some(kind) = part.get("type").and_then(Value::as_str) else {
            continue;
        };
        match kind {
            "text" => {
                if let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.trim().is_empty()
                {
                    chunks.push(text.trim().to_owned());
                }
            }
            "reasoning" if include_reasoning => {
                if let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.trim().is_empty()
                {
                    chunks.push(format!("[思考] {}", text.trim()));
                }
            }
            "dynamic-tool" if include_tools => {
                let name = part
                    .get("toolName")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let input = part
                    .get("input")
                    .map(|value| truncate_chars(&value.to_string(), 500))
                    .unwrap_or_default();
                let output = part
                    .get("output")
                    .map(|value| truncate_chars(&value.to_string(), 2000))
                    .or_else(|| {
                        part.get("errorText")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                    })
                    .unwrap_or_default();
                chunks.push(format!("[工具 {name}] 输入: {input} 输出: {output}"));
            }
            "source-document" => {
                if let Some(title) = part.get("title").and_then(Value::as_str)
                    && !title.trim().is_empty()
                {
                    chunks.push(format!("[来源] {}", title.trim()));
                }
            }
            "file" => {
                if let Some(name) = part.get("filename").and_then(Value::as_str)
                    && !name.trim().is_empty()
                {
                    chunks.push(format!("[图片] {name}"));
                }
            }
            _ => {}
        }
    }
    chunks.join("\n")
}

pub fn conversation_detail_index(
    detail: &AgentConversationDetail,
) -> (AgentConversationIndexRow, Vec<AgentMessageIndexEntry>) {
    let row = AgentConversationIndexRow {
        conversation_id: detail.meta.conversation_id.clone(),
        paper_id: detail.meta.paper_id.clone(),
        attachment_id: detail.meta.attachment_id.clone(),
        title: detail.meta.title.clone(),
        created_at: detail.meta.created_at.clone(),
        updated_at: detail.meta.updated_at.clone(),
        message_count: detail.meta.message_count,
        compacted_at: detail.meta.compacted_at.clone(),
    };
    let entries = detail
        .messages
        .iter()
        .filter_map(|message| {
            let text = truncate_chars(&message_text(message, true, true), MAX_SEARCH_TEXT_CHARS);
            if text.trim().is_empty() {
                return None;
            }
            Some(AgentMessageIndexEntry {
                message_id: message.id.clone(),
                role: message.role.clone(),
                text,
                created_at: message
                    .created_at
                    .clone()
                    .unwrap_or_else(|| detail.meta.updated_at.clone()),
            })
        })
        .collect();
    (row, entries)
}

pub async fn sync_conversation_index(
    storage: &Storage,
    detail: &AgentConversationDetail,
) -> Result<(), AgentError> {
    let (row, entries) = conversation_detail_index(detail);
    // Replace messages before upserting the conversation row so the row acts as
    // the commit marker for staleness detection in `ensure_search_index_ready`.
    storage
        .agent_replace_messages(&detail.meta.conversation_id, &entries)
        .await?;
    storage.agent_upsert_conversation(&row).await?;
    Ok(())
}

pub async fn rebuild_search_index(
    storage: &Storage,
    store: &ConversationStore,
) -> Result<usize, AgentError> {
    let summaries = store.list().await?;
    let mut rows = Vec::with_capacity(summaries.len());
    for summary in &summaries {
        let detail = store.load(&summary.id).await?;
        rows.push(conversation_detail_index(&detail));
    }
    storage.agent_rebuild_search_index(&rows).await?;
    Ok(rows.len())
}

pub async fn ensure_search_index_ready(
    storage: &Storage,
    store: &ConversationStore,
) -> Result<(), AgentError> {
    let summaries = store.list().await?;
    let db_rows = storage.agent_list_conversations(None).await?;
    if !search_index_matches(&summaries, &db_rows) {
        rebuild_search_index(storage, store).await?;
    }
    Ok(())
}

fn search_index_matches(
    summaries: &[AgentConversationSummary],
    db_rows: &[AgentConversationIndexRow],
) -> bool {
    if summaries.len() != db_rows.len() {
        return false;
    }
    let mut rows_by_id = db_rows
        .iter()
        .map(|row| (row.conversation_id.as_str(), row))
        .collect::<HashMap<_, _>>();
    for summary in summaries {
        let Some(row) = rows_by_id.remove(summary.id.as_str()) else {
            return false;
        };
        if row.paper_id != summary.paper_id
            || row.attachment_id != summary.attachment_id
            || row.title != summary.title
            || row.created_at != summary.created_at
            || row.updated_at != summary.updated_at
            || row.message_count != summary.message_count
            || row.compacted_at != summary.compacted_at
        {
            return false;
        }
    }
    rows_by_id.is_empty()
}

pub fn sanitize_parts(parts: &[Value]) -> Vec<Value> {
    parts.iter().map(sanitize_value).collect()
}

fn sanitize_value(value: &Value) -> Value {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.starts_with("data:") {
                Value::String("[inline-data-omitted]".to_owned())
            } else if text.len() > 16_384 && looks_like_base64(text) {
                Value::String("[base64-omitted]".to_owned())
            } else {
                value.clone()
            }
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_value).collect()),
        Value::Object(map) => {
            let mut clean = serde_json::Map::with_capacity(map.len());
            for (key, item) in map {
                if matches!(key.as_str(), "data" | "dataBase64" | "base64") && item.is_string() {
                    clean.insert(key.clone(), Value::String("[base64-omitted]".to_owned()));
                    continue;
                }
                clean.insert(key.clone(), sanitize_value(item));
            }
            Value::Object(clean)
        }
        other => other.clone(),
    }
}

fn looks_like_base64(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'\n' | b'\r')
    }) && trimmed.len() % 4 == 0
}

fn validate_conversation_id(conversation_id: &str) -> Result<(), AgentError> {
    let trimmed = conversation_id.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CONVERSATION_ID_CHARS {
        return Err(AgentError::validation("对话 ID 无效"));
    }
    if !trimmed
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AgentError::validation("对话 ID 无效"));
    }
    Ok(())
}

fn ensure_private_dir(path: &Path) -> Result<(), AgentError> {
    std::fs::create_dir_all(path)?;
    set_private_directory_permissions(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_meta(id: &str) -> AgentConversationMeta {
        AgentConversationMeta {
            conversation_id: id.to_owned(),
            paper_id: Some("paper-1".to_owned()),
            attachment_id: None,
            title: "Test".to_owned(),
            created_at: "2026-01-01T00:00:00.000Z".to_owned(),
            updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
            message_count: 0,
            compacted_at: None,
        }
    }

    #[test]
    fn jsonl_replay_keeps_latest_message_and_compaction() {
        let content = [
            serde_json::to_string(&ConversationLine::Meta {
                meta: sample_meta("conv-1"),
            })
            .unwrap(),
            serde_json::to_string(&ConversationLine::Message {
                message: AgentStoredMessage {
                    id: "m1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "hello"})],
                    metadata: None,
                    created_at: Some("2026-01-01T00:00:01.000Z".to_owned()),
                },
            })
            .unwrap(),
            serde_json::to_string(&ConversationLine::Compaction {
                compaction: AgentCompaction {
                    id: "c1".to_owned(),
                    summary: "summary".to_owned(),
                    up_to_index: 1,
                    created_at: "2026-01-01T00:00:02.000Z".to_owned(),
                    model: None,
                },
            })
            .unwrap(),
        ]
        .join("\n");
        let detail = conversation_from_jsonl("conv-1", &content).expect("replay");
        assert_eq!(detail.messages.len(), 1);
        assert_eq!(detail.meta.message_count, 1);
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.meta.title, "Test");
        assert_eq!(conversation_preview(&detail.messages), "hello");
    }

    #[test]
    fn jsonl_replay_uses_latest_message_timestamp_and_compaction_time() {
        let content = [
            serde_json::to_string(&ConversationLine::Meta {
                meta: sample_meta("conv-1"),
            })
            .unwrap(),
            serde_json::to_string(&ConversationLine::Message {
                message: AgentStoredMessage {
                    id: "m1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "first"})],
                    metadata: None,
                    created_at: Some("2026-01-01T00:00:05.000Z".to_owned()),
                },
            })
            .unwrap(),
            serde_json::to_string(&ConversationLine::Message {
                message: AgentStoredMessage {
                    id: "m2".to_owned(),
                    role: "assistant".to_owned(),
                    parts: vec![json!({"type": "text", "text": "second"})],
                    metadata: None,
                    created_at: Some("2026-01-01T00:00:03.000Z".to_owned()),
                },
            })
            .unwrap(),
            serde_json::to_string(&ConversationLine::Compaction {
                compaction: AgentCompaction {
                    id: "c1".to_owned(),
                    summary: "summary".to_owned(),
                    up_to_index: 1,
                    created_at: "2026-01-01T00:00:09.000Z".to_owned(),
                    model: None,
                },
            })
            .unwrap(),
        ]
        .join("\n");
        let detail = conversation_from_jsonl("conv-1", &content).expect("replay");
        assert_eq!(detail.meta.updated_at, "2026-01-01T00:00:09.000Z");
        assert_eq!(
            detail.meta.compacted_at.as_deref(),
            Some("2026-01-01T00:00:09.000Z")
        );
    }

    #[tokio::test]
    async fn store_lists_and_loads_conversations() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ConversationStore::new(root.path().join("conversations"));
        store.create(&sample_meta("conv-1")).await.expect("create");
        store
            .append_message(
                "conv-1",
                &AgentStoredMessage {
                    id: "m1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "first question"})],
                    metadata: None,
                    created_at: Some(utc_now_rfc3339()),
                },
            )
            .await
            .expect("append");
        let summaries = store.list().await.expect("list");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].id, "conv-1");
        assert_eq!(summaries[0].preview, "first question");
    }

    #[tokio::test]
    async fn store_renames_conversation_and_persists_latest_title() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ConversationStore::new(root.path().join("conversations"));
        store.create(&sample_meta("conv-1")).await.expect("create");

        let renamed = store
            .rename("conv-1", "  New\n title  ")
            .await
            .expect("rename");
        assert_eq!(renamed.meta.title, "New title");
        assert_eq!(
            store.load("conv-1").await.expect("load").meta.title,
            "New title"
        );
        assert_eq!(store.list().await.expect("list")[0].title, "New title");
        assert!(store.rename("conv-1", "   ").await.is_err());
    }

    #[test]
    fn sanitize_parts_removes_base64_payloads() {
        let parts = vec![json!({
            "type": "file",
            "url": "data:image/png;base64,AAAA",
            "data": "YWJjZA==",
        })];
        let cleaned = sanitize_parts(&parts);
        assert_eq!(cleaned[0]["url"], "[inline-data-omitted]");
        assert_eq!(cleaned[0]["data"], "[base64-omitted]");
    }

    #[tokio::test]
    async fn store_reports_existence_and_deletes_conversation() {
        let root = tempfile::tempdir().expect("tempdir");
        let store = ConversationStore::new(root.path().join("conversations"));
        store.create(&sample_meta("conv-1")).await.expect("create");
        assert!(store.exists("conv-1").await.expect("exists"));
        assert!(store.delete("conv-1").await.expect("delete"));
        assert!(!store.exists("conv-1").await.expect("exists after delete"));
        assert!(!store.delete("conv-1").await.expect("delete missing"));
        assert!(store.load("conv-1").await.is_err());
        assert!(store.exists("../bad").await.is_err());
    }
}
