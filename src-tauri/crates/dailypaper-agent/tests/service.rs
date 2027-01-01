mod support;

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use dailypaper_agent::{
    AgentContextSnapshot, AgentConversationDetail, AgentError, AgentRunContext, AgentRunRequest,
    AgentService, AgentSnapshotSubmission, AgentStoredMessage, AgentStreamChunk,
};
use dailypaper_storage::{
    AgentAnnotationInput, AgentMemoryInput, AgentMemoryKind, AgentMemoryScope,
    AgentMemorySourceInput, AgentMemorySourceKind, AgentMemoryStatus, AiProviderModelSpec,
    AiProviderPatch, AnnotationError,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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

fn highlight_input(conversation_id: &str, quote: &str) -> AgentAnnotationInput {
    AgentAnnotationInput {
        attachment_id: Some("att-1".to_owned()),
        page_index: 0,
        kind: "highlight".to_owned(),
        color: "#FFD84D".to_owned(),
        quads: vec![vec![1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]],
        pages: None,
        quote: quote.to_owned(),
        note: "Agent note".to_owned(),
        conversation_id: Some(conversation_id.to_owned()),
        run_id: Some("run-1".to_owned()),
        tool_call_id: None,
    }
}

fn write_highlight_conversation(
    context: &TestContext,
    conversation_id: &str,
    paper_id: &str,
    tool_parts: Vec<Value>,
) {
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let meta = json!({
        "type": "meta",
        "meta": {
            "conversationId": conversation_id,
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
    let mut parts = vec![json!({"type": "text", "text": "Marked."})];
    parts.extend(tool_parts);
    let assistant = json!({
        "type": "message",
        "message": {
            "id": "assistant-1",
            "role": "assistant",
            "parts": parts,
            "createdAt": "2026-12-20T00:00:02Z"
        }
    });
    fs::write(
        conversations_dir.join(format!("{conversation_id}.jsonl")),
        format!("{meta}\n{user}\n{assistant}\n"),
    )
    .expect("write conversation");
}

fn tool_output_for(detail: &AgentConversationDetail, tool_call_id: &str) -> Value {
    detail
        .messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .find(|part| part.get("toolCallId").and_then(Value::as_str) == Some(tool_call_id))
        .and_then(|part| part.get("output"))
        .cloned()
        .expect("tool output")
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
        provider_id: None,
        model: None,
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
async fn run_compacts_existing_history_once_before_starting_the_turn() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Small Window".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("http://127.0.0.1:1/v1".to_owned()),
            model: Some("small-model".to_owned()),
            models: None,
            model_specs: Some(vec![AiProviderModelSpec {
                id: "small-model".to_owned(),
                context_window: Some(2_048),
                max_output_tokens: Some(512),
            }]),
            api_key: Some("test-key".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .expect("create provider");

    let conversation_id = "conv-compact-pre";
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let meta = json!({
        "type": "meta",
        "meta": {
            "conversationId": conversation_id,
            "paperId": paper_id,
            "attachmentId": "att-1",
            "title": "Long conversation",
            "createdAt": "2026-12-20T00:00:00Z",
            "updatedAt": "2026-12-20T00:00:20Z",
            "messageCount": 20
        }
    });
    let mut lines = vec![meta.to_string()];
    for index in 0..20 {
        let role = if index % 2 == 0 { "user" } else { "assistant" };
        let message = json!({
            "type": "message",
            "message": {
                "id": format!("m{index}"),
                "role": role,
                "parts": [{
                    "type": "text",
                    "text": format!("message {index} {}", "detail ".repeat(200))
                }],
                "createdAt": format!("2026-12-20T00:00:{:02}Z", index + 1)
            }
        });
        lines.push(message.to_string());
    }
    fs::write(
        conversations_dir.join(format!("{conversation_id}.jsonl")),
        format!("{}\n", lines.join("\n")),
    )
    .expect("write conversation");

    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: Some(conversation_id.to_owned()),
        message: Some(user_message("Continue the discussion")),
        messages: Vec::new(),
        reasoning: Default::default(),
        provider_id: None,
        model: None,
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            page_index: Some(0),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let detail = service
        .get_conversation(conversation_id)
        .await
        .expect("load conversation");
    assert_eq!(detail.compactions.len(), 1);
    let compaction = &detail.compactions[0];
    assert_eq!(compaction.up_to_index, 20);
    assert!(compaction.summary.contains("message 0"));
    assert!(compaction.summary.contains("message 19"));

    let chunks = chunks.lock().unwrap();
    assert!(matches!(
        chunks.first(),
        Some(AgentStreamChunk::RunStart { .. })
    ));
    let start_index = chunks
        .iter()
        .position(|chunk| matches!(chunk, AgentStreamChunk::CompactionStart { .. }))
        .expect("compaction start event");
    let end_index = chunks
        .iter()
        .position(|chunk| matches!(chunk, AgentStreamChunk::CompactionEnd { .. }))
        .expect("compaction end event");
    assert_eq!(end_index, start_index + 1);
    assert_eq!(
        chunks
            .iter()
            .filter(|chunk| matches!(
                chunk,
                AgentStreamChunk::CompactionStart { .. } | AgentStreamChunk::CompactionEnd { .. }
            ))
            .count(),
        2
    );
    match &chunks[start_index] {
        AgentStreamChunk::CompactionStart {
            conversation_id,
            mode,
            up_to_index,
            token_before,
        } => {
            assert_eq!(conversation_id, "conv-compact-pre");
            assert_eq!(mode, "auto");
            assert_eq!(*up_to_index, Some(compaction.up_to_index));
            assert_eq!(*token_before, compaction.token_before);
        }
        other => panic!("expected compaction start, got {other:?}"),
    }
    match &chunks[end_index] {
        AgentStreamChunk::CompactionEnd {
            conversation_id,
            compaction: ended,
        } => {
            assert_eq!(conversation_id, "conv-compact-pre");
            assert_eq!(ended, compaction);
        }
        other => panic!("expected compaction end, got {other:?}"),
    }
    assert!(
        chunks.iter().any(|chunk| matches!(
            chunk,
            AgentStreamChunk::Finish {
                finish_reason: Some(reason),
                ..
            } if reason != "cancelled"
        )) || chunks
            .iter()
            .any(|chunk| matches!(chunk, AgentStreamChunk::Error { .. }))
    );
}

#[tokio::test]
async fn run_rejects_unknown_provider_id_before_creating_conversation() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Default Provider".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.org/v1".to_owned()),
            model: Some("default-model".to_owned()),
            models: None,
            model_specs: None,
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
        message: Some(user_message("Use the selected provider")),
        messages: Vec::new(),
        reasoning: Default::default(),
        provider_id: Some("prov-missing".to_owned()),
        model: None,
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("AI Provider")
    )));
    assert!(conversation_files(&context).is_empty());
}

