//! Long-term agent memory storage without embedding dependencies.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fmt,
    str::FromStr,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, SqlitePool};
use unicode_normalization::UnicodeNormalization;

use crate::{Storage, StorageError, sql::sqlite_utc_now};

const MAX_MEMORY_SEARCH_LIMIT: usize = 100;
const MAX_MEMORY_LIST_LIMIT: usize = 200;
const MAX_SEARCH_UNITS: usize = 24;
const MAX_NEAR_CANDIDATES: i64 = 500;
const MAX_ENTITIES_PER_MEMORY: usize = 64;
const MAX_SNIPPET_CHARS: usize = 300;
const NEAR_DEDUPE_THRESHOLD: f64 = 0.82;
const RECENCY_HALF_LIFE_SECONDS: f64 = 30.0 * 24.0 * 60.0 * 60.0;

const SCORE_LEXICAL: f64 = 0.45;
const SCORE_SCOPE: f64 = 0.20;
const SCORE_RECENCY: f64 = 0.10;
const SCORE_IMPORTANCE: f64 = 0.10;
const SCORE_CONFIDENCE: f64 = 0.07;
const SCORE_ENTITY: f64 = 0.08;

const WORD_FTS_DDL: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS agent_memory_fts_word USING fts5(\n\
    normalized_text,\n\
    content='agent_memories',\n\
    content_rowid='rowid',\n\
    tokenize='unicode61 remove_diacritics 2'\n\
);";

const TRIGRAM_FTS_DDL: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS agent_memory_fts_trigram USING fts5(\n\
    normalized_text,\n\
    content='agent_memories',\n\
    content_rowid='rowid',\n\
    tokenize='trigram'\n\
);";

const WORD_FTS_INSERT_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_ai\n\
AFTER INSERT ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_word(rowid, normalized_text)\n\
    VALUES (new.rowid, new.normalized_text);\n\
END;";
const WORD_FTS_DELETE_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_ad\n\
AFTER DELETE ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_word(agent_memory_fts_word, rowid, normalized_text)\n\
    VALUES ('delete', old.rowid, old.normalized_text);\n\
END;";
const WORD_FTS_UPDATE_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_au\n\
AFTER UPDATE OF normalized_text ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_word(agent_memory_fts_word, rowid, normalized_text)\n\
    VALUES ('delete', old.rowid, old.normalized_text);\n\
    INSERT INTO agent_memory_fts_word(rowid, normalized_text)\n\
    VALUES (new.rowid, new.normalized_text);\n\
END;";

const TRIGRAM_FTS_INSERT_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_trigram_ai\n\
AFTER INSERT ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_trigram(rowid, normalized_text)\n\
    VALUES (new.rowid, new.normalized_text);\n\
END;";
const TRIGRAM_FTS_DELETE_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_trigram_ad\n\
AFTER DELETE ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_trigram(agent_memory_fts_trigram, rowid, normalized_text)\n\
    VALUES ('delete', old.rowid, old.normalized_text);\n\
END;";
const TRIGRAM_FTS_UPDATE_TRIGGER: &str = "CREATE TRIGGER IF NOT EXISTS agent_memories_fts_trigram_au\n\
AFTER UPDATE OF normalized_text ON agent_memories BEGIN\n\
    INSERT INTO agent_memory_fts_trigram(agent_memory_fts_trigram, rowid, normalized_text)\n\
    VALUES ('delete', old.rowid, old.normalized_text);\n\
    INSERT INTO agent_memory_fts_trigram(rowid, normalized_text)\n\
    VALUES (new.rowid, new.normalized_text);\n\
END;";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentMemoryScope {
    User,
    Paper,
    Conversation,
}

impl AgentMemoryScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Paper => "paper",
            Self::Conversation => "conversation",
        }
    }
}

