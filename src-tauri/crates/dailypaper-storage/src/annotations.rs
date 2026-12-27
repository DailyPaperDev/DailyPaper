use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection};

use crate::sql::{paper_exists, sqlite_utc_now};
use crate::{Storage, StorageError};

const ANNOTATION_KINDS: [&str; 3] = ["highlight", "underline", "strikeout"];
const MAX_QUADS: usize = 2000;
const MAX_PAGES: usize = 100;
const MAX_COORD: f64 = 1_000_000.0;
const MAX_QUOTE: usize = 4000;
const MAX_NOTE: usize = 10000;
const MAX_CONTEXT: usize = 256;
const MAX_ID: usize = 128;
const ANNOTATION_STATUSES: [&str; 3] = ["pending", "confirmed", "discarded"];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationPage {
    pub page_index: i64,
    pub quads: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfAnnotation {
    pub id: String,
    pub paper_id: String,
    pub page_index: i64,
    pub kind: String,
    pub color: String,
    pub quads: Vec<Vec<f64>>,
    pub pages: Vec<AnnotationPage>,
    pub quote: String,
    pub prefix: String,
    pub suffix: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
    pub attachment_id: Option<String>,
    pub source: String,
    pub status: String,
    pub conversation_id: Option<String>,
    pub run_id: Option<String>,
    pub tool_call_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentAnnotationInput {
    pub attachment_id: Option<String>,
    pub page_index: i64,
    pub kind: String,
    pub color: String,
    pub quads: Vec<Vec<f64>>,
    pub pages: Option<Vec<AnnotationPage>>,
    pub quote: String,
    pub note: String,
    pub conversation_id: Option<String>,
    pub run_id: Option<String>,
    pub tool_call_id: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum AnnotationError {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl From<sqlx::Error> for AnnotationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error.into())
    }
}

fn validation(message: impl Into<String>) -> AnnotationError {
    AnnotationError::Validation(message.into())
}

fn clean_text(
    value: Option<&Value>,
    default_text: &str,
    name: &str,
    limit: usize,
    strip: bool,
) -> Result<String, AnnotationError> {
    match value {
        None => clean_text_string(default_text, name, limit, strip),
        Some(Value::String(text)) => clean_text_string(text, name, limit, strip),
        Some(_) => Err(validation(format!("{name} 必须是字符串"))),
    }
}

fn clean_text_string(
    text: &str,
    name: &str,
    limit: usize,
    strip: bool,
) -> Result<String, AnnotationError> {
    let text = if strip {
        text.trim().to_owned()
    } else {
        text.to_owned()
    };
    if text.chars().count() > limit {
        return Err(validation(format!("{name} 不能超过 {limit} 个字符")));
    }
    Ok(text)
}

fn clean_quad_coordinates(numbers: &[f64]) -> Result<Vec<f64>, AnnotationError> {
    if numbers.len() != 8 {
        return Err(validation("每个 quad 必须包含 8 个坐标值"));
    }
    let mut values = Vec::with_capacity(8);
    for &number in numbers {
        if !number.is_finite() || number < 0.0 || number > MAX_COORD {
            return Err(validation("quad 坐标超出有效范围"));
        }
        let rounded = (number * 10_000.0).round() / 10_000.0;
        values.push(if rounded == 0.0 { 0.0 } else { rounded });
    }
    Ok(values)
}

fn clean_quads_vec(quads: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, AnnotationError> {
    if quads.is_empty() {
        return Err(validation("quads 必须是非空数组"));
    }
    if quads.len() > MAX_QUADS {
        return Err(validation(format!("quads 最多允许 {MAX_QUADS} 个选区")));
    }
    quads
        .iter()
        .map(|quad| clean_quad_coordinates(quad))
        .collect()
}

fn clean_quads(value: Option<&Value>) -> Result<Vec<Vec<f64>>, AnnotationError> {
    let Some(Value::Array(items)) = value else {
        return Err(validation("quads 必须是非空数组"));
    };
    if items.is_empty() {
        return Err(validation("quads 必须是非空数组"));
    }
    if items.len() > MAX_QUADS {
        return Err(validation(format!("quads 最多允许 {MAX_QUADS} 个选区")));
    }
    let mut cleaned = Vec::with_capacity(items.len());
    for quad in items {
        let Value::Array(numbers) = quad else {
            return Err(validation("每个 quad 必须包含 8 个坐标值"));
        };
        if numbers.len() != 8 {
            return Err(validation("每个 quad 必须包含 8 个坐标值"));
        }
        let mut values = Vec::with_capacity(8);
        for raw in numbers {
            let Some(number) = raw.as_f64() else {
                return Err(validation("quad 坐标必须是数字"));
            };
            values.push(number);
        }
        cleaned.push(clean_quad_coordinates(&values)?);
    }
    Ok(cleaned)
}

fn clean_color_text(text: &str) -> Result<String, AnnotationError> {
    let bytes = text.as_bytes();
    if bytes.len() != 7
        || bytes[0] != b'#'
        || !bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(validation("颜色必须是 #RRGGBB 格式"));
    }
    Ok(text.to_ascii_lowercase())
}

fn clean_color(value: Option<&Value>) -> Result<String, AnnotationError> {
    let Some(Value::String(text)) = value else {
        return Err(validation("颜色必须是 #RRGGBB 格式"));
    };
    clean_color_text(text)
}

fn validate_page_index(index: i64) -> Result<i64, AnnotationError> {
    if !(0..=100_000).contains(&index) {
        return Err(validation("pageIndex 必须是非负整数"));
    }
    Ok(index)
}

fn clean_page_index(value: Option<&Value>) -> Result<i64, AnnotationError> {
    let Some(Value::Number(number)) = value else {
        return Err(validation("pageIndex 必须是非负整数"));
    };
    let Some(index) = number.as_i64() else {
        return Err(validation("pageIndex 必须是非负整数"));
    };
    validate_page_index(index)
}

fn clean_pages(value: Option<&Value>) -> Result<Vec<AnnotationPage>, AnnotationError> {
    let Some(Value::Array(entries)) = value else {
        return Err(validation("pages 必须是非空数组"));
    };
    if entries.is_empty() {
        return Err(validation("pages 必须是非空数组"));
    }
    if entries.len() > MAX_PAGES {
        return Err(validation(format!("pages 最多允许 {MAX_PAGES} 页")));
    }
    let mut pages = Vec::with_capacity(entries.len());
    let mut seen = std::collections::BTreeSet::new();
    let mut total_quads = 0usize;
    for entry in entries {
        let Some(object) = entry.as_object() else {
            return Err(validation("每个 page 必须包含 pageIndex 与 quads"));
        };
        let page_index = clean_page_index(object.get("pageIndex"))?;
        if !seen.insert(page_index) {
            return Err(validation("pages 不能包含重复页码"));
        }
        let quads = clean_quads(object.get("quads"))?;
        total_quads += quads.len();
        if total_quads > MAX_QUADS {
            return Err(validation(format!("quads 总共最多允许 {MAX_QUADS} 个选区")));
        }
        pages.push(AnnotationPage { page_index, quads });
    }
    pages.sort_by_key(|page| page.page_index);
    Ok(pages)
}

fn clean_pages_vec(entries: &[AnnotationPage]) -> Result<Vec<AnnotationPage>, AnnotationError> {
    if entries.is_empty() {
        return Err(validation("pages 必须是非空数组"));
    }
    if entries.len() > MAX_PAGES {
        return Err(validation(format!("pages 最多允许 {MAX_PAGES} 页")));
    }
    let mut pages = Vec::with_capacity(entries.len());
    let mut seen = std::collections::BTreeSet::new();
    let mut total_quads = 0usize;
    for entry in entries {
        let page_index = validate_page_index(entry.page_index)?;
        if !seen.insert(page_index) {
            return Err(validation("pages 不能包含重复页码"));
        }
        let quads = clean_quads_vec(&entry.quads)?;
        total_quads += quads.len();
        if total_quads > MAX_QUADS {
            return Err(validation(format!("quads 总共最多允许 {MAX_QUADS} 个选区")));
        }
        pages.push(AnnotationPage { page_index, quads });
    }
    pages.sort_by_key(|page| page.page_index);
    Ok(pages)
}

fn resolve_pages(
    payload: &serde_json::Map<String, Value>,
) -> Result<Vec<AnnotationPage>, AnnotationError> {
    let raw_pages = payload.get("pages").filter(|value| !value.is_null());
    let raw_page_index = payload.get("pageIndex").filter(|value| !value.is_null());
    let raw_quads = payload.get("quads").filter(|value| !value.is_null());
    if let Some(raw_pages) = raw_pages {
        let pages = clean_pages(Some(raw_pages))?;
        if raw_page_index.is_some() || raw_quads.is_some() {
            let (Some(raw_page_index), Some(raw_quads)) = (raw_page_index, raw_quads) else {
                return Err(validation("pageIndex 与 quads 需同时提供"));
            };
            let legacy_page = clean_page_index(Some(raw_page_index))?;
            let legacy_quads = clean_quads(Some(raw_quads))?;
            let first = &pages[0];
            if legacy_page != first.page_index || legacy_quads != first.quads {
                return Err(validation("pages 首页必须与 pageIndex/quads 一致"));
            }
        }
        return Ok(pages);
    }
    let (Some(raw_page_index), Some(raw_quads)) = (raw_page_index, raw_quads) else {
        return Err(validation("需要提供 pages 或 pageIndex/quads"));
    };
    Ok(vec![AnnotationPage {
        page_index: clean_page_index(Some(raw_page_index))?,
        quads: clean_quads(Some(raw_quads))?,
    }])
}

fn resolve_agent_pages(
    input: &AgentAnnotationInput,
) -> Result<Vec<AnnotationPage>, AnnotationError> {
    if let Some(raw_pages) = &input.pages {
        let pages = clean_pages_vec(raw_pages)?;
        let page_index = validate_page_index(input.page_index)?;
        let quads = clean_quads_vec(&input.quads)?;
        let first = &pages[0];
        if first.page_index != page_index || first.quads != quads {
            return Err(validation("pages 首页必须与 pageIndex/quads 一致"));
        }
        return Ok(pages);
    }
    Ok(vec![AnnotationPage {
        page_index: validate_page_index(input.page_index)?,
        quads: clean_quads_vec(&input.quads)?,
    }])
}

fn clean_optional_id(value: Option<&str>, name: &str) -> Result<Option<String>, AnnotationError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let cleaned = value.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.chars().count() > MAX_ID {
        return Err(validation(format!("{name} 不能超过 {MAX_ID} 个字符")));
    }
    Ok(Some(cleaned.to_owned()))
}