#[tokio::test]
async fn run_validates_model_against_selected_non_default_provider() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Default Provider".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://default.example.org/v1".to_owned()),
            model: Some("default-model".to_owned()),
            models: None,
            model_specs: None,
            api_key: Some("default-key".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .expect("create default provider");
    let selected = context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Selected Provider".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://selected.example.org/v1".to_owned()),
            model: Some("selected-model".to_owned()),
            models: Some(vec!["selected-alt".to_owned()]),
            model_specs: None,
            api_key: Some("selected-key".to_owned()),
            is_default: Some(false),
            clear_api_key: None,
        })
        .await
        .expect("create selected provider");
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();
    let request = AgentRunRequest {
        conversation_id: None,
        message: Some(user_message("Use the selected provider model")),
        messages: Vec::new(),
        reasoning: Default::default(),
        provider_id: Some(selected.id),
        model: Some("default-model".to_owned()),
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("模型")
    )));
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
        provider_id: None,
        model: None,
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
            models: None,
            model_specs: None,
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
        provider_id: None,
        model: None,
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
async fn run_allows_continuing_a_conversation_from_another_attachment_of_the_same_paper() {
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
        provider_id: None,
        model: None,
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-2".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("API Key")
    )));
    assert!(!chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("另一份 PDF")
    )));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[tokio::test]
