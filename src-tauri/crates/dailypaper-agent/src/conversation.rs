use std::{
    collections::{BTreeSet, HashMap},
    io,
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
const MAX_OUTLINE_TEXT_CHARS: usize = 240;
pub const CONVERSATION_SEGMENT_MAX_BYTES: u64 = 1024 * 1024;
pub const CONVERSATION_PAGE_DEFAULT_LIMIT: usize = 40;
pub const CONVERSATION_PAGE_MAX_LIMIT: usize = 200;
const CONVERSATION_SEGMENT_PREFIX: &str = ".part-";
const CONVERSATION_SEGMENT_SUFFIX: &str = ".jsonl.zst";
const ZSTD_COMPRESSION_LEVEL: i32 = 3;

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

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationUserMessage {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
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

pub fn latest_compaction(detail: &AgentConversationDetail) -> Option<&AgentCompaction> {
    detail
        .compactions
        .iter()
        .max_by_key(|compaction| compaction.up_to_index)
}

pub fn conversation_user_messages(
    detail: &AgentConversationDetail,
) -> Vec<AgentConversationUserMessage> {
    detail
        .messages
        .iter()
        .filter(|message| message.role == "user")
        .filter_map(|message| {
            let mut text = message_text(message, false, false);
            text = text.trim().to_owned();
            if text.is_empty()
                && message.parts.iter().any(|part| {
                    matches!(
                        part.get("type").and_then(Value::as_str),
                        Some("file" | "image" | "attachment")
                    )
                })
            {
                text = "[Attachment]".to_owned();
            }
            if text.is_empty() {
                return None;
            }
            Some(AgentConversationUserMessage {
                id: message.id.clone(),
                text: truncate_chars(&text, MAX_OUTLINE_TEXT_CHARS),
                created_at: message.created_at.clone(),
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentConversationWindow {
    pub conversation: AgentConversationDetail,
    pub has_more: bool,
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
    segment_max_bytes: u64,
}

impl ConversationStore {
    pub fn new(root: PathBuf) -> Self {
        Self::with_segment_max_bytes(root, CONVERSATION_SEGMENT_MAX_BYTES)
    }

    pub fn with_segment_max_bytes(root: PathBuf, segment_max_bytes: u64) -> Self {
        Self {
            root,
            segment_max_bytes: segment_max_bytes.max(1),
        }
    }

    pub fn conversation_path(&self, conversation_id: &str) -> Result<PathBuf, AgentError> {
        validate_conversation_id(conversation_id)?;
        Ok(self.root.join(format!("{conversation_id}.jsonl")))
    }

    fn segment_path(&self, conversation_id: &str, sequence: u64) -> Result<PathBuf, AgentError> {
        validate_conversation_id(conversation_id)?;
        Ok(self.root.join(format!(
            "{conversation_id}{CONVERSATION_SEGMENT_PREFIX}{sequence:06}{CONVERSATION_SEGMENT_SUFFIX}"
        )))
    }

    fn segment_temp_path(
        &self,
        conversation_id: &str,
        sequence: u64,
    ) -> Result<PathBuf, AgentError> {
        validate_conversation_id(conversation_id)?;
        Ok(self.root.join(format!(
            ".{conversation_id}{CONVERSATION_SEGMENT_PREFIX}{sequence:06}.tmp"
        )))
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
        self.seal_active(conversation_id).await?;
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
        ensure_private_dir(&self.root)?;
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
        let size = file.metadata().await?.len();
        drop(file);
        if size >= self.segment_max_bytes {
            self.seal_active(conversation_id).await?;
        }
        Ok(())
    }

    pub async fn seal_active(&self, conversation_id: &str) -> Result<bool, AgentError> {
        let active_path = self.conversation_path(conversation_id)?;
        let bytes = match tokio::fs::read(&active_path).await {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(AgentError::Io(error)),
        };
        if bytes.iter().all(u8::is_ascii_whitespace) {
            match tokio::fs::remove_file(&active_path).await {
                Ok(()) => return Ok(false),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(AgentError::Io(error)),
            }
        }

        let segments = self.segment_paths(conversation_id).await?;
        let sequence = segments
            .last()
            .map(|(sequence, _)| sequence.saturating_add(1))
            .unwrap_or(1);
        let final_path = self.segment_path(conversation_id, sequence)?;
        let temp_path = self.segment_temp_path(conversation_id, sequence)?;
        let compressed = zstd::bulk::compress(&bytes, ZSTD_COMPRESSION_LEVEL)?;
        let write_result = async {
            let mut temp = tokio::fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temp_path)
                .await?;
            temp.write_all(&compressed).await?;
            temp.flush().await?;
            temp.sync_data().await?;
            drop(temp);
            dailypaper_paths::set_private_file_permissions(&temp_path)?;
            tokio::fs::rename(&temp_path, &final_path).await?;
            Ok::<(), std::io::Error>(())
        }
        .await;
        if let Err(error) = write_result {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(AgentError::Io(error));
        }
        match tokio::fs::remove_file(&active_path).await {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(AgentError::Io(error)),
        }
    }

    pub async fn load(&self, conversation_id: &str) -> Result<AgentConversationDetail, AgentError> {
        let segments = self.segment_paths(conversation_id).await?;
        let active_path = self.conversation_path(conversation_id)?;
        let active_content = match tokio::fs::read(&active_path).await {
            Ok(bytes) => Some(decode_jsonl_bytes(bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(AgentError::Io(error)),
        };
        if segments.is_empty() && active_content.is_none() {
            return Err(AgentError::not_found("对话不存在"));
        }
        let mut content = String::new();
        for (_, path) in segments {
            let compressed = tokio::fs::read(&path).await?;
            let decoded = zstd::stream::decode_all(compressed.as_slice())?;
            append_jsonl_content(&mut content, decode_jsonl_bytes(decoded)?);
        }
        if let Some(active_content) = active_content {
            append_jsonl_content(&mut content, active_content);
        }
        conversation_from_jsonl(conversation_id, &content)
    }

    pub async fn exists(&self, conversation_id: &str) -> Result<bool, AgentError> {
        let active_path = self.conversation_path(conversation_id)?;
        match tokio::fs::metadata(&active_path).await {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(!self.segment_paths(conversation_id).await?.is_empty())
            }
            Err(error) => Err(AgentError::Io(error)),
        }
    }

    pub async fn delete(&self, conversation_id: &str) -> Result<bool, AgentError> {
        let active_path = self.conversation_path(conversation_id)?;
        let mut paths = self
            .segment_paths(conversation_id)
            .await?
            .into_iter()
            .map(|(_, path)| path)
            .collect::<Vec<_>>();
        paths.push(active_path);
        let mut removed = false;
        for path in paths {
            match tokio::fs::remove_file(path).await {
                Ok(()) => removed = true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(AgentError::Io(error)),
            }
        }
        Ok(removed)
    }

    pub async fn list(&self) -> Result<Vec<AgentConversationSummary>, AgentError> {
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(AgentError::Io(error)),
        };
        let mut conversation_ids = BTreeSet::new();
        while let Some(entry) = entries.next_entry().await? {
            let file_name = entry.file_name();
            if let Some(conversation_id) =
                conversation_id_from_file_name(&file_name.to_string_lossy())
            {
                conversation_ids.insert(conversation_id);
            }
        }
        let mut summaries = Vec::new();
        for conversation_id in conversation_ids {
            let Ok(detail) = self.load(&conversation_id).await else {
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

    async fn segment_paths(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<(u64, PathBuf)>, AgentError> {
        validate_conversation_id(conversation_id)?;
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(AgentError::Io(error)),
        };
        let mut segments = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let file_name = entry.file_name();
            let Some(sequence) =
                parse_segment_sequence(conversation_id, &file_name.to_string_lossy())
            else {
                continue;
            };
            segments.push((sequence, entry.path()));
        }
        segments.sort_by_key(|(sequence, _)| *sequence);
        Ok(segments)
    }
}

pub fn paginate_conversation(
    mut conversation: AgentConversationDetail,
    before_message_id: Option<&str>,
    limit: Option<usize>,
) -> Result<AgentConversationWindow, AgentError> {
    let limit = limit
        .unwrap_or(CONVERSATION_PAGE_DEFAULT_LIMIT)
        .clamp(1, CONVERSATION_PAGE_MAX_LIMIT);
    let end = match before_message_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(message_id) => conversation
            .messages
            .iter()
            .position(|message| message.id == message_id)
            .ok_or_else(|| AgentError::validation("beforeMessageId 不存在"))?,
        None => conversation.messages.len(),
    };
    let start = end.saturating_sub(limit);
    let has_more = start > 0;
    conversation.messages = conversation.messages[start..end].to_vec();
    Ok(AgentConversationWindow {
        conversation,
        has_more,
    })
}

fn decode_jsonl_bytes(bytes: Vec<u8>) -> Result<String, AgentError> {
    String::from_utf8(bytes).map_err(|_| {
        AgentError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "对话 JSONL 不是有效 UTF-8",
        ))
    })
}

fn append_jsonl_content(content: &mut String, part: String) {
    if part.is_empty() {
        return;
    }
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&part);
}

fn conversation_id_from_file_name(file_name: &str) -> Option<String> {
    if let Some(stem) = file_name.strip_suffix(".jsonl") {
        return validate_conversation_id(stem).ok().map(|_| stem.to_owned());
    }
    let prefix = file_name.strip_suffix(CONVERSATION_SEGMENT_SUFFIX)?;
    let (conversation_id, sequence) = prefix.rsplit_once(CONVERSATION_SEGMENT_PREFIX)?;
    if sequence.len() < 6 || !sequence.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    validate_conversation_id(conversation_id)
        .ok()
        .map(|_| conversation_id.to_owned())
}

fn parse_segment_sequence(conversation_id: &str, file_name: &str) -> Option<u64> {
    let prefix = format!("{conversation_id}{CONVERSATION_SEGMENT_PREFIX}");
    let sequence = file_name
        .strip_prefix(&prefix)?
        .strip_suffix(CONVERSATION_SEGMENT_SUFFIX)?;
    if sequence.len() < 6 || !sequence.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    sequence.parse().ok()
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
    compactions.sort_by_key(|compaction| compaction.up_to_index);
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
    fn jsonl_replay_orders_compactions_and_selects_highest_cutoff() {
        let compactions = [("c-older", 2_usize, "older"), ("c-newer", 5_usize, "newer")];
        let mut lines = vec![
            serde_json::to_string(&ConversationLine::Meta {
                meta: sample_meta("conv-1"),
            })
            .unwrap(),
        ];
        for (id, cutoff, summary) in compactions.into_iter().rev() {
            lines.push(
                serde_json::to_string(&ConversationLine::Compaction {
                    compaction: AgentCompaction {
                        id: id.to_owned(),
                        summary: summary.to_owned(),
                        up_to_index: cutoff,
                        created_at: "2026-01-01T00:00:02.000Z".to_owned(),
                        model: None,
                    },
                })
                .unwrap(),
            );
        }
        let detail = conversation_from_jsonl("conv-1", &lines.join("\n")).expect("replay");
        assert_eq!(
            detail
                .compactions
                .iter()
                .map(|item| item.up_to_index)
                .collect::<Vec<_>>(),
            vec![2, 5]
        );
        assert_eq!(
            latest_compaction(&detail).map(|item| item.id.as_str()),
            Some("c-newer")
        );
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

    #[tokio::test]
    async fn store_seals_jsonl_into_numbered_zstd_segments() {
        let root = tempfile::tempdir().expect("tempdir");
        let conversations = root.path().join("conversations");
        let store = ConversationStore::new(conversations.clone());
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
            .expect("append first");

        assert!(store.seal_active("conv-1").await.expect("seal first"));
        let first_segment = conversations.join("conv-1.part-000001.jsonl.zst");
        assert!(first_segment.is_file());
        assert!(!conversations.join("conv-1.jsonl").exists());
        let compressed = std::fs::read(&first_segment).expect("read segment");
        assert_eq!(&compressed[..4], &[0x28, 0xb5, 0x2f, 0xfd]);

        store
            .append_message(
                "conv-1",
                &AgentStoredMessage {
                    id: "m2".to_owned(),
                    role: "assistant".to_owned(),
                    parts: vec![json!({"type": "text", "text": "answer"})],
                    metadata: None,
                    created_at: Some(utc_now_rfc3339()),
                },
            )
            .await
            .expect("append second");
        assert!(store.seal_active("conv-1").await.expect("seal second"));
        assert!(conversations.join("conv-1.part-000002.jsonl.zst").is_file());

        let detail = store.load("conv-1").await.expect("load segments");
        assert_eq!(detail.messages.len(), 2);
        assert_eq!(detail.messages[0].id, "m1");
        assert_eq!(detail.messages[1].id, "m2");
        assert!(store.exists("conv-1").await.expect("exists"));
        assert_eq!(store.list().await.expect("list").len(), 1);
        assert!(store.delete("conv-1").await.expect("delete"));
        assert!(!first_segment.exists());
        assert!(!conversations.join("conv-1.part-000002.jsonl.zst").exists());
    }

    #[tokio::test]
    async fn store_rotates_active_jsonl_when_segment_budget_is_reached() {
        let root = tempfile::tempdir().expect("tempdir");
        let conversations = root.path().join("conversations");
        let store = ConversationStore::with_segment_max_bytes(conversations.clone(), 512);
        store
            .create(&sample_meta("conv-rotated"))
            .await
            .expect("create");
        for index in 0..2 {
            store
                .append_message(
                    "conv-rotated",
                    &AgentStoredMessage {
                        id: format!("m{index}"),
                        role: "user".to_owned(),
                        parts: vec![json!({"type": "text", "text": "x".repeat(1024)})],
                        metadata: None,
                        created_at: Some(utc_now_rfc3339()),
                    },
                )
                .await
                .expect("append");
        }
        assert!(!conversations.join("conv-rotated.jsonl").exists());
        assert!(
            conversations
                .join("conv-rotated.part-000001.jsonl.zst")
                .is_file()
        );
        assert!(
            conversations
                .join("conv-rotated.part-000002.jsonl.zst")
                .is_file()
        );
        let detail = store.load("conv-rotated").await.expect("load");
        assert_eq!(detail.messages.len(), 2);
    }

    #[tokio::test]
    async fn store_merges_sealed_segments_with_uncompressed_active_jsonl() {
        let root = tempfile::tempdir().expect("tempdir");
        let conversations = root.path().join("conversations");
        let store = ConversationStore::new(conversations.clone());
        store
            .create(&sample_meta("conv-mixed"))
            .await
            .expect("create");
        store
            .append_message(
                "conv-mixed",
                &AgentStoredMessage {
                    id: "m1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "sealed"})],
                    metadata: None,
                    created_at: Some(utc_now_rfc3339()),
                },
            )
            .await
            .expect("append sealed");
        assert!(store.seal_active("conv-mixed").await.expect("seal"));
        store
            .append_message(
                "conv-mixed",
                &AgentStoredMessage {
                    id: "m2".to_owned(),
                    role: "assistant".to_owned(),
                    parts: vec![json!({"type": "text", "text": "active"})],
                    metadata: None,
                    created_at: Some(utc_now_rfc3339()),
                },
            )
            .await
            .expect("append active");

        assert!(conversations.join("conv-mixed.jsonl").is_file());
        assert!(
            conversations
                .join("conv-mixed.part-000001.jsonl.zst")
                .is_file()
        );
        let detail = store.load("conv-mixed").await.expect("load mixed");
        assert_eq!(detail.messages.len(), 2);
        assert_eq!(detail.messages[0].id, "m1");
        assert_eq!(detail.messages[1].id, "m2");
    }

    #[test]
    fn conversation_user_messages_extracts_user_text_for_outline() {
        let detail = AgentConversationDetail {
            meta: sample_meta("conv-outline"),
            messages: vec![
                AgentStoredMessage {
                    id: "u1".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "First question"})],
                    metadata: None,
                    created_at: Some("2026-01-01T00:00:01.000Z".to_owned()),
                },
                AgentStoredMessage {
                    id: "a1".to_owned(),
                    role: "assistant".to_owned(),
                    parts: vec![json!({"type": "text", "text": "Answer"})],
                    metadata: None,
                    created_at: None,
                },
                AgentStoredMessage {
                    id: "u2".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "file", "filename": "figure.png"})],
                    metadata: None,
                    created_at: None,
                },
                AgentStoredMessage {
                    id: "u3".to_owned(),
                    role: "user".to_owned(),
                    parts: vec![json!({"type": "text", "text": "x".repeat(400)})],
                    metadata: None,
                    created_at: None,
                },
            ],
            compactions: Vec::new(),
        };
        let messages = conversation_user_messages(&detail);
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].id, "u1");
        assert_eq!(messages[0].text, "First question");
        assert_eq!(
            messages[0].created_at.as_deref(),
            Some("2026-01-01T00:00:01.000Z")
        );
        assert_eq!(messages[1].id, "u2");
        assert_eq!(messages[1].text, "[图片] figure.png");
        assert_eq!(messages[2].id, "u3");
        assert_eq!(
            messages[2].text,
            format!("{}…", "x".repeat(MAX_OUTLINE_TEXT_CHARS))
        );
    }
}