fn clean_attachment_id_value(value: Option<&Value>) -> Result<Option<String>, AnnotationError> {
    match value.filter(|value| !value.is_null()) {
        None => Ok(None),
        Some(Value::String(text)) => clean_optional_id(Some(text), "attachmentId"),
        Some(_) => Err(validation("attachmentId 必须是字符串")),
    }
}

fn validate_kind(kind: &str) -> Result<(), AnnotationError> {
    if !ANNOTATION_KINDS.contains(&kind) {
        return Err(validation("kind 必须是 highlight、underline 或 strikeout"));
    }
    Ok(())
}

fn clean_status(status: &str) -> Result<&str, AnnotationError> {
    if !ANNOTATION_STATUSES.contains(&status) {
        return Err(validation("status 必须是 pending、confirmed 或 discarded"));
    }
    Ok(status)
}

fn resolve_action_status(action: &str) -> Result<&'static str, AnnotationError> {
    match action {
        "keep" => Ok("confirmed"),
        "discard" => Ok("discarded"),
        _ => Err(validation("action 必须是 keep 或 discard")),
    }
}

fn encode_pages(pages: &[AnnotationPage]) -> Result<String, StorageError> {
    let data = if pages.len() == 1 {
        serde_json::to_value(&pages[0].quads)?
    } else {
        serde_json::to_value(serde_json::json!({"version": 2, "pages": pages}))?
    };
    Ok(serde_json::to_string(&data)?)
}