async fn run_rejects_a_conversation_from_another_paper() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let path = conversations_dir.join("conv-foreign.jsonl");
    let meta = json!({
        "type": "meta",
        "meta": {
            "conversationId": "conv-foreign",
            "paperId": "paper-other",
            "attachmentId": "att-1",
            "title": "Other paper",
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
        conversation_id: Some("conv-foreign".to_owned()),
        message: Some(user_message("Follow-up")),
        messages: Vec::new(),
        reasoning: Default::default(),
        provider_id: None,
        model: None,
        context: AgentRunContext {
            paper_id: Some(paper_id),
            attachment_id: Some("att-1".to_owned()),
            ..Default::default()
        },
    };

    service.run(request, emit).await.expect("run returns Ok");
    let chunks = chunks.lock().unwrap();
    assert_error_category(&chunks, "input");
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::Error { error_text, .. } if error_text.contains("另一篇论文")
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

#[tokio::test]
async fn resolving_annotation_missing_from_storage_still_persists_jsonl_history() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    write_highlight_conversation(
        &context,
        "conv-stale",
        &paper_id,
        vec![json!({
            "type": "dynamic-tool",
            "toolName": "highlight_passage",
            "toolCallId": "call-stale",
            "state": "output-available",
            "output": {
                "status": "pending",
                "annotationId": "missing-annotation",
                "annotation": {
                    "id": "missing-annotation",
                    "status": "pending",
                    "quote": "Agent quote"
                }
            }
        })],
    );

    let ids = vec!["missing-annotation".to_owned()];
    let resolved = service
        .resolve_annotations(&paper_id, "discard", Some(&ids), Some("conv-stale"))
        .await
        .expect("resolve annotation");
    assert!(resolved.is_empty());

    let detail = service
        .get_conversation("conv-stale")
        .await
        .expect("load conversation");
    let output = tool_output_for(&detail, "call-stale");
    assert_eq!(
        output.get("status").and_then(Value::as_str),
        Some("discarded")
    );
    assert_eq!(
        output.pointer("/annotation/status").and_then(Value::as_str),
        Some("discarded")
    );
}

#[tokio::test]
async fn resolving_annotation_with_only_annotation_id_updates_jsonl_history() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let annotation = context
        .storage
        .create_agent_annotation(&paper_id, &highlight_input("conv-id-only", "Agent quote"))
        .await
        .expect("annotation");
    write_highlight_conversation(
        &context,
        "conv-id-only",
        &paper_id,
        vec![json!({
            "type": "dynamic-tool",
            "toolName": "highlight_passage",
            "toolCallId": "call-id-only",
            "state": "output-available",
            "output": {
                "status": "pending",
                "annotationId": annotation.id
            }
        })],
    );

    let ids = vec![annotation.id.clone()];
    let resolved = service
        .resolve_annotations(&paper_id, "keep", Some(&ids), Some("conv-id-only"))
        .await
        .expect("resolve annotation");
    assert_eq!(resolved[0].status, "confirmed");

    let detail = service
        .get_conversation("conv-id-only")
        .await
        .expect("load conversation");
    let output = tool_output_for(&detail, "call-id-only");
    assert_eq!(
        output.get("status").and_then(Value::as_str),
        Some("confirmed")
    );
}

#[tokio::test]
async fn concurrent_annotation_resolutions_preserve_all_jsonl_updates() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let first = context
        .storage
        .create_agent_annotation(
            &paper_id,
            &highlight_input("conv-concurrent", "First quote"),
        )
        .await
        .expect("first annotation");
    let second = context
        .storage
        .create_agent_annotation(
            &paper_id,
            &highlight_input("conv-concurrent", "Second quote"),
        )
        .await
        .expect("second annotation");
    write_highlight_conversation(
        &context,
        "conv-concurrent",
        &paper_id,
        vec![
            json!({
                "type": "dynamic-tool",
                "toolName": "highlight_passage",
                "toolCallId": "call-first",
                "state": "output-available",
                "output": {
                    "status": "pending",
                    "annotationId": first.id,
                    "annotation": {"id": first.id, "status": "pending"}
                }
            }),
            json!({
                "type": "dynamic-tool",
                "toolName": "highlight_passage",
                "toolCallId": "call-second",
                "state": "output-available",
                "output": {
                    "status": "pending",
                    "annotationId": second.id,
                    "annotation": {"id": second.id, "status": "pending"}
                }
            }),
        ],
    );

    let first_ids = vec![first.id.clone()];
    let second_ids = vec![second.id.clone()];
    let (first_result, second_result) = tokio::join!(
        service.resolve_annotations(&paper_id, "keep", Some(&first_ids), Some("conv-concurrent")),
        service.resolve_annotations(
            &paper_id,
            "discard",
            Some(&second_ids),
            Some("conv-concurrent")
        ),
    );
    assert_eq!(first_result.expect("first resolve")[0].status, "confirmed");
    assert_eq!(
        second_result.expect("second resolve")[0].status,
        "discarded"
    );

    let detail = service
        .get_conversation("conv-concurrent")
        .await
        .expect("load conversation");
    assert_eq!(
        tool_output_for(&detail, "call-first")
            .get("status")
            .and_then(Value::as_str),
        Some("confirmed")
    );
    assert_eq!(
        tool_output_for(&detail, "call-second")
            .get("status")
            .and_then(Value::as_str),
        Some("discarded")
    );
}

