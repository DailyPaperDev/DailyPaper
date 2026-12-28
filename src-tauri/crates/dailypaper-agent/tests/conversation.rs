mod support;

use std::fs;

use dailypaper_agent::AgentService;
use serde_json::{Value, json};

use support::test_context;

fn meta_line(conversation_id: &str, title: &str) -> Value {
    json!({
        "type": "meta",
        "meta": {
            "conversationId": conversation_id,
            "paperId": "paper-1",
            "title": title,
            "createdAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-01-01T00:00:00.000Z",
            "messageCount": 0
        }
    })
}

fn message_line(id: &str, role: &str, parts: Vec<Value>, created_at: &str) -> Value {
    json!({
        "type": "message",
        "message": {
            "id": id,
            "role": role,
            "parts": parts,
            "createdAt": created_at
        }
    })
}

fn write_jsonl(path: &std::path::Path, lines: &[Value]) {
    let content = lines
        .iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(path, format!("{content}\n")).expect("write jsonl");
}

#[tokio::test]
async fn conversation_jsonl_roundtrip_list_and_search_index_sync() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let path = conversations_dir.join("conv-roundtrip.jsonl");
    write_jsonl(
        &path,
        &[
            meta_line("conv-roundtrip", ""),
            message_line(
                "m1",
                "user",
                vec![json!({"type": "text", "text": "What is protein folding?"})],
                "2026-01-01T00:00:01.000Z",
            ),
            message_line(
                "m2",
                "assistant",
                vec![
                    json!({"type": "reasoning", "text": "internal reasoning about folding"}),
                    json!({"type": "text", "text": "Protein folding is a physical process."}),
                ],
                "2026-01-01T00:00:02.000Z",
            ),
            json!({
                "type": "compaction",
                "compaction": {
                    "id": "c1",
                    "summary": "Earlier summary",
                    "upToIndex": 1,
                    "createdAt": "2026-01-01T00:00:03.000Z",
                    "model": "test-model"
                }
            }),
        ],
    );

    let detail = service
        .get_conversation("conv-roundtrip")
        .await
        .expect("load conversation");
    assert_eq!(detail.messages.len(), 2);
    assert_eq!(detail.compactions.len(), 1);
    assert_eq!(detail.meta.title, "What is protein folding?");
    assert_eq!(detail.meta.message_count, 2);
    assert_eq!(detail.meta.updated_at, "2026-01-01T00:00:03.000Z");
    assert_eq!(
        detail.meta.compacted_at.as_deref(),
        Some("2026-01-01T00:00:03.000Z")
    );

    let summaries = service.list_conversations(None).await.expect("list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].id, "conv-roundtrip");
    assert_eq!(summaries[0].preview, "What is protein folding?");
    assert_eq!(summaries[0].message_count, 2);
    assert_eq!(
        summaries[0].compacted_at.as_deref(),
        Some("2026-01-01T00:00:03.000Z")
    );

    let mut folding_ids = service
        .search_conversations("folding", None, None)
        .await
        .expect("search")
        .into_iter()
        .map(|hit| hit.message_id)
        .collect::<Vec<_>>();
    folding_ids.sort();
    assert_eq!(folding_ids, vec!["m1", "m2"]);
    let reasoning_hits = service
        .search_conversations("internal reasoning", None, None)
        .await
        .expect("search reasoning");
    assert_eq!(reasoning_hits.len(), 1);
    assert_eq!(reasoning_hits[0].message_id, "m2");
    assert!(
        service
            .search_conversations("   ", None, None)
            .await
            .expect("blank search")
            .is_empty()
    );
}