fn decode_pages(page_index: i64, quads_json: &str) -> Vec<AnnotationPage> {
    let data = serde_json::from_str::<Value>(quads_json).unwrap_or(Value::Null);
    if let Some(pages) = data.get("pages").and_then(Value::as_array) {
        let mut decoded = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for entry in pages {
            let Some(object) = entry.as_object() else {
                continue;
            };
            let Some(index) = object.get("pageIndex").and_then(Value::as_i64) else {
                continue;
            };
            if !(0..=100_000).contains(&index) || !seen.insert(index) {
                continue;
            }
            let Some(Value::Array(quads)) = object.get("quads") else {
                continue;
            };
            if quads.is_empty() {
                continue;
            }
            let quads = quads
                .iter()
                .filter_map(Value::as_array)
                .map(|quad| quad.iter().filter_map(Value::as_f64).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            decoded.push(AnnotationPage {
                page_index: index,
                quads,
            });
        }
        if !decoded.is_empty() {
            decoded.sort_by_key(|page| page.page_index);
            return decoded;
        }
        return vec![AnnotationPage {
            page_index,
            quads: Vec::new(),
        }];
    }
    if let Value::Array(quads) = data {
        let quads = quads
            .iter()
            .filter_map(Value::as_array)
            .map(|quad| quad.iter().filter_map(Value::as_f64).collect::<Vec<_>>())
            .collect();
        return vec![AnnotationPage { page_index, quads }];
    }
    vec![AnnotationPage {
        page_index,
        quads: Vec::new(),
    }]
}

struct AnnotationRow {
    id: String,
    paper_id: String,
    page_index: i64,
    kind: String,
    color: String,
    quads_json: String,
    quote: String,
    prefix: String,
    suffix: String,
    note: String,
    created_at: String,
    updated_at: String,
    attachment_id: Option<String>,
    source: String,
    status: String,
    conversation_id: Option<String>,
    run_id: Option<String>,
    tool_call_id: Option<String>,
}

impl AnnotationRow {
    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Self, StorageError> {
        Ok(Self {
            id: row.try_get("id")?,
            paper_id: row.try_get("paper_id")?,
            page_index: row.try_get("page_index")?,
            kind: row.try_get("kind")?,
            color: row.try_get("color")?,
            quads_json: row.try_get("quads_json")?,
            quote: row.try_get("quote")?,
            prefix: row.try_get("prefix")?,
            suffix: row.try_get("suffix")?,
            note: row.try_get("note")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            attachment_id: row.try_get("attachment_id")?,
            source: row.try_get("source")?,
            status: row.try_get("status")?,
            conversation_id: row.try_get("conversation_id")?,
            run_id: row.try_get("run_id")?,
            tool_call_id: row.try_get("tool_call_id")?,
        })
    }

    fn public(&self) -> PdfAnnotation {
        let pages = decode_pages(self.page_index, &self.quads_json);
        let first = &pages[0];
        PdfAnnotation {
            id: self.id.clone(),
            paper_id: self.paper_id.clone(),
            page_index: first.page_index,
            kind: self.kind.clone(),
            color: self.color.clone(),
            quads: first.quads.clone(),
            pages,
            quote: self.quote.clone(),
            prefix: self.prefix.clone(),
            suffix: self.suffix.clone(),
            note: self.note.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            attachment_id: self.attachment_id.clone(),
            source: self.source.clone(),
            status: self.status.clone(),
            conversation_id: self.conversation_id.clone(),
            run_id: self.run_id.clone(),
            tool_call_id: self.tool_call_id.clone(),
        }
    }
}

async fn ensure_paper(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<(), AnnotationError> {
    if !paper_exists(connection, paper_id).await? {
        return Err(AnnotationError::NotFound("论文不存在".to_owned()));
    }
    Ok(())
}

impl Storage {
    pub async fn list_annotations(
        &self,
        paper_id: &str,
    ) -> Result<Vec<PdfAnnotation>, AnnotationError> {
        self.list_annotations_filtered(paper_id, None, false).await
    }

    pub async fn list_annotations_filtered(
        &self,
        paper_id: &str,
        attachment_id: Option<&str>,
        include_discarded: bool,
    ) -> Result<Vec<PdfAnnotation>, AnnotationError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        ensure_paper(&mut connection, paper_id).await?;
        let mut builder = QueryBuilder::<Sqlite>::new(
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE paper_id = ",
        );
        builder.push_bind(paper_id);
        if !include_discarded {
            builder.push(" AND status != 'discarded'");
        }
        if let Some(attachment_id) = attachment_id {
            builder.push(" AND attachment_id = ");
            builder.push_bind(attachment_id);
        }
        builder.push(" ORDER BY page_index ASC, created_at ASC, id ASC");
        let rows = builder.build().fetch_all(&mut *connection).await?;
        rows.iter()
            .map(AnnotationRow::from_row)
            .map(|row| Ok(row?.public()))
            .collect::<Result<Vec<_>, StorageError>>()
            .map_err(AnnotationError::from)
    }

    pub async fn list_agent_pending_annotations(
        &self,
        paper_id: &str,
        conversation_id: Option<&str>,
    ) -> Result<Vec<PdfAnnotation>, AnnotationError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        ensure_paper(&mut connection, paper_id).await?;
        let sql = if conversation_id.is_some() {
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE paper_id = ? AND source = 'agent' \
             AND status = 'pending' AND conversation_id = ? \
             ORDER BY page_index ASC, created_at ASC, id ASC"
        } else {
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE paper_id = ? AND source = 'agent' \
             AND status = 'pending' ORDER BY page_index ASC, created_at ASC, id ASC"
        };
        let mut query = sqlx::query(sql).bind(paper_id);
        if let Some(conversation_id) = conversation_id {
            query = query.bind(conversation_id);
        }
        let rows = query.fetch_all(&mut *connection).await?;
        rows.iter()
            .map(AnnotationRow::from_row)
            .map(|row| Ok(row?.public()))
            .collect::<Result<Vec<_>, StorageError>>()
            .map_err(AnnotationError::from)
    }

    pub async fn create_annotation(
        &self,
        paper_id: &str,
        payload: &Value,
    ) -> Result<PdfAnnotation, AnnotationError> {
        let pool = self.pool();
        let Some(object) = payload.as_object() else {
            return Err(validation("标注内容必须是对象"));
        };
        let Some(kind) = object.get("kind").and_then(Value::as_str) else {
            return Err(validation("kind 必须是 highlight、underline 或 strikeout"));
        };
        validate_kind(kind)?;
        let color = clean_color(object.get("color"))?;
        let pages = resolve_pages(object)?;
        let quote = clean_text(object.get("quote"), "", "quote", MAX_QUOTE, true)?;
        let prefix = clean_text(object.get("prefix"), "", "prefix", MAX_CONTEXT, false)?;
        let suffix = clean_text(object.get("suffix"), "", "suffix", MAX_CONTEXT, false)?;
        let note = clean_text(object.get("note"), "", "note", MAX_NOTE, true)?;
        let attachment_id = clean_attachment_id_value(object.get("attachmentId"))?;
        let quads_json = encode_pages(&pages)?;

        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, paper_id).await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let id: String = sqlx::query_scalar("SELECT lower(hex(randomblob(16)))")
            .fetch_one(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO pdf_annotations \
             (id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, note, \
              created_at, updated_at, attachment_id, source, status, conversation_id, run_id, \
              tool_call_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'user', 'confirmed', \
              NULL, NULL, NULL)",
        )
        .bind(&id)
        .bind(paper_id)
        .bind(pages[0].page_index)
        .bind(kind)
        .bind(&color)
        .bind(&quads_json)
        .bind(&quote)
        .bind(&prefix)
        .bind(&suffix)
        .bind(&note)
        .bind(&now)
        .bind(&now)
        .bind(&attachment_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(PdfAnnotation {
            id,
            paper_id: paper_id.to_owned(),
            page_index: pages[0].page_index,
            kind: kind.to_owned(),
            color,
            quads: pages[0].quads.clone(),
            pages,
            quote,
            prefix,
            suffix,
            note,
            created_at: now.clone(),
            updated_at: now,
            attachment_id,
            source: "user".to_owned(),
            status: "confirmed".to_owned(),
            conversation_id: None,
            run_id: None,
            tool_call_id: None,
        })
    }

    pub async fn create_agent_annotation(
        &self,
        paper_id: &str,
        input: &AgentAnnotationInput,
    ) -> Result<PdfAnnotation, AnnotationError> {
        validate_kind(&input.kind)?;
        let color = clean_color_text(&input.color)?;
        let pages = resolve_agent_pages(input)?;
        let quote = clean_text_string(&input.quote, "quote", MAX_QUOTE, true)?;
        let note = clean_text_string(&input.note, "note", MAX_NOTE, true)?;
        let attachment_id = clean_optional_id(input.attachment_id.as_deref(), "attachmentId")?;
        let conversation_id =
            clean_optional_id(input.conversation_id.as_deref(), "conversationId")?;
        let run_id = clean_optional_id(input.run_id.as_deref(), "runId")?;
        let tool_call_id = clean_optional_id(input.tool_call_id.as_deref(), "toolCallId")?;
        let quads_json = encode_pages(&pages)?;

        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, paper_id).await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let id: String = sqlx::query_scalar("SELECT lower(hex(randomblob(16)))")
            .fetch_one(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO pdf_annotations \
             (id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, note, \
              created_at, updated_at, attachment_id, source, status, conversation_id, run_id, \
              tool_call_id) VALUES (?, ?, ?, ?, ?, ?, ?, '', '', ?, ?, ?, ?, 'agent', 'pending', \
              ?, ?, ?)",
        )
        .bind(&id)
        .bind(paper_id)
        .bind(pages[0].page_index)
        .bind(&input.kind)
        .bind(&color)
        .bind(&quads_json)
        .bind(&quote)
        .bind(&note)
        .bind(&now)
        .bind(&now)
        .bind(&attachment_id)
        .bind(&conversation_id)
        .bind(&run_id)
        .bind(&tool_call_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(PdfAnnotation {
            id,
            paper_id: paper_id.to_owned(),
            page_index: pages[0].page_index,
            kind: input.kind.clone(),
            color,
            quads: pages[0].quads.clone(),
            pages,
            quote,
            prefix: String::new(),
            suffix: String::new(),
            note,
            created_at: now.clone(),
            updated_at: now,
            attachment_id,
            source: "agent".to_owned(),
            status: "pending".to_owned(),
            conversation_id,
            run_id,
            tool_call_id,
        })
    }

    pub async fn update_annotation(
        &self,
        paper_id: &str,
        annotation_id: &str,
        payload: &Value,
    ) -> Result<PdfAnnotation, AnnotationError> {
        let pool = self.pool();
        let Some(object) = payload.as_object() else {
            return Err(validation("标注内容必须是对象"));
        };
        let mut transaction = pool.begin().await?;
        let row = sqlx::query(
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE id = ? AND paper_id = ?",
        )
        .bind(annotation_id)
        .bind(paper_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Err(AnnotationError::NotFound("标注不存在".to_owned()));
        };
        let mut annotation = AnnotationRow::from_row(&row)?;
        if let Some(note) = object.get("note").filter(|value| !value.is_null()) {
            annotation.note = clean_text(Some(note), "", "note", MAX_NOTE, true)?;
        }
        if let Some(color) = object.get("color").filter(|value| !value.is_null()) {
            annotation.color = clean_color(Some(color))?;
        }
        annotation.updated_at = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE pdf_annotations SET note = ?, color = ?, updated_at = ? WHERE id = ?")
            .bind(&annotation.note)
            .bind(&annotation.color)
            .bind(&annotation.updated_at)
            .bind(&annotation.id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(annotation.public())
    }

    pub async fn set_annotation_status(
        &self,
        paper_id: &str,
        annotation_id: &str,
        status: &str,
    ) -> Result<PdfAnnotation, AnnotationError> {
        let status = clean_status(status)?;
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let row = sqlx::query(
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE id = ? AND paper_id = ?",
        )
        .bind(annotation_id)
        .bind(paper_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Err(AnnotationError::NotFound("标注不存在".to_owned()));
        };
        let mut annotation = AnnotationRow::from_row(&row)?;
        annotation.status = status.to_owned();
        annotation.updated_at = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "UPDATE pdf_annotations SET status = ?, updated_at = ? WHERE id = ? AND paper_id = ?",
        )
        .bind(&annotation.status)
        .bind(&annotation.updated_at)
        .bind(&annotation.id)
        .bind(paper_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(annotation.public())
    }

    pub async fn resolve_agent_annotations(
        &self,
        paper_id: &str,
        action: &str,
        annotation_ids: Option<&[String]>,
        conversation_id: Option<&str>,
    ) -> Result<Vec<PdfAnnotation>, AnnotationError> {
        let target_status = resolve_action_status(action)?;
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        ensure_paper(&mut transaction, paper_id).await?;
        if matches!(annotation_ids, Some(ids) if ids.is_empty()) {
            transaction.commit().await?;
            return Ok(Vec::new());
        }
        let mut builder = QueryBuilder::<Sqlite>::new(
            "SELECT id, paper_id, page_index, kind, color, quads_json, quote, prefix, suffix, \
             note, created_at, updated_at, attachment_id, source, status, conversation_id, \
             run_id, tool_call_id FROM pdf_annotations WHERE paper_id = ",
        );
        builder.push_bind(paper_id);
        builder.push(" AND source = 'agent' AND status = 'pending'");
        if let Some(conversation_id) = conversation_id {
            builder.push(" AND conversation_id = ");
            builder.push_bind(conversation_id);
        }
        builder.push(" ORDER BY page_index ASC, created_at ASC, id ASC");
        let rows = builder.build().fetch_all(&mut *transaction).await?;
        let selected_ids = annotation_ids.map(|ids| {
            ids.iter()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>()
        });
        let now = sqlite_utc_now(&mut transaction).await?;
        let mut resolved = Vec::new();
        for row in rows {
            let mut annotation = AnnotationRow::from_row(&row)?;
            if let Some(ids) = &selected_ids
                && !ids.contains(annotation.id.as_str())
            {
                continue;
            }
            let result = sqlx::query(
                "UPDATE pdf_annotations SET status = ?, updated_at = ? \
                 WHERE id = ? AND paper_id = ? AND source = 'agent' AND status = 'pending'",
            )
            .bind(target_status)
            .bind(&now)
            .bind(&annotation.id)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
            if result.rows_affected() > 0 {
                annotation.status = target_status.to_owned();
                annotation.updated_at = now.clone();
                resolved.push(annotation.public());
            }
        }
        transaction.commit().await?;
        Ok(resolved)
    }

    pub async fn discard_pending_agent_annotations(
        &self,
        conversation_id: &str,
    ) -> Result<u64, AnnotationError> {
        let conversation_id = conversation_id.trim();
        if conversation_id.is_empty() {
            return Ok(0);
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let now = sqlite_utc_now(&mut transaction).await?;
        let result = sqlx::query(
            "UPDATE pdf_annotations SET status = 'discarded', updated_at = ? \
             WHERE source = 'agent' AND status = 'pending' AND conversation_id = ?",
        )
        .bind(&now)
        .bind(conversation_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(result.rows_affected())
    }

    pub async fn delete_annotation(
        &self,
        paper_id: &str,
        annotation_id: &str,
    ) -> Result<String, AnnotationError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let result = sqlx::query("DELETE FROM pdf_annotations WHERE id = ? AND paper_id = ?")
            .bind(annotation_id)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        if result.rows_affected() == 0 {
            return Err(AnnotationError::NotFound("标注不存在".to_owned()));
        }
        transaction.commit().await?;
        Ok(annotation_id.to_owned())
    }
}