#[tokio::test]
async fn loading_conversation_reconciles_db_annotation_status_into_jsonl() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let annotation = context
        .storage
        .create_agent_annotation(&paper_id, &highlight_input("conv-reconcile", "Agent quote"))
        .await
        .expect("annotation");
    write_highlight_conversation(
        &context,
        "conv-reconcile",
        &paper_id,
        vec![json!({
            "type": "dynamic-tool",
            "toolName": "highlight_passage",
            "toolCallId": "call-reconcile",
            "state": "output-available",
            "output": {
                "status": "pending",
                "annotationId": annotation.id,
                "annotation": {"id": annotation.id, "status": "pending"}
            }
        })],
    );
    let ids = vec![annotation.id.clone()];
    context
        .storage
        .resolve_agent_annotations(&paper_id, "keep", Some(&ids), Some("conv-reconcile"))
        .await
        .expect("resolve directly in storage");

    let first_load = service
        .get_conversation("conv-reconcile")
        .await
        .expect("load conversation");
    assert_eq!(
        tool_output_for(&first_load, "call-reconcile")
            .get("status")
            .and_then(Value::as_str),
        Some("confirmed")
    );
    let second_load = service
        .get_conversation("conv-reconcile")
        .await
        .expect("reload conversation");
    assert_eq!(
        tool_output_for(&second_load, "call-reconcile")
            .get("status")
            .and_then(Value::as_str),
        Some("confirmed")
    );
}

fn provider_sse_response() -> &'static str {
    concat!(
        r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{"role":"assistant","content":"Grounded answer from the paper."},"finish_reason":null}]}"#,
        "\n\n",
        r#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","model":"test-model","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":120,"completion_tokens":12,"total_tokens":132}}"#,
        "\n\n",
        "data: [DONE]\n\n",
    )
}

fn provider_sse_response_with_content(content: &str) -> String {
    let first = json!({
        "id": "chatcmpl-inline",
        "object": "chat.completion.chunk",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "delta": {"role": "assistant", "content": content},
            "finish_reason": null
        }]
    });
    let finish = json!({
        "id": "chatcmpl-inline",
        "object": "chat.completion.chunk",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "delta": {},
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 120, "completion_tokens": 40, "total_tokens": 160}
    });
    format!("data: {first}\n\ndata: {finish}\n\ndata: [DONE]\n\n")
}

async fn read_mock_request_body(stream: &mut tokio::net::TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let count = stream.read(&mut chunk).await.ok()?;
        if count == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..count]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
    };
    let headers = String::from_utf8_lossy(&buffer[..header_end]);
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < content_length {
        let count = stream.read(&mut chunk).await.ok()?;
        if count == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..count]);
    }
    body.truncate(content_length);
    Some(String::from_utf8_lossy(&body).into_owned())
}

struct MockStreamingProvider {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl MockStreamingProvider {
    async fn start() -> Self {
        Self::start_with_body(provider_sse_response().to_owned()).await
    }

