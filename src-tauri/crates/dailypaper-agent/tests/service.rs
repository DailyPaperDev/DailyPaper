mod support;

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use dailypaper_agent::{
    AgentContextSnapshot, AgentError, AgentRunContext, AgentRunRequest, AgentService,
    AgentSnapshotSubmission, AgentStoredMessage, AgentStreamChunk,
};
use dailypaper_storage::{AgentAnnotationInput, AiProviderPatch, AnnotationError};
use serde_json::json;

use support::{
    TestContext, add_attachment, minimal_text_pdf, seeded_paper_with_attachment, test_context,
};

fn user_message(text: &str) -> AgentStoredMessage {
    AgentStoredMessage {
        id: "user-1".to_owned(),
        role: "user".to_owned(),
        parts: vec![json!({"type": "text", "text": text})],
        metadata: None,
        created_at: None,
    }
}

type Emitter = Arc<dyn Fn(AgentStreamChunk) + Send + Sync>;

fn recording_emitter() -> (Arc<Mutex<Vec<AgentStreamChunk>>>, Emitter) {
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&chunks);
    let emit: Arc<dyn Fn(AgentStreamChunk) + Send + Sync> = Arc::new(move |chunk| {
        sink.lock().unwrap().push(chunk);
    });
    (chunks, emit)
}

fn conversation_files(context: &TestContext) -> Vec<PathBuf> {
    let directory = context.agent_root.join("conversations");
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("jsonl"))
        .collect()
}

fn assert_error_category(chunks: &[AgentStreamChunk], expected: &str) {
    assert!(
        chunks.iter().any(|chunk| matches!(
            chunk,
            AgentStreamChunk::Error {
                category: Some(category),
                ..
            } if category == expected
        )),
        "expected error category {expected:?} in {chunks:?}"
    );
}

#[tokio::test]
async fn run_without_configured_provider_emits_error_and_leaves_no_conversation_file() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: None,
        message: Some(user_message("What is this paper about?")),
        messages: Vec::new(),
        reasoning: Default::default(),
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert!(matches!(
        chunks.first(),
        Some(AgentStreamChunk::RunStart { .. })
    ));
    assert_error_category(&chunks, "key");
    assert!(conversation_files(&context).is_empty());
}

#[tokio::test]
async fn run_without_pdf_context_emits_error_and_leaves_no_conversation_file() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: None,
        message: Some(user_message("Hello")),
        messages: Vec::new(),
        reasoning: Default::default(),
        context: AgentRunContext::default(),
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(conversation_files(&context).is_empty());
}

#[tokio::test]
async fn run_with_invalid_snapshot_emits_error_before_creating_conversation() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Test Provider".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.org/v1".to_owned()),
            model: Some("test-model".to_owned()),
            api_key: Some("test-key".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .expect("create provider");
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: None,
        message: Some(user_message("Describe the snapshot")),
        messages: Vec::new(),
        reasoning: Default::default(),
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            snapshot: Some(AgentContextSnapshot {
                page_index: Some(0),
                data: "not-valid-base64!!!".to_owned(),
                media_type: Some("image/png".to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(conversation_files(&context).is_empty());
}

#[tokio::test]
async fn submit_snapshot_validates_input_and_unknown_requests() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let mut submission = AgentSnapshotSubmission {
        request_id: "   ".to_owned(),
        page_index: 0,
        media_type: "image/png".to_owned(),
        data: "AAAA".to_owned(),
        width: None,
        height: None,
        rect: None,
        reason: None,
    };

    assert!(matches!(
        service.submit_snapshot(submission.clone()).await,
        Err(AgentError::Validation(_))
    ));
    submission.request_id = "snapshot-1".to_owned();
    submission.data = "   ".to_owned();
    assert!(matches!(
        service.submit_snapshot(submission.clone()).await,
        Err(AgentError::Validation(_))
    ));
    submission.data = "AAAA".to_owned();
    assert!(matches!(
        service.submit_snapshot(submission).await,
        Err(AgentError::NotFound(_))
    ));
}

#[tokio::test]
async fn cancel_run_validates_blank_ids_and_ignores_unknown_ids() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());

    assert!(matches!(
        service.cancel_run("   "),
        Err(AgentError::Validation(_))
    ));
    service
        .cancel_run("run-missing")
        .expect("unknown run id is ignored");
}

#[tokio::test]
async fn resolve_annotations_delegates_to_storage_and_normalizes_conversation_filter() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let input = AgentAnnotationInput {
        attachment_id: Some("att-1".to_owned()),
        page_index: 0,
        kind: "highlight".to_owned(),
        color: "#FFD84D".to_owned(),
        quads: vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]],
        pages: None,
        quote: "Agent quote".to_owned(),
        note: "Agent note".to_owned(),
        conversation_id: Some("conv-1".to_owned()),
        run_id: Some("run-1".to_owned()),
        tool_call_id: None,
    };
    let first = context
        .storage
        .create_agent_annotation(&paper_id, &input)
        .await
        .expect("first annotation");
    let second = context
        .storage
        .create_agent_annotation(&paper_id, &input)
        .await
        .expect("second annotation");

    let error = service
        .resolve_annotations(&paper_id, "approve", None, None)
        .await
        .expect_err("invalid action");
    assert!(matches!(
        error,
        AgentError::Annotation(AnnotationError::Validation(message))
            if message == "action 必须是 keep 或 discard"
    ));

    let selected = vec![first.id.clone()];
    let resolved = service
        .resolve_annotations(&paper_id, "keep", Some(&selected), Some("conv-1"))
        .await
        .expect("resolve selected");
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].id, first.id);
    assert_eq!(resolved[0].status, "confirmed");

    let resolved = service
        .resolve_annotations(&paper_id, "discard", None, Some("   "))
        .await
        .expect("resolve remaining with blank conversation filter");
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].id, second.id);
    assert_eq!(resolved[0].status, "discarded");
}

