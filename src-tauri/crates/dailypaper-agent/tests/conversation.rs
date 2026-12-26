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

    let summaries = service.list_conversations().await.expect("list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].id, "conv-roundtrip");
    assert_eq!(summaries[0].preview, "What is protein folding?");
    assert_eq!(summaries[0].message_count, 2);
    assert_eq!(
        summaries[0].compacted_at.as_deref(),
        Some("2026-01-01T00:00:03.000Z")
    );

    let mut folding_ids = service
        .search_conversations("folding", None)
        .await
        .expect("search")
        .into_iter()
        .map(|hit| hit.message_id)
        .collect::<Vec<_>>();
    folding_ids.sort();
    assert_eq!(folding_ids, vec!["m1", "m2"]);
    let reasoning_hits = service
        .search_conversations("internal reasoning", None)
        .await
        .expect("search reasoning");
    assert_eq!(reasoning_hits.len(), 1);
    assert_eq!(reasoning_hits[0].message_id, "m2");
    assert!(
        service
            .search_conversations("   ", None)
            .await
            .expect("blank search")
            .is_empty()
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

    let summaries = service.list_conversations().await.expect("initial list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].message_count, 1);
    assert_eq!(
        service
            .search_conversations("alpha", None)
            .await
            .expect("search alpha")
            .len(),
        1
    );
    assert!(
        service
            .search_conversations("beta", None)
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

    let summaries = service.list_conversations().await.expect("stale list");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].message_count, 2);
    let hits = service
        .search_conversations("beta", None)
        .await
        .expect("search beta after rebuild");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message_id, "m2");

    fs::remove_file(&path).expect("remove jsonl");
    assert!(
        service
            .list_conversations()
            .await
            .expect("list after delete")
            .is_empty()
    );
    assert!(
        service
            .search_conversations("beta", None)
            .await
            .expect("search after delete")
            .is_empty()
    );
}