    async fn start_with_body(body: String) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&requests);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let request = read_mock_request_body(&mut stream)
                    .await
                    .unwrap_or_default();
                captured.lock().expect("request log").push(request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        Self {
            base_url: format!("http://{address}/v1"),
            requests,
            handle,
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("request log").clone()
    }
}

impl Drop for MockStreamingProvider {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct MockRunAndMaintenanceProvider {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    maintenance_started: tokio::sync::mpsc::UnboundedReceiver<()>,
    release_maintenance: Arc<tokio::sync::Notify>,
    handle: tokio::task::JoinHandle<()>,
}

impl MockRunAndMaintenanceProvider {
    async fn start(maintenance_content: Value) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&requests);
        let (started_tx, maintenance_started) = tokio::sync::mpsc::unbounded_channel();
        let release_maintenance = Arc::new(tokio::sync::Notify::new());
        let release_server = Arc::clone(&release_maintenance);
        let sse = provider_sse_response().to_owned();
        let maintenance_body = json!({
            "id": "chatcmpl-maintenance",
            "object": "chat.completion",
            "created": 1,
            "model": "test-model",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": maintenance_content.to_string()},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 20, "completion_tokens": 10, "total_tokens": 30}
        })
        .to_string();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let request = read_mock_request_body(&mut stream)
                    .await
                    .unwrap_or_default();
                captured
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .push(request.clone());
                let parsed = serde_json::from_str::<Value>(&request).ok();
                let is_agent_run = parsed
                    .as_ref()
                    .is_some_and(|body| body.get("tools").is_some())
                    || parsed
                        .as_ref()
                        .and_then(|body| body.get("stream").and_then(Value::as_bool))
                        .unwrap_or(false);
                let (content_type, body) = if is_agent_run {
                    ("text/event-stream", sse.clone())
                } else {
                    let _ = started_tx.send(());
                    release_server.notified().await;
                    ("application/json", maintenance_body.clone())
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        Self {
            base_url: format!("http://{address}/v1"),
            requests,
            maintenance_started,
            release_maintenance,
            handle,
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl Drop for MockRunAndMaintenanceProvider {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn configure_streaming_provider(context: &TestContext, base_url: &str) {
    context
        .storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Mock Streaming".to_owned()),
            provider_type: Some("openai-completions".to_owned()),
            base_url: Some(base_url.to_owned()),
            model: Some("test-model".to_owned()),
            models: None,
            model_specs: Some(vec![AiProviderModelSpec {
                id: "test-model".to_owned(),
                context_window: Some(16_384),
                max_output_tokens: Some(1_024),
            }]),
            api_key: Some("test-key".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .expect("create mock provider");
}

async fn seed_recall_memory(context: &TestContext, paper_id: &str) -> String {
    context
        .storage
        .agent_upsert_memory(&AgentMemoryInput {
            scope: AgentMemoryScope::Paper,
            scope_id: paper_id.to_owned(),
            kind: AgentMemoryKind::Fact,
            text: "The kinase inhibitor reduced phosphorylation in the zebrafish model.".to_owned(),
            importance: 0.9,
            confidence: 0.9,
            status: AgentMemoryStatus::Active,
            metadata: json!({}),
            sources: vec![AgentMemorySourceInput {
                kind: AgentMemorySourceKind::PaperPage,
                paper_id: Some(paper_id.to_owned()),
                conversation_id: None,
                run_id: None,
                message_id: None,
                attachment_id: Some("att-1".to_owned()),
                source_id: None,
                page_index: Some(0),
                section: None,
                locator: None,
                quote: Some("Agent attachment text".to_owned()),
                url: None,
            }],
            entities: Vec::new(),
            conflicts_with: Vec::new(),
            superseded_by: None,
        })
        .await
        .expect("seed paper memory")
        .id
}

fn tool_names_from_request(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).expect("request JSON");
    value
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| {
                    tool.pointer("/function/name")
                        .or_else(|| tool.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn conversation_jsonl(context: &TestContext, conversation_id: &str) -> String {
    let directory = context.agent_root.join("conversations");
    let mut paths = fs::read_dir(&directory)
        .expect("conversations dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(conversation_id))
        })
        .collect::<Vec<_>>();
    paths.sort();
    let mut content = String::new();
    for path in paths {
        let bytes = fs::read(&path).expect("read conversation file");
        let decoded = if path.extension().and_then(|value| value.to_str()) == Some("zst") {
            zstd::stream::decode_all(bytes.as_slice()).expect("decompress conversation")
        } else {
            bytes
        };
        content.push_str(&String::from_utf8_lossy(&decoded));
    }
    content
}

fn memory_recall_events(content: &str) -> Vec<Value> {
    content
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line.get("event").and_then(Value::as_str) == Some("memory/recalled"))
        .collect()
}

#[tokio::test]
async fn run_recalls_paper_memory_and_persists_context_metadata_and_event() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let memory_id = seed_recall_memory(&context, &paper_id).await;
    let server = MockStreamingProvider::start().await;
    configure_streaming_provider(&context, &server.base_url).await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();

    service
        .run(
            AgentRunRequest {
                conversation_id: None,
                message: Some(user_message(
                    "Explain what the kinase inhibitor does in the zebrafish model",
                )),
                messages: Vec::new(),
                reasoning: Default::default(),
                provider_id: None,
                model: None,
                context: AgentRunContext {
                    paper_id: Some(paper_id.clone()),
                    attachment_id: Some("att-1".to_owned()),
                    page_index: Some(0),
                    ..Default::default()
                },
            },
            emit,
        )
        .await
        .expect("run returns Ok");

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("Long-term memory recall"));
    assert!(requests[0].contains(&memory_id));
    assert!(requests[0].contains("The kinase inhibitor reduced phosphorylation"));
    let tool_names = tool_names_from_request(&requests[0]);
    for expected in ["search_memory", "read_memory", "remember", "search_history"] {
        assert!(
            tool_names.iter().any(|name| name == expected),
            "missing {expected}"
        );
    }

    let chunks = chunks.lock().unwrap().clone();
    let conversation_id = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::RunStart {
                conversation_id, ..
            } => Some(conversation_id.clone()),
            _ => None,
        })
        .expect("run-start conversation id");
    assert!(
        chunks.iter().any(|chunk| matches!(
            chunk,
            AgentStreamChunk::ContextStatus { status }
                if status.memory_enabled == Some(true)
                    && status.memory_count == 1
                    && status.used_memory_ids.contains(&memory_id)
        )),
        "expected context-status with recalled memory: {chunks:?}"
    );
    let detail = service
        .get_conversation(&conversation_id)
        .await
        .expect("load conversation");
    let metadata = detail
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant")
        .and_then(|message| message.metadata.as_ref())
        .expect("assistant metadata");
    assert!(
        metadata["usedMemoryIds"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(memory_id.as_str())))
    );
    assert!(metadata["usedMemories"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|item| item["id"].as_str() == Some(memory_id.as_str()))
    }));
    assert!(
        metadata["context"]["estimatedInputTokens"]
            .as_u64()
            .is_some_and(|value| value > 0)
    );
    assert!(
        metadata["context"]["usedMemoryIds"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(memory_id.as_str())))
    );

    let stored = context
        .storage
        .agent_get_memory(&memory_id)
        .await
        .expect("load memory")
        .expect("memory exists");
    assert!(stored.last_recalled_at.is_some());
    let events = memory_recall_events(&conversation_jsonl(&context, &conversation_id));
    assert_eq!(events.len(), 1);
    assert!(
        events[0]["payload"]["memoryIds"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(memory_id.as_str())))
    );
}