#[tokio::test]
async fn run_rejects_a_conversation_from_another_attachment_of_the_same_paper() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    add_attachment(
        &context.storage,
        &context.pdf_dir,
        &paper_id,
        "att-2",
        "bbbbbbbbbbbbbbbbbbbbbbbb.pdf",
        &minimal_text_pdf("Second attachment text"),
    )
    .await;
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let path = conversations_dir.join("conv-shared.jsonl");
    let meta = json!({
        "type": "meta",
        "meta": {
            "conversationId": "conv-shared",
            "paperId": paper_id,
            "attachmentId": "att-1",
            "title": "First attachment",
            "createdAt": "2026-12-20T00:00:00Z",
            "updatedAt": "2026-12-20T00:00:01Z",
            "messageCount": 1
        }
    });
    let message = json!({
        "type": "message",
        "message": {
            "id": "user-1",
            "role": "user",
            "parts": [{"type": "text", "text": "Original question"}],
            "createdAt": "2026-12-20T00:00:01Z"
        }
    });
    let original = format!("{meta}\n{message}\n");
    fs::write(&path, &original).expect("write conversation");

    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: Some("conv-shared".to_owned()),
        message: Some(user_message("Follow-up")),
        messages: Vec::new(),
        reasoning: Default::default(),
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-2".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("另一份 PDF")
    )));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[tokio::test]
async fn resolving_annotations_persists_confirmation_status_to_jsonl_history() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let input = AgentAnnotationInput {
        attachment_id: Some("att-1".to_owned()),
        page_index: 0,
        kind: "highlight".to_owned(),
        color: "#FFD84D".to_owned(),
        quads: vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]],
        pages: None,
        quote: "Agent quote".to_owned(),
        note: "Agent note".to_owned(),
        conversation_id: Some("conv-resolve".to_owned()),
        run_id: Some("run-1".to_owned()),
        tool_call_id: Some("call-highlight".to_owned()),
    };
    let annotation = context
        .storage
        .create_agent_annotation(&paper_id, &input)
        .await
        .expect("annotation");
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let meta = json!({
        "type": "meta",
        "meta": {
            "conversationId": "conv-resolve",
            "paperId": paper_id,
            "attachmentId": "att-1",
            "title": "Highlight discussion",
            "createdAt": "2026-12-20T00:00:00Z",
            "updatedAt": "2026-12-20T00:00:02Z",
            "messageCount": 2
        }
    });
    let user = json!({
        "type": "message",
        "message": {
            "id": "user-1",
            "role": "user",
            "parts": [{"type": "text", "text": "Mark this passage"}],
            "createdAt": "2026-12-20T00:00:01Z"
        }
    });
    let assistant = json!({
        "type": "message",
        "message": {
            "id": "assistant-1",
            "role": "assistant",
            "parts": [
                {"type": "text", "text": "Marked."},
                {
                    "type": "dynamic-tool",
                    "toolName": "highlight_passage",
                    "toolCallId": "call-highlight",
                    "state": "output-available",
                    "output": {
                        "status": "pending",
                        "annotationId": annotation.id,
                        "annotation": {
                            "id": annotation.id,
                            "status": "pending",
                            "quote": annotation.quote
                        }
                    }
                }
            ],
            "createdAt": "2026-12-20T00:00:02Z"
        }
    });
    fs::write(
        conversations_dir.join("conv-resolve.jsonl"),
        format!("{meta}\n{user}\n{assistant}\n"),
    )
    .expect("write conversation");

    let resolved = service
        .resolve_annotations(
            &paper_id,
            "keep",
            Some(std::slice::from_ref(&annotation.id)),
            Some("conv-resolve"),
        )
        .await
        .expect("resolve annotation");
    assert_eq!(resolved[0].status, "confirmed");

    let detail = service
        .get_conversation("conv-resolve")
        .await
        .expect("load conversation");
    let output = detail
        .messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .find(|part| {
            part.get("toolCallId").and_then(serde_json::Value::as_str) == Some("call-highlight")
        })
        .and_then(|part| part.get("output"))
        .expect("tool output");
    assert_eq!(
        output.get("status").and_then(serde_json::Value::as_str),
        Some("confirmed")
    );
    assert_eq!(
        output
            .get("annotation")
            .and_then(|annotation| annotation.get("status"))
            .and_then(serde_json::Value::as_str),
        Some("confirmed"),
    );
}
