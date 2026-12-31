use std::sync::Arc;

use dailypaper_agent::AgentService;
use dailypaper_pdf::PdfService;
use dailypaper_storage::{
    AgentAnnotationInput, AnnotationPage, LibraryPaperInput, LibraryPaperMetadata, Storage,
};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::fs;

fn conversation_line(meta: Value) -> String {
    json!({"type": "meta", "meta": meta}).to_string()
}

fn message_line(id: &str, role: &str, text: &str, created_at: &str) -> String {
    json!({
        "type": "message",
        "message": {
            "id": id,
            "role": role,
            "parts": [{"type": "text", "text": text}],
            "createdAt": created_at,
        }
    })
    .to_string()
}

fn agent_annotation(conversation_id: &str, page_index: i64) -> AgentAnnotationInput {
    let quad = vec![10.0, 20.0, 120.0, 20.0, 120.0, 36.0, 10.0, 36.0];
    AgentAnnotationInput {
        attachment_id: None,
        page_index,
        kind: "highlight".to_owned(),
        color: "#ffd84d".to_owned(),
        quads: vec![quad.clone()],
        pages: Some(vec![AnnotationPage {
            page_index,
            quads: vec![quad],
        }]),
        quote: "Agent highlighted passage".to_owned(),
        note: "Agent 自动标记".to_owned(),
        conversation_id: Some(conversation_id.to_owned()),
        run_id: Some("run-1".to_owned()),
        tool_call_id: None,
    }
}

#[tokio::test]
async fn indexes_jsonl_history_searches_across_conversations_and_resolves_annotations() {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let pdf = Arc::new(PdfService::new(
        Arc::clone(&storage),
        temp.path().join("pdfs"),
    ));
    let conversations_dir = temp.path().join("agent/conversations");
    fs::create_dir_all(&conversations_dir).await.unwrap();

    let first = [
        conversation_line(json!({
            "conversationId": "conv-a",
            "paperId": "paper-1",
            "title": "Kinase discussion",
            "createdAt": "2026-12-20T00:00:00Z",
            "updatedAt": "2026-12-20T00:00:02Z",
            "messageCount": 0,
        })),
        message_line(
            "a1",
            "user",
            "Explain the kinase inhibitor result.",
            "2026-12-20T00:00:01Z",
        ),
        message_line(
            "a2",
            "assistant",
            "The inhibitor reduced phosphorylation.",
            "2026-12-20T00:00:02Z",
        ),
    ]
    .join("\n");
    let second = [
        conversation_line(json!({
            "conversationId": "conv-b",
            "paperId": "paper-2",
            "title": "Figure interpretation",
            "createdAt": "2026-12-21T00:00:00Z",
            "updatedAt": "2026-12-21T00:00:01Z",
            "messageCount": 0,
        })),
        message_line("b1", "user", "这张图说明了什么？", "2026-12-21T00:00:01Z"),
    ]
    .join("\n");
    fs::write(conversations_dir.join("conv-a.jsonl"), first)
        .await
        .unwrap();
    fs::write(conversations_dir.join("conv-b.jsonl"), second)
        .await
        .unwrap();

    let service = AgentService::new(Arc::clone(&storage), pdf);
    let listed = service.list_conversations(None).await.unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-b", "conv-a"]
    );
    let paper_one = service.list_conversations(Some("paper-1")).await.unwrap();
    assert_eq!(
        paper_one
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-a"]
    );
    let paper_two = service.list_conversations(Some("paper-2")).await.unwrap();
    assert_eq!(
        paper_two
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-b"]
    );
    assert_eq!(
        service
            .get_conversation("conv-a")
            .await
            .unwrap()
            .messages
            .len(),
        2
    );
    let hits = service
        .search_conversations("kinase inhibitor", Some("paper-1"), Some(10))
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].conversation_id, "conv-a");
    assert_eq!(hits[0].message_id, "a1");
    assert!(
        service
            .search_conversations("kinase inhibitor", Some("paper-2"), Some(10))
            .await
            .unwrap()
            .is_empty()
    );
    let chinese_hits = service
        .search_conversations("这张图", Some("paper-2"), Some(10))
        .await
        .unwrap();
    assert_eq!(chinese_hits.len(), 1);
    assert_eq!(chinese_hits[0].conversation_id, "conv-b");
    assert!(
        service
            .search_conversations("这张图", Some("paper-1"), Some(10))
            .await
            .unwrap()
            .is_empty()
    );

    let created = storage
        .upsert_library_paper(LibraryPaperInput {
            metadata: LibraryPaperMetadata {
                doi: "10.1000/agent-annotations".to_owned(),
                title: "Agent annotation paper".to_owned(),
                ..Default::default()
            },
            source: "pdf".to_owned(),
            source_id: "10.1000/agent-annotations".to_owned(),
            source_url: String::new(),
        })
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let keep = storage
        .create_agent_annotation(&paper_id, &agent_annotation("conv-a", 0))
        .await
        .unwrap();
    let discard = storage
        .create_agent_annotation(&paper_id, &agent_annotation("conv-a", 1))
        .await
        .unwrap();

    let kept = service
        .resolve_annotations(
            &paper_id,
            "keep",
            Some(std::slice::from_ref(&keep.id)),
            Some("conv-a"),
        )
        .await
        .unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].status, "confirmed");
    let discarded = service
        .resolve_annotations(&paper_id, "discard", None, Some("conv-a"))
        .await
        .unwrap();
    assert_eq!(discarded.len(), 1);
    assert_eq!(discarded[0].id, discard.id);
    assert_eq!(discarded[0].status, "discarded");
    let visible = storage.list_annotations(&paper_id).await.unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, keep.id);
}

#[tokio::test]
async fn follow_up_questions_validate_conversation_and_message_ids() {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let pdf = Arc::new(PdfService::new(
        Arc::clone(&storage),
        temp.path().join("pdfs"),
    ));
    let service = AgentService::new(Arc::clone(&storage), pdf);

    assert!(matches!(
        service
            .generate_follow_up_questions(" ", "msg-1", None, None, None)
            .await,
        Err(dailypaper_agent::AgentError::Validation(_))
    ));
    assert!(matches!(
        service
            .generate_follow_up_questions("conv-1", " ", None, None, None)
            .await,
        Err(dailypaper_agent::AgentError::Validation(_))
    ));
}