#[tokio::test]
async fn run_skips_memory_recall_tools_and_events_when_memory_is_disabled() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let memory_id = seed_recall_memory(&context, &paper_id).await;
    let mut updates = serde_json::Map::new();
    updates.insert("agentMemory".to_owned(), json!(false));
    context
        .storage
        .update_ai_features(&updates)
        .await
        .expect("disable memory");
    let server = MockStreamingProvider::start().await;
    configure_streaming_provider(&context, &server.base_url).await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let (chunks, emit) = recording_emitter();

    service
        .run(
            AgentRunRequest {
                conversation_id: None,
                message: Some(user_message(
                    "Explain what the kinase inhibitor does in the zebrafish model",
                )),
                messages: Vec::new(),
                reasoning: Default::default(),
                provider_id: None,
                model: None,
                context: AgentRunContext {
                    paper_id: Some(paper_id),
                    attachment_id: Some("att-1".to_owned()),
                    page_index: Some(0),
                    ..Default::default()
                },
            },
            emit,
        )
        .await
        .expect("run returns Ok");

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].contains("Long-term memory recall"));
    assert!(!requests[0].contains(&memory_id));
    let tool_names = tool_names_from_request(&requests[0]);
    assert!(tool_names.iter().any(|name| name == "read_page"));
    for hidden in ["search_memory", "read_memory", "remember", "search_history"] {
        assert!(
            !tool_names.iter().any(|name| name == hidden),
            "memory-off request exposed {hidden}"
        );
    }

    let chunks = chunks.lock().unwrap().clone();
    let conversation_id = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::RunStart {
                conversation_id, ..
            } => Some(conversation_id.clone()),
            _ => None,
        })
        .expect("run-start conversation id");
    assert!(
        !chunks
            .iter()
            .any(|chunk| matches!(chunk, AgentStreamChunk::Error { .. }))
    );
    assert!(chunks.iter().any(|chunk| matches!(
        chunk,
        AgentStreamChunk::ContextStatus { status }
            if status.memory_enabled == Some(false)
                && status.memory_count == 0
                && status.used_memory_ids.is_empty()
    )));
    let detail = service
        .get_conversation(&conversation_id)
        .await
        .expect("load conversation");
    let metadata = detail
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant")
        .and_then(|message| message.metadata.as_ref())
        .expect("assistant metadata");
    assert_eq!(metadata["usedMemoryIds"], json!([]));
    assert_eq!(metadata["usedMemories"], json!([]));
    let stored = context
        .storage
        .agent_get_memory(&memory_id)
        .await
        .expect("load memory")
        .expect("memory exists");
    assert!(stored.last_recalled_at.is_none());
    assert!(memory_recall_events(&conversation_jsonl(&context, &conversation_id)).is_empty());
}