impl FromStr for AgentMemoryScope {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "user" => Ok(Self::User),
            "paper" => Ok(Self::Paper),
            "conversation" => Ok(Self::Conversation),
            _ => Err(StorageError::InvalidValue(format!(
                "unknown agent memory scope: {value}"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentMemoryKind {
    Fact,
    Decision,
    Preference,
    Question,
    Summary,
    Entity,
}

impl AgentMemoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Decision => "decision",
            Self::Preference => "preference",
            Self::Question => "question",
            Self::Summary => "summary",
            Self::Entity => "entity",
        }
    }
}

impl FromStr for AgentMemoryKind {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "fact" => Ok(Self::Fact),
            "decision" => Ok(Self::Decision),
            "preference" => Ok(Self::Preference),
            "question" => Ok(Self::Question),
            "summary" => Ok(Self::Summary),
            "entity" => Ok(Self::Entity),
            _ => Err(StorageError::InvalidValue(format!(
                "unknown agent memory kind: {value}"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentMemoryStatus {
    #[default]
    Active,
    Superseded,
    Archived,
}

impl AgentMemoryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Superseded => "superseded",
            Self::Archived => "archived",
        }
    }
}

impl FromStr for AgentMemoryStatus {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "active" => Ok(Self::Active),
            "superseded" => Ok(Self::Superseded),
            "archived" => Ok(Self::Archived),
            _ => Err(StorageError::InvalidValue(format!(
                "unknown agent memory status: {value}"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AgentMemorySourceKind {
    #[default]
    PaperPage,
    PaperSection,
    Figure,
    AttachmentPage,
    Annotation,
    Message,
    Compaction,
    Web,
}

impl AgentMemorySourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PaperPage => "paper_page",
            Self::PaperSection => "paper_section",
            Self::Figure => "figure",
            Self::AttachmentPage => "attachment_page",
            Self::Annotation => "annotation",
            Self::Message => "message",
            Self::Compaction => "compaction",
            Self::Web => "web",
        }
    }
}

impl FromStr for AgentMemorySourceKind {
    type Err = StorageError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "paper_page" => Ok(Self::PaperPage),
            "paper_section" => Ok(Self::PaperSection),
            "figure" => Ok(Self::Figure),
            "attachment_page" => Ok(Self::AttachmentPage),
            "annotation" => Ok(Self::Annotation),
            "message" => Ok(Self::Message),
            "compaction" => Ok(Self::Compaction),
            "web" => Ok(Self::Web),
            _ => Err(StorageError::InvalidValue(format!(
                "unknown agent memory source kind: {value}"
            ))),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemorySourceInput {
    pub kind: AgentMemorySourceKind,
    #[serde(default)]
    pub paper_id: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub page_index: Option<u32>,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub locator: Option<String>,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemorySource {
    pub id: i64,
    pub memory_id: String,
    pub kind: AgentMemorySourceKind,
    pub paper_id: Option<String>,
    pub conversation_id: Option<String>,
    pub run_id: Option<String>,
    pub message_id: Option<String>,
    pub attachment_id: Option<String>,
    pub source_id: Option<String>,
    pub page_index: Option<u32>,
    pub section: Option<String>,
    pub locator: Option<String>,
    pub quote: Option<String>,
    pub url: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemoryInput {
    pub scope: AgentMemoryScope,
    #[serde(default)]
    pub scope_id: String,
    pub kind: AgentMemoryKind,
    pub text: String,
    #[serde(default = "default_memory_importance")]
    pub importance: f64,
    #[serde(default = "default_memory_confidence")]
    pub confidence: f64,
    #[serde(default)]
    pub status: AgentMemoryStatus,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub sources: Vec<AgentMemorySourceInput>,
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default)]
    pub conflicts_with: Vec<String>,
    #[serde(default)]
    pub superseded_by: Option<String>,
}

pub type AgentMemoryCandidate = AgentMemoryInput;

fn default_memory_importance() -> f64 {
    0.5
}

fn default_memory_confidence() -> f64 {
    0.5
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemoryRecord {
    pub id: String,
    pub scope: AgentMemoryScope,
    pub scope_id: String,
    pub kind: AgentMemoryKind,
    pub text: String,
    pub normalized_text: String,
    pub fingerprint: String,
    pub importance: f64,
    pub confidence: f64,
    pub status: AgentMemoryStatus,
    pub conflict: bool,
    pub source_count: u32,
    pub sources: Vec<AgentMemorySource>,
    pub entities: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_recalled_at: Option<String>,
    pub superseded_by: Option<String>,
    pub metadata: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemorySearchQuery {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub scopes: Vec<AgentMemoryScope>,
    #[serde(default)]
    pub scope_id: Option<String>,
    #[serde(default)]
    pub paper_id: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub kind: Option<AgentMemoryKind>,
    #[serde(default)]
    pub status: Option<AgentMemoryStatus>,
    #[serde(default)]
    pub include_inactive: bool,
    #[serde(default = "default_memory_search_limit")]
    pub limit: usize,
}

fn default_memory_search_limit() -> usize {
    8
}

impl Default for AgentMemorySearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            scopes: Vec::new(),
            scope_id: None,
            paper_id: None,
            conversation_id: None,
            kind: None,
            status: None,
            include_inactive: false,
            limit: default_memory_search_limit(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemoryScoreComponents {
    pub lexical: f64,
    pub scope: f64,
    pub recency: f64,
    pub importance: f64,
    pub confidence: f64,
    pub entity: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemorySearchHit {
    pub memory: AgentMemoryRecord,
    pub score: f64,
    pub score_components: AgentMemoryScoreComponents,
    pub snippet: String,
    pub lexical_sources: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemoryListQuery {
    #[serde(default)]
    pub scope: Option<AgentMemoryScope>,
    #[serde(default)]
    pub scope_id: Option<String>,
    #[serde(default)]
    pub paper_id: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub kind: Option<AgentMemoryKind>,
    #[serde(default)]
    pub status: Option<AgentMemoryStatus>,
    #[serde(default)]
    pub include_inactive: bool,
    #[serde(default = "default_memory_list_limit")]
    pub limit: usize,
}

fn default_memory_list_limit() -> usize {
    50
}

impl Default for AgentMemoryListQuery {
    fn default() -> Self {
        Self {
            scope: None,
            scope_id: None,
            paper_id: None,
            conversation_id: None,
            kind: None,
            status: None,
            include_inactive: false,
            limit: default_memory_list_limit(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationMemoryCleanup {
    pub conversation_memories_deleted: u64,
    pub paper_sources_removed: u64,
    pub paper_memories_archived: u64,
}

impl fmt::Display for AgentMemoryScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Display for AgentMemoryKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug)]
struct PreparedSource {
    kind: AgentMemorySourceKind,
    source_key: String,
    paper_id: Option<String>,
    conversation_id: Option<String>,
    run_id: Option<String>,
    message_id: Option<String>,
    attachment_id: Option<String>,
    source_id: Option<String>,
    page_index: Option<u32>,
    section: Option<String>,
    locator: Option<String>,
    quote: Option<String>,
    url: Option<String>,
}

impl PreparedSource {
    fn prepare(
        input: &AgentMemorySourceInput,
        scope: AgentMemoryScope,
        scope_id: &str,
    ) -> Result<Self, StorageError> {
        let mut paper_id = clean_optional(input.paper_id.as_deref());
        if scope == AgentMemoryScope::Paper {
            if let Some(existing) = paper_id.as_deref() {
                if existing != scope_id {
                    return Err(StorageError::InvalidValue(format!(
                        "paper memory source belongs to a different paper: {existing}"
                    )));
                }
            } else if input.kind != AgentMemorySourceKind::Web {
                paper_id = Some(scope_id.to_owned());
            }
        }

        let conversation_id = clean_optional(input.conversation_id.as_deref());
        let run_id = clean_optional(input.run_id.as_deref());
        let message_id = clean_optional(input.message_id.as_deref());
        let attachment_id = clean_optional(input.attachment_id.as_deref());
        let source_id = clean_optional(input.source_id.as_deref());
        let section = clean_optional(input.section.as_deref());
        let locator = clean_optional(input.locator.as_deref());
        let quote = clean_optional(input.quote.as_deref());
        let url = clean_optional(input.url.as_deref());

        let has_locator = source_id.is_some()
            || locator.is_some()
            || message_id.is_some()
            || attachment_id.is_some()
            || input.page_index.is_some()
            || section.is_some()
            || quote.is_some()
            || url.is_some();
        if input.kind == AgentMemorySourceKind::Web {
            if url.is_none() && source_id.is_none() {
                return Err(StorageError::InvalidValue(
                    "web memory source requires url or sourceId".to_owned(),
                ));
            }
        } else if !has_locator {
            return Err(StorageError::InvalidValue(
                "memory source requires a verifiable locator".to_owned(),
            ));
        }

        let source_key = source_fingerprint(
            input.kind,
            paper_id.as_deref(),
            conversation_id.as_deref(),
            message_id.as_deref(),
            attachment_id.as_deref(),
            source_id.as_deref(),
            input.page_index,
            section.as_deref(),
            locator.as_deref(),
            quote.as_deref(),
            url.as_deref(),
        );

        Ok(Self {
            kind: input.kind,
            source_key,
            paper_id,
            conversation_id,
            run_id,
            message_id,
            attachment_id,
            source_id,
            page_index: input.page_index,
            section,
            locator,
            quote,
            url,
        })
    }

    fn is_paper_proof(&self, scope_id: &str) -> bool {
        fields_are_paper_proof(
            self.kind,
            self.paper_id.as_deref(),
            self.page_index,
            self.source_id.as_deref(),
            self.section.as_deref(),
            self.locator.as_deref(),
            self.quote.as_deref(),
            self.attachment_id.as_deref(),
            scope_id,
        )
    }
}

#[derive(Clone, Debug)]
struct PreparedMemory {
    scope: AgentMemoryScope,
    scope_id: String,
    kind: AgentMemoryKind,
    text: String,
    normalized_text: String,
    fingerprint: String,
    importance: f64,
    confidence: f64,
    status: AgentMemoryStatus,
    metadata: Value,
    sources: Vec<PreparedSource>,
    conflicts_with: Vec<String>,
    superseded_by: Option<String>,
}

fn clean_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[allow(clippy::too_many_arguments)]
fn fields_are_paper_proof(
    kind: AgentMemorySourceKind,
    paper_id: Option<&str>,
    page_index: Option<u32>,
    source_id: Option<&str>,
    section: Option<&str>,
    locator: Option<&str>,
    quote: Option<&str>,
    attachment_id: Option<&str>,
    scope_id: &str,
) -> bool {
    if kind == AgentMemorySourceKind::Web || paper_id != Some(scope_id) {
        return false;
    }
    match kind {
        AgentMemorySourceKind::PaperPage => {
            page_index.is_some() || source_id.is_some() || locator.is_some() || quote.is_some()
        }
        AgentMemorySourceKind::PaperSection => {
            section.is_some() || source_id.is_some() || locator.is_some() || quote.is_some()
        }
        AgentMemorySourceKind::Figure => {
            source_id.is_some() || locator.is_some() || quote.is_some() || page_index.is_some()
        }
        AgentMemorySourceKind::AttachmentPage => {
            attachment_id.is_some() || source_id.is_some() || locator.is_some()
        }
        AgentMemorySourceKind::Annotation => {
            source_id.is_some() || locator.is_some() || page_index.is_some()
        }
        AgentMemorySourceKind::Message
        | AgentMemorySourceKind::Compaction
        | AgentMemorySourceKind::Web => false,
    }
}

fn source_record_is_paper_proof(source: &AgentMemorySource, scope_id: &str) -> bool {
    fields_are_paper_proof(
        source.kind,
        source.paper_id.as_deref(),
        source.page_index,
        source.source_id.as_deref(),
        source.section.as_deref(),
        source.locator.as_deref(),
        source.quote.as_deref(),
        source.attachment_id.as_deref(),
        scope_id,
    )
}

fn prepare_memory_input(input: &AgentMemoryInput) -> Result<PreparedMemory, StorageError> {
    let scope_id = normalize_scope_id(input.scope, &input.scope_id)?;
    let text = input.text.trim().to_owned();
    if text.is_empty() {
        return Err(StorageError::InvalidValue(
            "memory text cannot be empty".to_owned(),
        ));
    }
    let normalized_text = normalize_memory_text(&text);
    if normalized_text.is_empty() {
        return Err(StorageError::InvalidValue(
            "memory text has no searchable content".to_owned(),
        ));
    }
    if !input.importance.is_finite() || !input.confidence.is_finite() {
        return Err(StorageError::InvalidValue(
            "importance and confidence must be finite".to_owned(),
        ));
    }
    let mut sources = Vec::with_capacity(input.sources.len());
    for source in &input.sources {
        sources.push(PreparedSource::prepare(source, input.scope, &scope_id)?);
    }
    if input.scope == AgentMemoryScope::Paper
        && !sources
            .iter()
            .any(|source| source.is_paper_proof(&scope_id))
    {
        return Err(StorageError::InvalidValue(
            "paper memory requires a verifiable paper or attachment source".to_owned(),
        ));
    }
    let metadata = match &input.metadata {
        Value::Null => serde_json::json!({}),
        value => value.clone(),
    };
    Ok(PreparedMemory {
        scope: input.scope,
        scope_id: scope_id.clone(),
        kind: input.kind,
        fingerprint: memory_fingerprint(input.scope, &scope_id, input.kind, &normalized_text),
        text,
        normalized_text,
        importance: input.importance.clamp(0.0, 1.0),
        confidence: input.confidence.clamp(0.0, 1.0),
        status: input.status,
        metadata,
        sources,
        conflicts_with: input
            .conflicts_with
            .iter()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .collect(),
        superseded_by: clean_optional(input.superseded_by.as_deref()),
    })
}

fn normalize_scope_id(scope: AgentMemoryScope, value: &str) -> Result<String, StorageError> {
    let trimmed = value.trim();
    if !trimmed.is_empty() {
        return Ok(trimmed.to_owned());
    }
    if scope == AgentMemoryScope::User {
        return Ok("global".to_owned());
    }
    Err(StorageError::InvalidValue(
        "scopeId is required for paper and conversation memories".to_owned(),
    ))
}

fn normalize_memory_text(value: &str) -> String {
    let normalized: String = value.nfkc().collect::<String>().to_lowercase();
    let mut output = String::with_capacity(normalized.len());
    let mut pending_space = false;
    for character in normalized.chars() {
        if character.is_alphanumeric() {
            if pending_space && !output.is_empty() {
                output.push(' ');
            }
            pending_space = false;
            output.push(character);
        } else {
            pending_space = true;
        }
    }
    output
}

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn memory_fingerprint(
    scope: AgentMemoryScope,
    scope_id: &str,
    kind: AgentMemoryKind,
    normalized_text: &str,
) -> String {
    sha1_hex(
        format!(
            "{}\x1f{}\x1f{}\x1f{}",
            scope.as_str(),
            scope_id,
            kind.as_str(),
            normalized_text
        )
        .as_bytes(),
    )
}

#[allow(clippy::too_many_arguments)]
fn source_fingerprint(
    kind: AgentMemorySourceKind,
    paper_id: Option<&str>,
    conversation_id: Option<&str>,
    message_id: Option<&str>,
    attachment_id: Option<&str>,
    source_id: Option<&str>,
    page_index: Option<u32>,
    section: Option<&str>,
    locator: Option<&str>,
    quote: Option<&str>,
    url: Option<&str>,
) -> String {
    let page = page_index.map(|value| value.to_string());
    let normalized_quote = quote.map(normalize_memory_text);
    let normalized_section = section.map(normalize_memory_text);
    let normalized_locator = locator.map(normalize_memory_text);
    let values = [
        Some(kind.as_str()),
        paper_id,
        conversation_id,
        message_id,
        attachment_id,
        source_id,
        page.as_deref(),
        normalized_section.as_deref(),
        normalized_locator.as_deref(),
        normalized_quote.as_deref(),
        url,
    ];
    sha1_hex(
        values
            .map(|value| value.unwrap_or(""))
            .join("\x1f")
            .as_bytes(),
    )
}

fn merge_metadata(existing: &Value, incoming: &Value) -> Value {
    match (existing, incoming) {
        (Value::Object(existing), Value::Object(incoming)) => {
            let mut merged = existing.clone();
            for (key, value) in incoming {
                merged.insert(key.clone(), value.clone());
            }
            Value::Object(merged)
        }
        (_, Value::Null) => existing.clone(),
        (_, incoming) => incoming.clone(),
    }
}

fn is_ascii_stopword(value: &str) -> bool {
    matches!(
        value,
        "a" | "an"
            | "and"
            | "are"
            | "as"
            | "at"
            | "be"
            | "been"
            | "being"
            | "by"
            | "cannot"
            | "for"
            | "from"
            | "her"
            | "his"
            | "in"
            | "is"
            | "it"
            | "its"
            | "neither"
            | "never"
            | "no"
            | "nor"
            | "not"
            | "of"
            | "on"
            | "or"
            | "that"
            | "the"
            | "their"
            | "they"
            | "this"
            | "to"
            | "was"
            | "we"
            | "were"
            | "with"
            | "without"
            | "you"
    )
}

fn contains_cjk(value: &str) -> bool {
    value.chars().any(|character| {
        matches!(
            character as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F
        )
    })
}

fn search_units(normalized_query: &str) -> Vec<String> {
    let mut units = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in normalized_query.split_whitespace() {
        let characters = raw.chars().collect::<Vec<_>>();
        if contains_cjk(raw) {
            if characters.len() < 3 {
                if seen.insert(raw.to_owned()) {
                    units.push(raw.to_owned());
                }
            } else {
                for window in characters.windows(3) {
                    if units.len() >= MAX_SEARCH_UNITS {
                        break;
                    }
                    let term = window.iter().collect::<String>();
                    if seen.insert(term.clone()) {
                        units.push(term);
                    }
                }
            }
        } else if characters.len() >= 2 && !is_ascii_stopword(raw) && seen.insert(raw.to_owned()) {
            units.push(raw.to_owned());
        }
    }
    if units.is_empty() {
        for raw in normalized_query.split_whitespace() {
            if seen.insert(raw.to_owned()) {
                units.push(raw.to_owned());
            }
            if units.len() >= MAX_SEARCH_UNITS {
                break;
            }
        }
    }
    units
}

fn similarity_tokens(normalized_text: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    for raw in normalized_text.split_whitespace() {
        if contains_cjk(raw) {
            let characters = raw.chars().collect::<Vec<_>>();
            if characters.len() == 1 {
                tokens.insert(raw.to_owned());
            } else {
                for window in characters.windows(2) {
                    tokens.insert(window.iter().collect::<String>());
                }
            }
        } else if !is_ascii_stopword(raw) {
            tokens.insert(raw.to_owned());
        }
    }
    tokens
}

fn jaccard(left: &BTreeSet<String>, right: &BTreeSet<String>) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let intersection = left.intersection(right).count() as f64;
    let union = left.union(right).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        intersection / union
    }
}

fn contains_negation(normalized_text: &str) -> bool {
    let tokens = normalized_text.split_whitespace().collect::<BTreeSet<_>>();
    if tokens.iter().any(|token| {
        matches!(
            *token,
            "not" | "no" | "never" | "without" | "neither" | "nor" | "cannot" | "none"
        )
    }) {
        return true;
    }
    ["不", "没", "无", "非", "未", "并非", "不能", "没有", "无法"]
        .iter()
        .any(|marker| normalized_text.contains(marker))
}

fn extract_inline_entities(text: &str) -> Vec<String> {
    let mut entities = Vec::new();
    let mut token = String::new();
    for character in text.chars().chain(std::iter::once(' ')) {
        if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
            token.push(character);
            continue;
        }
        if !token.is_empty() {
            let has_digit = token.chars().any(|value| value.is_ascii_digit());
            let has_alpha = token.chars().any(|value| value.is_ascii_alphabetic());
            let uppercase = token
                .chars()
                .filter(|value| value.is_ascii_uppercase())
                .count();
            if token.len() >= 2 && ((has_digit && has_alpha) || (uppercase >= 2 && has_alpha)) {
                let normalized = normalize_memory_text(&token);
                if !normalized.is_empty() {
                    entities.push(normalized);
                }
            }
            token.clear();
        }
    }
    entities
}

async fn collect_entities_on(
    connection: &mut SqliteConnection,
    text: &str,
    explicit: &[String],
    sources: &[PreparedSource],
) -> Result<Vec<String>, StorageError> {
    let mut entities = BTreeSet::new();
    for value in explicit {
        let normalized = normalize_memory_text(value);
        if !normalized.is_empty() {
            entities.insert(normalized);
        }
    }
    for normalized in extract_inline_entities(text) {
        entities.insert(normalized);
    }

    let paper_ids = sources
        .iter()
        .filter_map(|source| source.paper_id.clone())
        .collect::<BTreeSet<_>>();
    for paper_id in paper_ids {
        let title: Option<String> = sqlx::query_scalar("SELECT title FROM papers WHERE id = ?")
            .bind(&paper_id)
            .fetch_optional(&mut *connection)
            .await?;
        if let Some(title) = title {
            let normalized = normalize_memory_text(&title);
            if !normalized.is_empty() {
                entities.insert(normalized);
            }
        }
        let aliases: Vec<String> = sqlx::query_scalar(
            "SELECT alias_key FROM paper_aliases WHERE paper_id = ? ORDER BY alias_key ASC",
        )
        .bind(&paper_id)
        .fetch_all(&mut *connection)
        .await?;
        for alias in aliases {
            let normalized = normalize_memory_text(&alias);
            if !normalized.is_empty() {
                entities.insert(normalized);
            }
        }
    }
    Ok(entities
        .into_iter()
        .filter(|value| !value.is_empty())
        .take(MAX_ENTITIES_PER_MEMORY)
        .collect())
}

fn parse_scope(value: &str) -> Result<AgentMemoryScope, StorageError> {
    AgentMemoryScope::from_str(value)
}

fn parse_kind(value: &str) -> Result<AgentMemoryKind, StorageError> {
    AgentMemoryKind::from_str(value)
}

fn parse_status(value: &str) -> Result<AgentMemoryStatus, StorageError> {
    AgentMemoryStatus::from_str(value)
}

fn parse_source_kind(value: &str) -> Result<AgentMemorySourceKind, StorageError> {
    AgentMemorySourceKind::from_str(value)
}

fn memory_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<AgentMemoryRecord, StorageError> {
    let source_count: i64 = row.try_get("source_count")?;
    let source_count = u32::try_from(source_count).map_err(|_| StorageError::InvalidRecord)?;
    let metadata_json: String = row.try_get("metadata_json")?;
    Ok(AgentMemoryRecord {
        id: row.try_get("id")?,
        scope: parse_scope(&row.try_get::<String, _>("scope")?)?,
        scope_id: row.try_get("scope_id")?,
        kind: parse_kind(&row.try_get::<String, _>("kind")?)?,
        text: row.try_get("text")?,
        normalized_text: row.try_get("normalized_text")?,
        fingerprint: row.try_get("fingerprint")?,
        importance: row.try_get("importance")?,
        confidence: row.try_get("confidence")?,
        status: parse_status(&row.try_get::<String, _>("status")?)?,
        conflict: row.try_get("conflict")?,
        source_count,
        sources: Vec::new(),
        entities: Vec::new(),
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        last_recalled_at: row.try_get("last_recalled_at")?,
        superseded_by: row.try_get("superseded_by")?,
        metadata: serde_json::from_str(&metadata_json)?,
    })
}

fn source_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<AgentMemorySource, StorageError> {
    let page_index: Option<i64> = row.try_get("page_index")?;
    let page_index = page_index
        .map(|value| u32::try_from(value).map_err(|_| StorageError::InvalidRecord))
        .transpose()?;
    Ok(AgentMemorySource {
        id: row.try_get("id")?,
        memory_id: row.try_get("memory_id")?,
        kind: parse_source_kind(&row.try_get::<String, _>("kind")?)?,
        paper_id: row.try_get("paper_id")?,
        conversation_id: row.try_get("conversation_id")?,
        run_id: row.try_get("run_id")?,
        message_id: row.try_get("message_id")?,
        attachment_id: row.try_get("attachment_id")?,
        source_id: row.try_get("source_id")?,
        page_index,
        section: row.try_get("section")?,
        locator: row.try_get("locator")?,
        quote: row.try_get("quote")?,
        url: row.try_get("url")?,
        created_at: row.try_get("created_at")?,
    })
}

async fn load_sources_on(
    connection: &mut SqliteConnection,
    memory_ids: &[String],
) -> Result<BTreeMap<String, Vec<AgentMemorySource>>, StorageError> {
    let mut grouped = BTreeMap::new();
    if memory_ids.is_empty() {
        return Ok(grouped);
    }
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT id, memory_id, kind, paper_id, conversation_id, run_id, message_id, \
                attachment_id, source_id, page_index, section, locator, quote, url, created_at \
         FROM agent_memory_sources WHERE memory_id IN (",
    );
    for (index, memory_id) in memory_ids.iter().enumerate() {
        if index > 0 {
            builder.push(", ");
        }
        builder.push_bind(memory_id);
    }
    builder.push(") ORDER BY memory_id ASC, id ASC");
    let rows = builder.build().fetch_all(&mut *connection).await?;
    for row in rows {
        let source = source_from_row(&row)?;
        grouped
            .entry(source.memory_id.clone())
            .or_insert_with(Vec::new)
            .push(source);
    }
    Ok(grouped)
}

async fn load_entities_on(
    connection: &mut SqliteConnection,
    memory_ids: &[String],
) -> Result<BTreeMap<String, Vec<String>>, StorageError> {
    let mut grouped = BTreeMap::new();
    if memory_ids.is_empty() {
        return Ok(grouped);
    }
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT memory_id, normalized_entity FROM agent_memory_entities \
         WHERE memory_id IN (",
    );
    for (index, memory_id) in memory_ids.iter().enumerate() {
        if index > 0 {
            builder.push(", ");
        }
        builder.push_bind(memory_id);
    }
    builder.push(") ORDER BY memory_id ASC, normalized_entity ASC");
    let rows = builder.build().fetch_all(&mut *connection).await?;
    for row in rows {
        let memory_id: String = row.try_get("memory_id")?;
        let entity: String = row.try_get("normalized_entity")?;
        grouped
            .entry(memory_id)
            .or_insert_with(Vec::new)
            .push(entity);
    }
    Ok(grouped)
}

async fn load_records_on(
    connection: &mut SqliteConnection,
    ids: &[String],
) -> Result<Vec<AgentMemoryRecord>, StorageError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let unique_ids = ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT id, scope, scope_id, kind, text, normalized_text, fingerprint, importance, \
                confidence, status, conflict, source_count, created_at, updated_at, \
                last_recalled_at, superseded_by, metadata_json \
         FROM agent_memories WHERE id IN (",
    );
    for (index, id) in unique_ids.iter().enumerate() {
        if index > 0 {
            builder.push(", ");
        }
        builder.push_bind(id);
    }
    builder.push(")");
    let rows = builder.build().fetch_all(&mut *connection).await?;
    let mut records = rows
        .iter()
        .map(memory_from_row)
        .collect::<Result<Vec<_>, _>>()?;
    let mut sources = load_sources_on(connection, &unique_ids).await?;
    let mut entities = load_entities_on(connection, &unique_ids).await?;
    for record in &mut records {
        record.sources = sources.remove(&record.id).unwrap_or_default();
        record.entities = entities.remove(&record.id).unwrap_or_default();
    }
    Ok(records)
}

async fn load_record_on(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<Option<AgentMemoryRecord>, StorageError> {
    Ok(load_records_on(connection, &[id.to_owned()])
        .await?
        .into_iter()
        .next())
}

async fn insert_sources_on(
    connection: &mut SqliteConnection,
    memory_id: &str,
    sources: &[PreparedSource],
    now: &str,
) -> Result<u64, StorageError> {
    let mut inserted = 0_u64;
    for source in sources {
        let result = sqlx::query(
            "INSERT OR IGNORE INTO agent_memory_sources \
             (memory_id, kind, source_key, paper_id, conversation_id, run_id, message_id, \
              attachment_id, source_id, page_index, section, locator, quote, url, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(memory_id)
        .bind(source.kind.as_str())
        .bind(&source.source_key)
        .bind(source.paper_id.as_deref())
        .bind(source.conversation_id.as_deref())
        .bind(source.run_id.as_deref())
        .bind(source.message_id.as_deref())
        .bind(source.attachment_id.as_deref())
        .bind(source.source_id.as_deref())
        .bind(source.page_index.map(i64::from))
        .bind(source.section.as_deref())
        .bind(source.locator.as_deref())
        .bind(source.quote.as_deref())
        .bind(source.url.as_deref())
        .bind(now)
        .execute(&mut *connection)
        .await?;
        inserted += result.rows_affected();
    }
    Ok(inserted)
}

async fn insert_entities_on(
    connection: &mut SqliteConnection,
    memory_id: &str,
    entities: &[String],
    now: &str,
) -> Result<(), StorageError> {
    for entity in entities {
        sqlx::query(
            "INSERT OR IGNORE INTO agent_memory_entities \
             (memory_id, entity, normalized_entity, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(memory_id)
        .bind(entity)
        .bind(entity)
        .bind(now)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

async fn recompute_source_count_on(
    connection: &mut SqliteConnection,
    memory_id: &str,
) -> Result<(), StorageError> {
    sqlx::query(
        "UPDATE agent_memories SET source_count = ( \
             SELECT COUNT(*) FROM agent_memory_sources WHERE memory_id = agent_memories.id \
         ) WHERE id = ?",
    )
    .bind(memory_id)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

async fn find_exact_memory_on(
    connection: &mut SqliteConnection,
    prepared: &PreparedMemory,
) -> Result<Option<String>, StorageError> {
    sqlx::query_scalar(
        "SELECT id FROM agent_memories \
         WHERE scope = ? AND scope_id = ? AND kind = ? AND fingerprint = ? \
           AND status != 'superseded' \
         ORDER BY CASE status WHEN 'active' THEN 0 ELSE 1 END, updated_at DESC, id ASC \
         LIMIT 1",
    )
    .bind(prepared.scope.as_str())
    .bind(&prepared.scope_id)
    .bind(prepared.kind.as_str())
    .bind(&prepared.fingerprint)
    .fetch_optional(&mut *connection)
    .await
    .map_err(StorageError::from)
}

async fn matching_conflict_ids_on(
    connection: &mut SqliteConnection,
    prepared: &PreparedMemory,
) -> Result<Vec<String>, StorageError> {
    let mut matches = Vec::new();
    for candidate_id in prepared.conflicts_with.iter().collect::<BTreeSet<_>>() {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM agent_memories \
             WHERE id = ? AND scope = ? AND scope_id = ? AND status = 'active'",
        )
        .bind(candidate_id)
        .bind(prepared.scope.as_str())
        .bind(&prepared.scope_id)
        .fetch_optional(&mut *connection)
        .await?;
        if exists.is_some() {
            matches.push((*candidate_id).clone());
        }
    }
    Ok(matches)
}

async fn mark_conflicts_on(
    connection: &mut SqliteConnection,
    ids: &[String],
    now: &str,
) -> Result<(), StorageError> {
    for id in ids {
        sqlx::query("UPDATE agent_memories SET conflict = 1, updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

async fn merge_memory_on(
    connection: &mut SqliteConnection,
    memory_id: &str,
    prepared: &PreparedMemory,
    entities: &[String],
    now: &str,
) -> Result<(), StorageError> {
    let existing = load_record_on(connection, memory_id)
        .await?
        .ok_or(StorageError::InvalidRecord)?;
    let importance = existing.importance.max(prepared.importance);
    let confidence = existing.confidence.max(prepared.confidence);
    let status = if existing.status == AgentMemoryStatus::Active
        || prepared.status == AgentMemoryStatus::Active
    {
        AgentMemoryStatus::Active
    } else if prepared.status == AgentMemoryStatus::Superseded {
        AgentMemoryStatus::Superseded
    } else {
        existing.status
    };
    let metadata = merge_metadata(&existing.metadata, &prepared.metadata);
    let metadata_json = serde_json::to_string(&metadata)?;
    let superseded_by = prepared
        .superseded_by
        .as_deref()
        .or(existing.superseded_by.as_deref());
    insert_sources_on(connection, memory_id, &prepared.sources, now).await?;
    insert_entities_on(connection, memory_id, entities, now).await?;
    sqlx::query(
        "UPDATE agent_memories SET importance = ?, confidence = ?, status = ?, \
             metadata_json = ?, updated_at = ?, superseded_by = ?, \
             source_count = (SELECT COUNT(*) FROM agent_memory_sources WHERE memory_id = ?) \
         WHERE id = ?",
    )
    .bind(importance)
    .bind(confidence)
    .bind(status.as_str())
    .bind(&metadata_json)
    .bind(now)
    .bind(superseded_by)
    .bind(memory_id)
    .bind(memory_id)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

async fn insert_memory_on(
    connection: &mut SqliteConnection,
    prepared: &PreparedMemory,
    entities: &[String],
    now: &str,
    conflict: bool,
) -> Result<String, StorageError> {
    let id: String = sqlx::query_scalar("SELECT lower(hex(randomblob(16)))")
        .fetch_one(&mut *connection)
        .await?;
    let metadata_json = serde_json::to_string(&prepared.metadata)?;
    sqlx::query(
        "INSERT INTO agent_memories \
         (id, scope, scope_id, kind, text, normalized_text, fingerprint, importance, \
          confidence, status, conflict, source_count, created_at, updated_at, \
          last_recalled_at, superseded_by, metadata_json) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, NULL, ?, ?)",
    )
    .bind(&id)
    .bind(prepared.scope.as_str())
    .bind(&prepared.scope_id)
    .bind(prepared.kind.as_str())
    .bind(&prepared.text)
    .bind(&prepared.normalized_text)
    .bind(&prepared.fingerprint)
    .bind(prepared.importance)
    .bind(prepared.confidence)
    .bind(prepared.status.as_str())
    .bind(conflict)
    .bind(now)
    .bind(now)
    .bind(prepared.superseded_by.as_deref())
    .bind(&metadata_json)
    .execute(&mut *connection)
    .await?;
    insert_sources_on(connection, &id, &prepared.sources, now).await?;
    insert_entities_on(connection, &id, entities, now).await?;
    recompute_source_count_on(connection, &id).await?;
    Ok(id)
}

async fn upsert_memory_on(
    connection: &mut SqliteConnection,
    prepared: &PreparedMemory,
    explicit_entities: &[String],
) -> Result<String, StorageError> {
    let now = sqlite_utc_now(connection).await?;
    let entities = collect_entities_on(
        connection,
        &prepared.text,
        explicit_entities,
        &prepared.sources,
    )
    .await?;
    let explicit_conflicts = matching_conflict_ids_on(connection, prepared).await?;

    if !explicit_conflicts.is_empty() {
        mark_conflicts_on(connection, &explicit_conflicts, &now).await?;
        return insert_memory_on(connection, prepared, &entities, &now, true).await;
    }

    if let Some(existing_id) = find_exact_memory_on(connection, prepared).await? {
        merge_memory_on(connection, &existing_id, prepared, &entities, &now).await?;
        return Ok(existing_id);
    }

    if prepared.status == AgentMemoryStatus::Active {
        let candidate_tokens = similarity_tokens(&prepared.normalized_text);
        let candidate_negated = contains_negation(&prepared.normalized_text);
        let rows = sqlx::query(
            "SELECT id, normalized_text FROM agent_memories \
             WHERE scope = ? AND scope_id = ? AND kind = ? AND status = 'active' \
             ORDER BY updated_at DESC, id ASC LIMIT ?",
        )
        .bind(prepared.scope.as_str())
        .bind(&prepared.scope_id)
        .bind(prepared.kind.as_str())
        .bind(MAX_NEAR_CANDIDATES)
        .fetch_all(&mut *connection)
        .await?;
        let mut best_match: Option<(f64, String)> = None;
        let mut polarity_conflicts = Vec::new();
        for row in rows {
            let id: String = row.try_get("id")?;
            let normalized_text: String = row.try_get("normalized_text")?;
            let similarity = jaccard(&candidate_tokens, &similarity_tokens(&normalized_text));
            if similarity < NEAR_DEDUPE_THRESHOLD {
                continue;
            }
            if contains_negation(&normalized_text) != candidate_negated {
                polarity_conflicts.push(id);
                continue;
            }
            let replace = best_match.as_ref().is_none_or(|(best_score, best_id)| {
                similarity > *best_score
                    || (similarity == *best_score && id.as_str() < best_id.as_str())
            });
            if replace {
                best_match = Some((similarity, id));
            }
        }
        if !polarity_conflicts.is_empty() {
            mark_conflicts_on(connection, &polarity_conflicts, &now).await?;
            return insert_memory_on(connection, prepared, &entities, &now, true).await;
        }
        if let Some((_, memory_id)) = best_match {
            merge_memory_on(connection, &memory_id, prepared, &entities, &now).await?;
            return Ok(memory_id);
        }
    }

    insert_memory_on(connection, prepared, &entities, &now, false).await
}

fn escape_like_token(value: &str) -> String {
    value
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_")
}

fn build_fts_query(units: &[String]) -> Option<String> {
    if units.is_empty() {
        return None;
    }
    Some(
        units
            .iter()
            .map(|unit| format!("\"{}\"", unit.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" OR "),
    )
}

async fn table_exists(connection: &mut SqliteConnection, name: &str) -> Result<bool, StorageError> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?")
            .bind(name)
            .fetch_one(&mut *connection)
            .await?;
    Ok(count > 0)
}

fn search_statuses(query: &AgentMemorySearchQuery) -> Vec<AgentMemoryStatus> {
    if let Some(status) = query.status {
        vec![status]
    } else if query.include_inactive {
        Vec::new()
    } else {
        vec![AgentMemoryStatus::Active]
    }
}

fn push_search_filters(
    builder: &mut QueryBuilder<Sqlite>,
    query: &AgentMemorySearchQuery,
    statuses: &[AgentMemoryStatus],
) {
    if !query.scopes.is_empty() {
        builder.push(" AND m.scope IN (");
        for (index, scope) in query.scopes.iter().enumerate() {
            if index > 0 {
                builder.push(", ");
            }
            builder.push_bind(scope.as_str());
        }
        builder.push(")");
    }
    if let Some(scope_id) = clean_optional(query.scope_id.as_deref()) {
        builder.push(" AND m.scope_id = ");
        builder.push_bind(scope_id);
    }
    if let Some(kind) = query.kind {
        builder.push(" AND m.kind = ");
        builder.push_bind(kind.as_str());
    }
    if !statuses.is_empty() {
        builder.push(" AND m.status IN (");
        for (index, status) in statuses.iter().enumerate() {
            if index > 0 {
                builder.push(", ");
            }
            builder.push_bind(status.as_str());
        }
        builder.push(")");
    }

    let paper_id = clean_optional(query.paper_id.as_deref());
    let conversation_id = clean_optional(query.conversation_id.as_deref());
    match (paper_id, conversation_id) {
        (Some(paper_id), Some(conversation_id)) => {
            builder.push(
                " AND (m.scope = 'user' \
                   OR (m.scope = 'paper' AND m.scope_id = ",
            );
            builder.push_bind(&paper_id);
            builder.push(") OR (m.scope = 'conversation' AND m.scope_id = ");
            builder.push_bind(&conversation_id);
            builder.push("))");
        }
        (Some(paper_id), None) => {
            builder.push(
                " AND (m.scope = 'user' \
                   OR (m.scope = 'paper' AND m.scope_id = ",
            );
            builder.push_bind(&paper_id);
            builder.push(
                ") OR (m.scope = 'conversation' AND EXISTS ( \
                    SELECT 1 FROM agent_memory_sources AS scope_source \
                    WHERE scope_source.memory_id = m.id AND scope_source.paper_id = ",
            );
            builder.push_bind(&paper_id);
            builder.push(")))");
        }
        (None, Some(conversation_id)) => {
            builder.push(
                " AND (m.scope = 'user' \
                   OR (m.scope = 'conversation' AND m.scope_id = ",
            );
            builder.push_bind(&conversation_id);
            builder.push(
                ") OR (m.scope = 'paper' AND EXISTS ( \
                    SELECT 1 FROM agent_memory_sources AS scope_source \
                    WHERE scope_source.memory_id = m.id AND scope_source.conversation_id = ",
            );
            builder.push_bind(&conversation_id);
            builder.push(")))");
        }
        (None, None) => {}
    }
}

async fn search_fts_ids(
    connection: &mut SqliteConnection,
    table: &'static str,
    fts_query: &str,
    query: &AgentMemorySearchQuery,
    statuses: &[AgentMemoryStatus],
    limit: usize,
) -> Result<Vec<String>, StorageError> {
    let mut builder = QueryBuilder::<Sqlite>::new("SELECT m.id FROM ");
    builder.push(table);
    builder.push(" JOIN agent_memories AS m ON m.rowid = ");
    builder.push(table);
    builder.push(".rowid WHERE ");
    builder.push(table);
    builder.push(" MATCH ");
    builder.push_bind(fts_query);
    push_search_filters(&mut builder, query, statuses);
    builder.push(" ORDER BY bm25(");
    builder.push(table);
    builder.push(") ASC, m.updated_at DESC, m.id ASC LIMIT ");
    builder.push_bind(limit as i64);
    let rows = builder.build().fetch_all(&mut *connection).await?;
    rows.iter()
        .map(|row| row.try_get("id").map_err(StorageError::from))
        .collect()
}

async fn search_like_ids(
    connection: &mut SqliteConnection,
    units: &[String],
    query: &AgentMemorySearchQuery,
    statuses: &[AgentMemoryStatus],
    limit: usize,
) -> Result<Vec<String>, StorageError> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder = QueryBuilder::<Sqlite>::new("SELECT m.id FROM agent_memories AS m WHERE (");
    for (index, unit) in units.iter().enumerate() {
        if index > 0 {
            builder.push(" OR ");
        }
        builder.push("m.normalized_text LIKE ");
        builder.push_bind(format!("%{}%", escape_like_token(unit)));
        builder.push(" ESCAPE '!'");
    }
    builder.push(")");
    push_search_filters(&mut builder, query, statuses);
    builder.push(" ORDER BY m.updated_at DESC, m.id ASC LIMIT ");
    builder.push_bind(limit as i64);
    let rows = builder.build().fetch_all(&mut *connection).await?;
    rows.iter()
        .map(|row| row.try_get("id").map_err(StorageError::from))
        .collect()
}

async fn search_entity_ids(
    connection: &mut SqliteConnection,
    normalized_query: &str,
    query: &AgentMemorySearchQuery,
    statuses: &[AgentMemoryStatus],
    limit: usize,
) -> Result<Vec<String>, StorageError> {
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT DISTINCT m.id FROM agent_memory_entities AS e \
         JOIN agent_memories AS m ON m.id = e.memory_id \
         WHERE length(e.normalized_entity) >= 2 AND (instr(",
    );
    builder.push_bind(normalized_query);
    builder.push(", e.normalized_entity) > 0 OR instr(e.normalized_entity, ");
    builder.push_bind(normalized_query);
    builder.push(") > 0)");
    push_search_filters(&mut builder, query, statuses);
    builder.push(" ORDER BY m.updated_at DESC, m.id ASC LIMIT ");
    builder.push_bind(limit as i64);
    let rows = builder.build().fetch_all(&mut *connection).await?;
    rows.iter()
        .map(|row| row.try_get("id").map_err(StorageError::from))
        .collect()
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn parse_rfc3339_seconds(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<u32>().ok()?;
    let day = value.get(8..10)?.parse::<u32>().ok()?;
    let hour = value.get(11..13)?.parse::<i64>().ok()?;
    let minute = value.get(14..16)?.parse::<i64>().ok()?;
    let second = value.get(17..19)?.parse::<i64>().ok()?;
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let mut position = 19;
    if bytes.get(position) == Some(&b'.') {
        position += 1;
        while bytes
            .get(position)
            .is_some_and(|byte| byte.is_ascii_digit())
        {
            position += 1;
        }
    }
    let offset_seconds = match value.get(position..)? {
        "" | "Z" | "z" => 0,
        suffix if suffix.len() == 6 => {
            let sign = match suffix.as_bytes().first().copied()? {
                b'+' => 1_i64,
                b'-' => -1_i64,
                _ => return None,
            };
            if suffix.as_bytes().get(3) != Some(&b':') {
                return None;
            }
            let offset_hour = suffix.get(1..3)?.parse::<i64>().ok()?;
            let offset_minute = suffix.get(4..6)?.parse::<i64>().ok()?;
            if !(0..=23).contains(&offset_hour) || !(0..=59).contains(&offset_minute) {
                return None;
            }
            sign * (offset_hour * 3600 + offset_minute * 60)
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset_seconds)
}

fn unix_now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn recency_score(updated_at: &str, now: i64) -> f64 {
    let Some(updated) = parse_rfc3339_seconds(updated_at) else {
        return 0.0;
    };
    let age = (now - updated).max(0) as f64;
    0.5_f64.powf(age / RECENCY_HALF_LIFE_SECONDS)
}

fn scope_score(record: &AgentMemoryRecord, query: &AgentMemorySearchQuery) -> f64 {
    if query
        .scope_id
        .as_deref()
        .map(str::trim)
        .is_some_and(|scope_id| !scope_id.is_empty() && scope_id == record.scope_id)
    {
        return 1.0;
    }
    match record.scope {
        AgentMemoryScope::Paper
            if query
                .paper_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|paper_id| paper_id == record.scope_id) =>
        {
            1.0
        }
        AgentMemoryScope::Conversation
            if query
                .conversation_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|conversation_id| conversation_id == record.scope_id) =>
        {
            1.0
        }
        AgentMemoryScope::User => 0.75,
        scope if query.scopes.contains(&scope) => 0.8,
        _ => 0.5,
    }
}

fn find_case_insensitive(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(left, right)| left.to_lowercase().eq(right.to_lowercase()))
    })
}

fn build_snippet(text: &str, units: &[String]) -> String {
    let characters = text.chars().collect::<Vec<_>>();
    if characters.len() <= MAX_SNIPPET_CHARS {
        return text.to_owned();
    }
    let match_start = units
        .iter()
        .filter_map(|unit| {
            let needle = unit.chars().collect::<Vec<_>>();
            find_case_insensitive(&characters, &needle)
        })
        .min()
        .unwrap_or(0);
    let half = MAX_SNIPPET_CHARS / 2;
    let mut start = match_start.saturating_sub(half);
    start = start.min(characters.len() - MAX_SNIPPET_CHARS);
    let end = (start + MAX_SNIPPET_CHARS).min(characters.len());
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.extend(&characters[start..end]);
    if end < characters.len() {
        snippet.push('…');
    }
    snippet
}

fn compare_score(left: &AgentMemorySearchHit, right: &AgentMemorySearchHit) -> Ordering {
    right
        .score
        .partial_cmp(&left.score)
        .unwrap_or(Ordering::Equal)
        .then_with(|| right.memory.updated_at.cmp(&left.memory.updated_at))
        .then_with(|| left.memory.id.cmp(&right.memory.id))
}

async fn cleanup_conversation_memories_on(
    connection: &mut SqliteConnection,
    conversation_id: &str,
    now: &str,
) -> Result<AgentConversationMemoryCleanup, StorageError> {
    let deleted_conversation =
        sqlx::query("DELETE FROM agent_memories WHERE scope = 'conversation' AND scope_id = ?")
            .bind(conversation_id)
            .execute(&mut *connection)
            .await?
            .rows_affected();

    let removed_sources = sqlx::query("DELETE FROM agent_memory_sources WHERE conversation_id = ?")
        .bind(conversation_id)
        .execute(&mut *connection)
        .await?
        .rows_affected();

    let archived: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_memories AS m \
         WHERE m.scope = 'paper' AND m.status = 'active' \
           AND NOT EXISTS ( \
               SELECT 1 FROM agent_memory_sources AS source WHERE source.memory_id = m.id \
           )",
    )
    .fetch_one(&mut *connection)
    .await?;

    sqlx::query(
        "UPDATE agent_memories \
         SET source_count = ( \
                 SELECT COUNT(*) FROM agent_memory_sources AS source \
                 WHERE source.memory_id = agent_memories.id \
             ), \
             status = CASE \
                 WHEN scope = 'paper' AND NOT EXISTS ( \
                     SELECT 1 FROM agent_memory_sources AS source \
                     WHERE source.memory_id = agent_memories.id \
                 ) AND status = 'active' THEN 'archived' \
                 ELSE status \
             END, \
             updated_at = CASE \
                 WHEN scope = 'paper' AND NOT EXISTS ( \
                     SELECT 1 FROM agent_memory_sources AS source \
                     WHERE source.memory_id = agent_memories.id \
                 ) AND status = 'active' THEN ? \
                 ELSE updated_at \
             END \
         WHERE source_count <> ( \
                 SELECT COUNT(*) FROM agent_memory_sources AS source \
                 WHERE source.memory_id = agent_memories.id \
             ) \
            OR (scope = 'paper' AND status = 'active' AND NOT EXISTS ( \
                 SELECT 1 FROM agent_memory_sources AS source \
                 WHERE source.memory_id = agent_memories.id \
             ))",
    )
    .bind(now)
    .execute(&mut *connection)
    .await?;

    Ok(AgentConversationMemoryCleanup {
        conversation_memories_deleted: deleted_conversation,
        paper_sources_removed: removed_sources,
        paper_memories_archived: u64::try_from(archived).unwrap_or(0),
    })
}

async fn trigram_tokenizer_available(connection: &mut SqliteConnection) -> bool {
    let created = sqlx::query(
        "CREATE VIRTUAL TABLE IF NOT EXISTS temp.dp_agent_memory_trigram_probe \
         USING fts5(value, tokenize='trigram')",
    )
    .execute(&mut *connection)
    .await
    .is_ok();
    let _ = sqlx::query("DROP TABLE IF EXISTS temp.dp_agent_memory_trigram_probe")
        .execute(&mut *connection)
        .await;
    created
}

async fn ensure_word_fts_on(connection: &mut SqliteConnection) -> Result<bool, StorageError> {
    let existed = table_exists(connection, "agent_memory_fts_word").await?;
    if !existed {
        sqlx::query(WORD_FTS_DDL).execute(&mut *connection).await?;
    }
    for trigger in [
        WORD_FTS_INSERT_TRIGGER,
        WORD_FTS_DELETE_TRIGGER,
        WORD_FTS_UPDATE_TRIGGER,
    ] {
        sqlx::query(trigger).execute(&mut *connection).await?;
    }
    Ok(!existed)
}

async fn ensure_trigram_fts_on(connection: &mut SqliteConnection) -> Result<bool, StorageError> {
    if !trigram_tokenizer_available(connection).await {
        for trigger in [
            "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_ai",
            "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_ad",
            "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_au",
        ] {
            let _ = sqlx::query(trigger).execute(&mut *connection).await;
        }
        let _ = sqlx::query("DROP TABLE IF EXISTS agent_memory_fts_trigram")
            .execute(&mut *connection)
            .await;
        return Ok(false);
    }
    let existed = table_exists(connection, "agent_memory_fts_trigram").await?;
    if !existed {
        sqlx::query(TRIGRAM_FTS_DDL)
            .execute(&mut *connection)
            .await?;
    }
    for trigger in [
        TRIGRAM_FTS_INSERT_TRIGGER,
        TRIGRAM_FTS_DELETE_TRIGGER,
        TRIGRAM_FTS_UPDATE_TRIGGER,
    ] {
        sqlx::query(trigger).execute(&mut *connection).await?;
    }
    Ok(!existed)
}

pub(crate) async fn ensure_memory_schema(pool: &SqlitePool) -> Result<(), StorageError> {
    let mut connection = pool.acquire().await?;
    let word_created = ensure_word_fts_on(&mut connection).await?;
    let trigram_created = ensure_trigram_fts_on(&mut connection).await?;
    if word_created {
        sqlx::query("INSERT INTO agent_memory_fts_word(agent_memory_fts_word) VALUES ('rebuild')")
            .execute(&mut *connection)
            .await?;
    }
    if trigram_created {
        sqlx::query(
            "INSERT INTO agent_memory_fts_trigram(agent_memory_fts_trigram) VALUES ('rebuild')",
        )
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

pub(crate) async fn rebuild_memory_fts(pool: &SqlitePool) -> Result<(), StorageError> {
    ensure_memory_schema(pool).await?;
    let mut connection = pool.acquire().await?;
    if table_exists(&mut connection, "agent_memory_fts_word").await? {
        sqlx::query("INSERT INTO agent_memory_fts_word(agent_memory_fts_word) VALUES ('rebuild')")
            .execute(&mut *connection)
            .await?;
    }
    if trigram_tokenizer_available(&mut connection).await
        && table_exists(&mut connection, "agent_memory_fts_trigram").await?
    {
        sqlx::query(
            "INSERT INTO agent_memory_fts_trigram(agent_memory_fts_trigram) VALUES ('rebuild')",
        )
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

impl Storage {
    pub async fn agent_upsert_memory(
        &self,
        input: &AgentMemoryInput,
    ) -> Result<AgentMemoryRecord, StorageError> {
        let prepared = prepare_memory_input(input)?;
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let memory_id = upsert_memory_on(&mut transaction, &prepared, &input.entities).await?;
        let record = load_record_on(&mut transaction, &memory_id)
            .await?
            .ok_or(StorageError::InvalidRecord)?;
        transaction.commit().await?;
        Ok(record)
    }

    pub async fn agent_link_memory_source(
        &self,
        memory_id: &str,
        source: &AgentMemorySourceInput,
    ) -> Result<AgentMemoryRecord, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let record = load_record_on(&mut transaction, memory_id)
            .await?
            .ok_or_else(|| StorageError::InvalidValue("memory does not exist".to_owned()))?;
        let prepared = PreparedSource::prepare(source, record.scope, &record.scope_id)?;
        if record.scope == AgentMemoryScope::Paper {
            let existing_proof = record
                .sources
                .iter()
                .any(|item| source_record_is_paper_proof(item, &record.scope_id));
            if !existing_proof && !prepared.is_paper_proof(&record.scope_id) {
                return Err(StorageError::InvalidValue(
                    "paper memory requires a verifiable paper or attachment source".to_owned(),
                ));
            }
            if prepared.kind != AgentMemorySourceKind::Web
                && !prepared.is_paper_proof(&record.scope_id)
            {
                return Err(StorageError::InvalidValue(
                    "paper memory source is not verifiable".to_owned(),
                ));
            }
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        insert_sources_on(
            &mut transaction,
            memory_id,
            std::slice::from_ref(&prepared),
            &now,
        )
        .await?;
        let entities = collect_entities_on(&mut transaction, "", &[], &[prepared]).await?;
        insert_entities_on(&mut transaction, memory_id, &entities, &now).await?;
        sqlx::query(
            "UPDATE agent_memories SET updated_at = ?, \
                 source_count = (SELECT COUNT(*) FROM agent_memory_sources WHERE memory_id = ?) \
             WHERE id = ?",
        )
        .bind(&now)
        .bind(memory_id)
        .bind(memory_id)
        .execute(&mut *transaction)
        .await?;
        let updated = load_record_on(&mut transaction, memory_id)
            .await?
            .ok_or(StorageError::InvalidRecord)?;
        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn agent_get_memory(
        &self,
        memory_id: &str,
    ) -> Result<Option<AgentMemoryRecord>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        load_record_on(&mut connection, memory_id).await
    }

    pub async fn agent_list_memories(
        &self,
        query: &AgentMemoryListQuery,
    ) -> Result<Vec<AgentMemoryRecord>, StorageError> {
        let limit = query.limit.clamp(1, MAX_MEMORY_LIST_LIMIT);
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let search_query = AgentMemorySearchQuery {
            query: String::new(),
            scopes: query.scope.into_iter().collect(),
            scope_id: query.scope_id.clone(),
            paper_id: query.paper_id.clone(),
            conversation_id: query.conversation_id.clone(),
            kind: query.kind,
            status: query.status,
            include_inactive: query.include_inactive,
            limit,
        };
        let statuses = if let Some(status) = query.status {
            vec![status]
        } else if query.include_inactive {
            Vec::new()
        } else {
            vec![AgentMemoryStatus::Active]
        };
        let mut builder =
            QueryBuilder::<Sqlite>::new("SELECT id FROM agent_memories AS m WHERE 1 = 1");
        push_search_filters(&mut builder, &search_query, &statuses);
        builder.push(" ORDER BY m.updated_at DESC, m.id ASC LIMIT ");
        builder.push_bind(limit as i64);
        let ids = builder
            .build()
            .fetch_all(&mut *connection)
            .await?
            .iter()
            .map(|row| row.try_get::<String, _>("id").map_err(StorageError::from))
            .collect::<Result<Vec<_>, _>>()?;
        let records = load_records_on(&mut connection, &ids).await?;
        let mut by_id = records
            .into_iter()
            .map(|record| (record.id.clone(), record))
            .collect::<BTreeMap<_, _>>();
        Ok(ids.into_iter().filter_map(|id| by_id.remove(&id)).collect())
    }

    pub async fn agent_search_memories(
        &self,
        query: &AgentMemorySearchQuery,
    ) -> Result<Vec<AgentMemorySearchHit>, StorageError> {
        let normalized_query = normalize_memory_text(&query.query);
        if normalized_query.is_empty() {
            return Ok(Vec::new());
        }
        let units = search_units(&normalized_query);
        if units.is_empty() {
            return Ok(Vec::new());
        }
        let limit = query.limit.clamp(1, MAX_MEMORY_SEARCH_LIMIT);
        let candidate_limit = limit.saturating_mul(8).clamp(100, 500);
        let statuses = search_statuses(query);
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let mut lexical_sources: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut candidate_ids = BTreeSet::new();
        let mut degraded = false;

        let word_terms = units
            .iter()
            .filter(|unit| unit.chars().count() >= 2)
            .cloned()
            .collect::<Vec<_>>();
        let word_available = table_exists(&mut connection, "agent_memory_fts_word").await?;
        if let Some(fts_query) = build_fts_query(&word_terms) {
            if word_available {
                match search_fts_ids(
                    &mut connection,
                    "agent_memory_fts_word",
                    &fts_query,
                    query,
                    &statuses,
                    candidate_limit,
                )
                .await
                {
                    Ok(ids) => {
                        for id in ids {
                            lexical_sources
                                .entry(id.clone())
                                .or_default()
                                .insert("fts_word".to_owned());
                            candidate_ids.insert(id);
                        }
                    }
                    Err(_) => degraded = true,
                }
            } else {
                degraded = true;
            }
        }

        let trigram_terms = units
            .iter()
            .filter(|unit| unit.chars().count() >= 3)
            .cloned()
            .collect::<Vec<_>>();
        let needs_trigram = trigram_terms.iter().any(|unit| contains_cjk(unit));
        let trigram_available = table_exists(&mut connection, "agent_memory_fts_trigram").await?;
        if let Some(fts_query) = build_fts_query(&trigram_terms) {
            if trigram_available {
                match search_fts_ids(
                    &mut connection,
                    "agent_memory_fts_trigram",
                    &fts_query,
                    query,
                    &statuses,
                    candidate_limit,
                )
                .await
                {
                    Ok(ids) => {
                        for id in ids {
                            lexical_sources
                                .entry(id.clone())
                                .or_default()
                                .insert("fts_trigram".to_owned());
                            candidate_ids.insert(id);
                        }
                    }
                    Err(_) => degraded = true,
                }
            } else if needs_trigram {
                degraded = true;
            }
        }

        if let Ok(ids) = search_entity_ids(
            &mut connection,
            &normalized_query,
            query,
            &statuses,
            candidate_limit,
        )
        .await
        {
            for id in ids {
                lexical_sources
                    .entry(id.clone())
                    .or_default()
                    .insert("entity".to_owned());
                candidate_ids.insert(id);
            }
        }

        let has_short_unit = units.iter().any(|unit| unit.chars().count() < 3);
        if (degraded || has_short_unit || candidate_ids.is_empty())
            && let Ok(ids) =
                search_like_ids(&mut connection, &units, query, &statuses, candidate_limit).await
        {
            for id in ids {
                lexical_sources
                    .entry(id.clone())
                    .or_default()
                    .insert("like".to_owned());
                candidate_ids.insert(id);
            }
        }

        let candidate_ids = candidate_ids.into_iter().collect::<Vec<_>>();
        let records = load_records_on(&mut connection, &candidate_ids).await?;
        let now = unix_now_seconds();
        let mut hits = Vec::with_capacity(records.len());
        for record in records {
            let matched_units = units
                .iter()
                .filter(|unit| record.normalized_text.contains(unit.as_str()))
                .count();
            let mut lexical = if units.is_empty() {
                0.0
            } else {
                matched_units as f64 / units.len() as f64
            };
            if normalized_query.chars().count() >= 3
                && record.normalized_text.contains(&normalized_query)
            {
                lexical = (lexical + 0.15).min(1.0);
            }
            let entity = if record.entities.iter().any(|entity| {
                let entity_chars = entity.chars().count();
                entity_chars >= 2
                    && (normalized_query.contains(entity.as_str())
                        || (normalized_query.chars().count() >= 3
                            && entity.contains(&normalized_query)))
            }) {
                1.0
            } else {
                0.0
            };
            let components = AgentMemoryScoreComponents {
                lexical,
                scope: scope_score(&record, query),
                recency: recency_score(&record.updated_at, now),
                importance: record.importance.clamp(0.0, 1.0),
                confidence: record.confidence.clamp(0.0, 1.0),
                entity,
            };
            let score = SCORE_LEXICAL * components.lexical
                + SCORE_SCOPE * components.scope
                + SCORE_RECENCY * components.recency
                + SCORE_IMPORTANCE * components.importance
                + SCORE_CONFIDENCE * components.confidence
                + SCORE_ENTITY * components.entity;
            let sources = lexical_sources
                .remove(&record.id)
                .unwrap_or_default()
                .into_iter()
                .collect::<Vec<_>>();
            let snippet = build_snippet(&record.text, &units);
            hits.push(AgentMemorySearchHit {
                memory: record,
                score,
                score_components: components,
                snippet,
                lexical_sources: sources,
            });
        }
        hits.sort_by(compare_score);
        hits.truncate(limit);
        Ok(hits)
    }

    pub async fn agent_delete_memory(&self, memory_id: &str) -> Result<bool, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM agent_memories WHERE id = ?")
            .bind(memory_id.trim())
            .execute(&mut *transaction)
            .await?
            .rows_affected();
        transaction.commit().await?;
        Ok(deleted > 0)
    }

    pub async fn agent_reset_memories(
        &self,
        scope: Option<AgentMemoryScope>,
        scope_id: Option<&str>,
    ) -> Result<u64, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let mut builder = QueryBuilder::<Sqlite>::new("DELETE FROM agent_memories WHERE 1 = 1");
        if let Some(scope) = scope {
            builder.push(" AND scope = ");
            builder.push_bind(scope.as_str());
        }
        if let Some(scope_id) = clean_optional(scope_id) {
            builder.push(" AND scope_id = ");
            builder.push_bind(scope_id);
        }
        let deleted = builder
            .build()
            .execute(&mut *transaction)
            .await?
            .rows_affected();
        transaction.commit().await?;
        Ok(deleted)
    }

    pub async fn agent_record_memory_recall(
        &self,
        memory_ids: &[String],
    ) -> Result<u64, StorageError> {
        let ids = memory_ids
            .iter()
            .map(|id| id.trim())
            .filter(|id| !id.is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(0);
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let mut builder =
            QueryBuilder::<Sqlite>::new("UPDATE agent_memories SET last_recalled_at = ");
        builder.push_bind(&now);
        builder.push(" WHERE id IN (");
        for (index, id) in ids.iter().enumerate() {
            if index > 0 {
                builder.push(", ");
            }
            builder.push_bind(*id);
        }
        builder.push(")");
        let updated = builder
            .build()
            .execute(&mut *transaction)
            .await?
            .rows_affected();
        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn agent_cleanup_conversation_memories(
        &self,
        conversation_id: &str,
    ) -> Result<AgentConversationMemoryCleanup, StorageError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Err(StorageError::InvalidValue(
                "conversationId is required".to_owned(),
            ));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let result =
            cleanup_conversation_memories_on(&mut transaction, conversation_id, &now).await?;
        transaction.commit().await?;
        Ok(result)
    }

    pub async fn agent_rebuild_memory_search_index(&self) -> Result<(), StorageError> {
        rebuild_memory_fts(&self.pool()).await
    }
}
