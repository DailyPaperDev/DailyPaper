use dailypaper_ai::AgentPromptImage;
use rig::completion::Message;
use serde_json::Value;

use crate::{
    conversation::{AgentConversationDetail, AgentStoredMessage, message_text},
    pdf_context::IndexedPdf,
    protocol::AgentRunContext,
    util::truncate_chars,
};

fn context_value(value: Option<&Value>, limit: usize) -> String {
    value
        .filter(|item| !item.is_null())
        .map(|item| truncate_chars(&item.to_string(), limit))
        .unwrap_or_default()
}

fn selection_summary(context: &AgentRunContext) -> String {
    let Some(selection) = context.selection.as_ref() else {
        return String::new();
    };
    let mut lines = Vec::new();
    if let Some(quote) = selection.get("quote").and_then(Value::as_str) {
        let quote = quote.trim();
        if !quote.is_empty() {
            lines.push(format!("Selected text: {}", truncate_chars(quote, 2000)));
        }
    }
    if let Some(page) = selection.get("pageIndex").and_then(Value::as_u64) {
        lines.push(format!("Selection page: {}", page + 1));
    }
    if let Some(rect) = selection.get("rect").filter(|value| !value.is_null()) {
        lines.push(format!(
            "Selection rect: {}",
            truncate_chars(&rect.to_string(), 500)
        ));
    }
    lines.join("\n")
}

pub fn build_system_prompt(
    active: &IndexedPdf,
    context: &AgentRunContext,
    reference_count: usize,
) -> String {
    let current_page = context
        .page_index
        .filter(|page| *page < active.page_count())
        .map(|page| format!("{} / {}", page + 1, active.page_count()))
        .unwrap_or_else(|| format!("未知（共 {} 页）", active.page_count()));
    let title = active.display_title();
    let doi = active.doi.as_deref().unwrap_or("未知");
    let library_state = if active.in_library {
        "在 Library 中"
    } else {
        "不在 Library 中"
    };
    format!(
        "You are the embedded paper-reading agent inside DailyPaper's PDF viewer. \
You answer questions about the currently open paper by using the pre-parsed PDF index and tools instead of guessing.\n\n\
Current document:\n\
- Title: {title}\n\
- DOI: {doi}\n\
- Paper ID: {paper_id}\n\
- Attachment ID: {attachment_id}\n\
- Pages: {page_count}\n\
- Library status: {library_state}\n\
- Current page: {current_page}\n\
- Available bibliography references: {reference_count}\n\n\
Rules:\n\
1. Ground every factual claim about the paper in tool output. Cite pages as [p. N] using 1-based page numbers.\n\
2. Coordinates are page-v1: origin at the visible page's top-left, x right, y down, measured in PDF points. Never invent coordinates.\n\
3. Use read_page to inspect a page, search_paper to find passages across the paper, locate_region for a visual region, and get_figure for figures/tables. If an indexed figure image is unavailable or visual details matter, call request_snapshot so the frontend renders the exact current page or crop for you.\n\
4. When the user asks you to highlight or mark key points, call highlight_passage with the exact quote from the page (or an elementId from the index). Agent highlights are created as pending and the user will confirm or discard them; mention this briefly.\n\
5. To navigate the PDF, call focus_pdf with a 0-based pageIndex and optional rect/zoom.\n\
6. For cited methods or follow-up questions, call get_references, then lookup_reference or open_cited_paper. open_cited_paper may fetch and cache an isolated copy of the cited PDF; it does not add the paper to Library.\n\
7. Do not dump raw base64 or oversized tool payloads. Answer in the user's language, clearly and concisely.\n\
8. If a tool fails, explain the limitation and suggest a concrete next step instead of fabricating content.",
        paper_id = active.paper_id.as_deref().unwrap_or("无"),
        attachment_id = active.attachment_id.as_deref().unwrap_or("无"),
        page_count = active.page_count(),
    )
}