#[tokio::test]
async fn run_with_post_turn_emits_background_ready_event_after_persisting_questions() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let mut updates = serde_json::Map::new();
    updates.insert("agentFollowUps".to_owned(), json!(true));
    updates.insert("agentMemory".to_owned(), json!(false));
    context
        .storage
        .update_ai_features(&updates)
        .await
        .expect("enable follow-ups");
    let server = MockRunAndMaintenanceProvider::start(json!({
        "questions": ["Question one?", "Question two?", "Question three?", "Question four?"]
    }))
    .await;
    configure_streaming_provider(&context, &server.base_url).await;
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let service = Arc::new(
        AgentService::new(context.storage.clone(), context.pdf.clone()).with_post_turn_listener(
            Arc::new(move |event| {
                let _ = event_tx.send(event);
            }),
        ),
    );
    let (chunks, emit) = recording_emitter();
    service
        .run_with_post_turn(
            AgentRunRequest {
                conversation_id: None,
                message: Some(user_message("Summarize the result.")),
                messages: Vec::new(),
                reasoning: Default::default(),
                provider_id: None,
                model: None,
                context: AgentRunContext {
                    paper_id: Some(paper_id),
                    attachment_id: Some("att-1".to_owned()),
                    language: Some("zh-CN".to_owned()),
                    page_index: Some(0),
                    ..Default::default()
                },
            },
            emit,
        )
        .await
        .expect("run returns Ok");

    let chunks = chunks
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let conversation_id = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::RunStart {
                conversation_id, ..
            } => Some(conversation_id.clone()),
            _ => None,
        })
        .expect("run-start conversation id");
    let message_id = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::Finish { message_id, .. } => message_id.clone(),
            _ => None,
        })
        .expect("finish message id");

    let mut server = server;
    tokio::time::timeout(Duration::from_secs(5), server.maintenance_started.recv())
        .await
        .expect("maintenance request timeout")
        .expect("maintenance request started");
    assert!(
        event_rx.try_recv().is_err(),
        "main run must return before the background maintenance finishes"
    );

    server.release_maintenance.notify_one();
    let event = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("ready event timeout")
        .expect("ready event received");
    assert_eq!(event.conversation_id, conversation_id);
    assert_eq!(event.message_id, message_id);
    assert_eq!(
        event.questions,
        vec!["Question one?", "Question two?", "Question three?"]
    );

    let detail = service
        .get_conversation(&conversation_id)
        .await
        .expect("load conversation");
    let metadata = detail
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant")
        .and_then(|message| message.metadata.as_ref())
        .expect("assistant metadata");
    assert_eq!(
        metadata["followUpQuestions"],
        json!(["Question one?", "Question two?", "Question three?"])
    );
    assert_eq!(
        metadata["postTurnMaintenance"]["questionsDone"],
        json!(true)
    );

    let requests = server.requests();
    assert_eq!(
        requests.len(),
        2,
        "main run and post-turn maintenance requests"
    );
    assert!(
        requests
            .iter()
            .any(|request| request.contains("follow-up questions"))
    );
}