#[tokio::test]
async fn conversation_window_loads_recent_messages_and_pages_backward() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let mut lines = vec![meta_line("conv-paged", "Paged conversation")];
    for index in 1..=5 {
        lines.push(message_line(
            &format!("m{index}"),
            if index % 2 == 0 { "assistant" } else { "user" },
            vec![json!({"type": "text", "text": format!("message {index}")})],
            &format!("2026-01-01T00:00:0{index}.000Z"),
        ));
    }
    write_jsonl(&conversations_dir.join("conv-paged.jsonl"), &lines);

    let latest = service
        .get_conversation_window("conv-paged", None, Some(2))
        .await
        .expect("latest page");
    assert_eq!(
        latest
            .conversation
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        vec!["m4", "m5"]
    );
    assert!(latest.has_more);
    assert_eq!(latest.conversation.meta.message_count, 5);

    let older = service
        .get_conversation_window("conv-paged", Some("m4"), Some(2))
        .await
        .expect("older page");
    assert_eq!(
        older
            .conversation
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        vec!["m2", "m3"]
    );
    assert!(older.has_more);

    let oldest = service
        .get_conversation_window("conv-paged", Some("m2"), Some(2))
        .await
        .expect("oldest page");
    assert_eq!(
        oldest
            .conversation
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        vec!["m1"]
    );
    assert!(!oldest.has_more);

    assert!(
        service
            .get_conversation_window("conv-paged", Some("missing"), Some(2))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn conversation_history_and_search_are_scoped_to_paper() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let write_conversation = |id: &str, paper_id: &str, attachment_id: &str, text: &str| {
        let path = conversations_dir.join(format!("{id}.jsonl"));
        write_jsonl(
            &path,
            &[
                json!({
                    "type": "meta",
                    "meta": {
                        "conversationId": id,
                        "paperId": paper_id,
                        "attachmentId": attachment_id,
                        "title": format!("Conversation {id}"),
                        "createdAt": "2026-01-01T00:00:00.000Z",
                        "updatedAt": "2026-01-01T00:00:01.000Z",
                        "messageCount": 1
                    }
                }),
                message_line(
                    &format!("m-{id}"),
                    "user",
                    vec![json!({"type": "text", "text": text})],
                    "2026-01-01T00:00:01.000Z",
                ),
            ],
        );
    };
    write_conversation(
        "conv-p1-att1",
        "paper-1",
        "att-1",
        "shared alpha on paper one",
    );
    write_conversation(
        "conv-p1-att2",
        "paper-1",
        "att-2",
        "shared alpha second pdf",
    );
    write_conversation(
        "conv-p2-att3",
        "paper-2",
        "att-3",
        "shared alpha on paper two",
    );

    let paper_one = service
        .list_conversations(Some("paper-1"))
        .await
        .expect("paper one list");
    assert_eq!(paper_one.len(), 2);
    assert!(
        paper_one
            .iter()
            .all(|item| item.paper_id.as_deref() == Some("paper-1"))
    );
    assert!(
        paper_one
            .iter()
            .any(|item| item.attachment_id.as_deref() == Some("att-1"))
    );
    assert!(
        paper_one
            .iter()
            .any(|item| item.attachment_id.as_deref() == Some("att-2"))
    );

    let paper_two = service
        .list_conversations(Some("paper-2"))
        .await
        .expect("paper two list");
    assert_eq!(paper_two.len(), 1);
    assert_eq!(paper_two[0].id, "conv-p2-att3");
    assert!(
        service
            .list_conversations(Some("paper-missing"))
            .await
            .expect("missing paper list")
            .is_empty()
    );

    let paper_one_hits = service
        .search_conversations("alpha", Some("paper-1"), Some(10))
        .await
        .expect("paper one search");
    assert_eq!(paper_one_hits.len(), 2);
    assert!(
        paper_one_hits
            .iter()
            .all(|hit| hit.conversation_id.starts_with("conv-p1-"))
    );
    let paper_two_hits = service
        .search_conversations("alpha", Some("paper-2"), Some(10))
        .await
        .expect("paper two search");
    assert_eq!(paper_two_hits.len(), 1);
    assert_eq!(paper_two_hits[0].conversation_id, "conv-p2-att3");
    assert!(
        service
            .search_conversations("alpha", Some("paper-missing"), Some(10))
            .await
            .expect("missing paper search")
            .is_empty()
    );
}

#[tokio::test]
async fn rename_conversation_updates_title_without_reordering_history() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    write_jsonl(
        &conversations_dir.join("conv-old.jsonl"),
        &[
            meta_line("conv-old", "Old title"),
            message_line(
                "old-1",
                "user",
                vec![json!({"type": "text", "text": "Older question"})],
                "2026-01-01T00:00:01.000Z",
            ),
        ],
    );
    write_jsonl(
        &conversations_dir.join("conv-new.jsonl"),
        &[
            meta_line("conv-new", "Newer title"),
            message_line(
                "new-1",
                "user",
                vec![json!({"type": "text", "text": "Newer question"})],
                "2026-01-02T00:00:01.000Z",
            ),
        ],
    );

    let renamed = service
        .rename_conversation("conv-old", "  Renamed\n title  ")
        .await
        .expect("rename");
    assert_eq!(renamed.meta.title, "Renamed title");
    assert_eq!(renamed.messages.len(), 1);
    assert!(service.rename_conversation("conv-old", "  ").await.is_err());

    let listed = service.list_conversations(None).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|item| (item.id.as_str(), item.title.as_str()))
            .collect::<Vec<_>>(),
        vec![("conv-new", "Newer title"), ("conv-old", "Renamed title")]
    );
    assert_eq!(
        service
            .get_conversation("conv-old")
            .await
            .expect("get")
            .meta
            .title,
        "Renamed title"
    );
}