pub fn build_user_prompt(
    question: &str,
    context: &AgentRunContext,
    active: &IndexedPdf,
    images: &[AgentPromptImage],
) -> String {
    let mut sections = Vec::new();
    let mut context_lines = Vec::new();
    if let Some(page) = context.page_index {
        context_lines.push(format!(
            "Current page: {} (0-based pageIndex = {}, total {} pages)",
            page + 1,
            page,
            active.page_count()
        ));
    }
    if let Some(page_size) = context.page_size {
        context_lines.push(format!(
            "Current page size: {:.2} x {:.2} pt",
            page_size.width, page_size.height
        ));
    }
    if let Some(rotation) = context.rotation {
        context_lines.push(format!("Page rotation: {rotation} degrees"));
    }
    if let Some(viewport) = context.viewport {
        context_lines.push(format!(
            "Visible viewport: x={:.2}, y={:.2}, width={:.2}, height={:.2}",
            viewport.x, viewport.y, viewport.width, viewport.height
        ));
    }
    let selection = selection_summary(context);
    if !selection.is_empty() {
        context_lines.push(selection);
    }
    if let Some(focus) = context.focus.as_ref().filter(|value| !value.is_null()) {
        context_lines.push(format!(
            "Focused element: {}",
            context_value(Some(focus), 1500)
        ));
    }
    if context.snapshot.is_some() || !images.is_empty() {
        context_lines
            .push("A frontend-rendered PDF snapshot is attached as image input.".to_owned());
    }
    if !context_lines.is_empty() {
        sections.push(format!(
            "[Current PDF context]\n{}",
            context_lines.join("\n")
        ));
    }
    sections.push(format!("[User question]\n{}", question.trim()));
    sections.join("\n\n")
}

fn assistant_text(message: &AgentStoredMessage) -> String {
    let mut chunks = Vec::new();
    for part in &message.parts {
        if part.get("type").and_then(Value::as_str) == Some("text")
            && let Some(text) = part.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            chunks.push(text.trim().to_owned());
        }
    }
    chunks.join("\n\n")
}

pub fn history_messages(
    detail: &AgentConversationDetail,
    exclude_message_id: Option<&str>,
) -> Vec<Message> {
    let compaction = detail.compactions.last();
    let start = compaction
        .map(|item| item.up_to_index.min(detail.messages.len()))
        .unwrap_or(0);
    let mut history = Vec::new();
    if let Some(compaction) = compaction {
        history.push(Message::user(format!(
            "[Summary of earlier conversation; original turns remain stored in history]\n{}",
            compaction.summary
        )));
    }
    for message in detail.messages.iter().skip(start) {
        if exclude_message_id.is_some_and(|id| id == message.id) {
            continue;
        }
        match message.role.as_str() {
            "user" => {
                let text = message_text(message, false, false);
                if !text.trim().is_empty() {
                    history.push(Message::user(text));
                }
            }
            "assistant" => {
                let text = assistant_text(message);
                if !text.trim().is_empty() {
                    history.push(Message::assistant(text));
                }
            }
            _ => {}
        }
    }
    if history.len() > 40 {
        history = history.split_off(history.len() - 40);
    }
    history
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_prompt_contains_document_boundaries() {
        let index = dailypaper_pdf::PdfIndexManifest {
            schema_version: 1,
            parser: "pdf_oxide".to_owned(),
            parser_version: "test".to_owned(),
            config_hash: "test".to_owned(),
            source_id: "paper-1".to_owned(),
            pdf_sha1: "a".repeat(40),
            page_count: 8,
            width: 612.0,
            height: 792.0,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
        };
        let active = IndexedPdf {
            source_id: "paper-1".to_owned(),
            pdf_sha1: "a".repeat(40),
            manifest: index,
            index_store: dailypaper_pdf::PdfIndexStore::new(std::path::PathBuf::from("/tmp/index")),
            paper_id: Some("paper-1".to_owned()),
            attachment_id: None,
            title: Some("Example Paper".to_owned()),
            doi: Some("10.1000/test".to_owned()),
            in_library: true,
            cached: true,
        };
        let prompt = build_system_prompt(&active, &AgentRunContext::default(), 3);
        assert!(prompt.contains("Example Paper"));
        assert!(prompt.contains("10.1000/test"));
        assert!(prompt.contains("get_figure"));
    }
}