#[tokio::test]
async fn run_with_post_turn_delivers_inline_follow_ups_without_a_second_question_request() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let mut updates = serde_json::Map::new();
    updates.insert("agentFollowUps".to_owned(), json!(true));
    updates.insert("agentMemory".to_owned(), json!(false));
    context
        .storage
        .update_ai_features(&updates)
        .await
        .expect("enable inline follow-ups");
    let content = concat!(
        "Grounded answer from the paper.\n\n",
        "<dailypaper_followups>\n",
        "{\"questions\":[\"What control was missing?\",\"Does this generalize?\"]}\n",
        "</dailypaper_followups>",
    );
    let server =
        MockStreamingProvider::start_with_body(provider_sse_response_with_content(content)).await;
    configure_streaming_provider(&context, &server.base_url).await;
    let service = Arc::new(AgentService::new(
        context.storage.clone(),
        context.pdf.clone(),
    ));
    let (chunks, emit) = recording_emitter();

    service
        .run_with_post_turn(
            AgentRunRequest {
                conversation_id: None,
                message: Some(user_message("Summarize the result.")),
                messages: Vec::new(),
                reasoning: Default::default(),
                provider_id: None,
                model: None,
                context: AgentRunContext {
                    paper_id: Some(paper_id),
                    attachment_id: Some("att-1".to_owned()),
                    language: Some("en-US".to_owned()),
                    page_index: Some(0),
                    ..Default::default()
                },
            },
            emit,
        )
        .await
        .expect("run returns Ok");

    tokio::time::sleep(Duration::from_millis(100)).await;
    let requests = server.requests();
    assert_eq!(
        requests.len(),
        1,
        "inline follow-ups must not trigger another question request"
    );
    assert!(requests[0].contains("<dailypaper_followups>"));
    assert!(requests[0].contains("concrete next exploration direction"));

    let chunks = chunks
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let conversation_id = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::RunStart {
                conversation_id, ..
            } => Some(conversation_id.clone()),
            _ => None,
        })
        .expect("run-start conversation id");
    let streamed = chunks
        .iter()
        .filter_map(|chunk| match chunk {
            AgentStreamChunk::TextDelta { delta, .. } => Some(delta.as_str()),
            _ => None,
        })
        .collect::<String>();
    assert!(!streamed.contains("dailypaper_followups"));
    assert!(streamed.contains("Grounded answer from the paper."));
    let finish_questions = chunks
        .iter()
        .find_map(|chunk| match chunk {
            AgentStreamChunk::Finish {
                follow_up_questions,
                ..
            } => follow_up_questions.clone(),
            _ => None,
        })
        .expect("inline follow-ups on finish");
    assert_eq!(
        finish_questions,
        vec![
            "What control was missing?".to_owned(),
            "Does this generalize?".to_owned()
        ]
    );

    let detail = service
        .get_conversation(&conversation_id)
        .await
        .expect("load conversation");
    let assistant = detail
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant")
        .expect("assistant message");
    let stored_text = assistant
        .parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!stored_text.contains("dailypaper_followups"));
    assert!(stored_text.contains("Grounded answer from the paper."));
    let metadata = assistant.metadata.as_ref().expect("assistant metadata");
    assert_eq!(
        metadata["followUpQuestions"],
        json!(["What control was missing?", "Does this generalize?"])
    );
    assert_eq!(
        metadata["postTurnMaintenance"]["questionsDone"],
        json!(true)
    );
}

#[tokio::test]
async fn run_with_post_turn_skips_maintenance_when_features_are_disabled() {
    let (context, paper_id) = seeded_paper_with_attachment().await;
    let mut updates = serde_json::Map::new();
    updates.insert("agentFollowUps".to_owned(), json!(false));
    updates.insert("agentMemory".to_owned(), json!(false));
    context
        .storage
        .update_ai_features(&updates)
        .await
        .expect("disable post-turn features");
    let server = MockStreamingProvider::start().await;
    configure_streaming_provider(&context, &server.base_url).await;
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let service = Arc::new(
        AgentService::new(context.storage.clone(), context.pdf.clone()).with_post_turn_listener(
            Arc::new(move |event| {
                let _ = event_tx.send(event);
            }),
        ),
    );
    let (_chunks, emit) = recording_emitter();
    service
        .run_with_post_turn(
            AgentRunRequest {
                conversation_id: None,
                message: Some(user_message("Summarize the result.")),
                messages: Vec::new(),
                reasoning: Default::default(),
                provider_id: None,
                model: None,
                context: AgentRunContext {
                    paper_id: Some(paper_id),
                    attachment_id: Some("att-1".to_owned()),
                    page_index: Some(0),
                    ..Default::default()
                },
            },
            emit,
        )
        .await
        .expect("run returns Ok");

    tokio::time::sleep(Duration::from_millis(100)).await;
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "only the main agent request is sent");
    assert!(!requests[0].contains("<dailypaper_followups>"));
    assert!(event_rx.try_recv().is_err());
}