#[tokio::test]
async fn list_conversations_rebuilds_stale_search_index_with_equal_counts() {
    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    let path = conversations_dir.join("conv-stale.jsonl");
    write_jsonl(
        &path,
        &[
            meta_line("conv-stale", "Stale"),
            message_line(
                "m1",
                "user",
                vec![json!({"type": "text", "text": "alpha original"})],
                "2026-01-01T00:00:01.000Z",
            ),
        ],
    );

    let summaries = service
        .list_conversations(None)
        .await
        .expect("initial list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].message_count, 1);
    assert_eq!(
        service
            .search_conversations("alpha", None, None)
            .await
            .expect("search alpha")
            .len(),
        1
    );
    assert!(
        service
            .search_conversations("beta", None, None)
            .await
            .expect("search beta")
            .is_empty()
    );

    // Append a message without syncing the DB index. File count and DB row count
    // both remain 1, so only field comparison can detect the stale index.
    let mut content = fs::read_to_string(&path).expect("read jsonl");
    content.push_str(
        &message_line(
            "m2",
            "assistant",
            vec![json!({"type": "text", "text": "beta added"})],
            "2026-01-01T00:00:02.000Z",
        )
        .to_string(),
    );
    content.push('\n');
    fs::write(&path, content).expect("append jsonl");

    let summaries = service.list_conversations(None).await.expect("stale list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].message_count, 2);
    let hits = service
        .search_conversations("beta", None, None)
        .await
        .expect("search beta after rebuild");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message_id, "m2");

    fs::remove_file(&path).expect("remove jsonl");
    assert!(
        service
            .list_conversations(None)
            .await
            .expect("list after delete")
            .is_empty()
    );
    assert!(
        service
            .search_conversations("beta", None, None)
            .await
            .expect("search after delete")
            .is_empty()
    );
}

#[tokio::test]
async fn delete_conversation_removes_jsonl_artifacts_index_and_discards_pending_annotations() {
    use dailypaper_storage::{AgentAnnotationInput, AnnotationPage};

    let context = test_context().await;
    let service = AgentService::new(context.storage.clone(), context.pdf.clone());
    let conversations_dir = context.agent_root.join("conversations");
    fs::create_dir_all(&conversations_dir).expect("conversations dir");
    write_jsonl(
        &conversations_dir.join("conv-delete.jsonl"),
        &[
            meta_line("conv-delete", "Delete me"),
            message_line(
                "m1",
                "user",
                vec![json!({"type": "text", "text": "unique-delete-token"})],
                "2026-01-01T00:00:01.000Z",
            ),
        ],
    );
    let artifact_dir = context.agent_root.join("artifacts").join("conv-delete");
    fs::create_dir_all(&artifact_dir).expect("artifact dir");
    fs::write(artifact_dir.join("snapshot.png"), [137u8, 80, 78, 71]).expect("artifact");

    // Populate the search index before deletion.
    assert_eq!(
        service.list_conversations(None).await.expect("list").len(),
        1
    );
    assert_eq!(
        service
            .search_conversations("unique-delete-token", None, None)
            .await
            .expect("search")
            .len(),
        1
    );

    let paper_id = support::create_paper(
        &context.storage,
        "10.1000/agent-delete",
        "Agent Delete Paper",
    )
    .await;
    let quad = vec![10.0, 20.0, 120.0, 20.0, 120.0, 36.0, 10.0, 36.0];
    let input = |page_index: i64| AgentAnnotationInput {
        attachment_id: None,
        page_index,
        kind: "highlight".to_owned(),
        color: "#ffd84d".to_owned(),
        quads: vec![quad.clone()],
        pages: Some(vec![AnnotationPage {
            page_index,
            quads: vec![quad.clone()],
        }]),
        quote: "Agent highlighted passage".to_owned(),
        note: "Agent note".to_owned(),
        conversation_id: Some("conv-delete".to_owned()),
        run_id: Some("run-1".to_owned()),
        tool_call_id: None,
    };
    let confirmed = context
        .storage
        .create_agent_annotation(&paper_id, &input(0))
        .await
        .expect("confirmed annotation");
    let pending = context
        .storage
        .create_agent_annotation(&paper_id, &input(1))
        .await
        .expect("pending annotation");
    context
        .storage
        .resolve_agent_annotations(
            &paper_id,
            "keep",
            Some(std::slice::from_ref(&confirmed.id)),
            Some("conv-delete"),
        )
        .await
        .expect("confirm annotation");

    service
        .delete_conversation("conv-delete")
        .await
        .expect("delete conversation");

    assert!(!conversations_dir.join("conv-delete.jsonl").exists());
    assert!(!artifact_dir.exists());
    assert!(
        service
            .list_conversations(None)
            .await
            .expect("list")
            .is_empty()
    );
    assert!(
        service
            .search_conversations("unique-delete-token", None, None)
            .await
            .expect("search")
            .is_empty()
    );
    let annotations = context
        .storage
        .list_annotations_filtered(&paper_id, None, true)
        .await
        .expect("annotations");
    let confirmed = annotations
        .iter()
        .find(|item| item.id == confirmed.id)
        .expect("confirmed annotation kept");
    assert_eq!(confirmed.status, "confirmed");
    let pending = annotations
        .iter()
        .find(|item| item.id == pending.id)
        .expect("pending annotation kept as discarded");
    assert_eq!(pending.status, "discarded");

    // Deletion is idempotent for an already-removed conversation.
    service
        .delete_conversation("conv-delete")
        .await
        .expect("delete again");
    assert!(service.delete_conversation("   ").await.is_err());
    assert!(service.delete_conversation("../escape").await.is_err());
}
