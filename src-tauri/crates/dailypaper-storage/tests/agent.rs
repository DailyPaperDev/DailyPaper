mod support;

use tempfile::tempdir;

use dailypaper_storage::{
    AgentConversationIndexRow, AgentMessageIndexEntry, Storage, StorageError,
};

async fn test_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

fn conversation(id: &str, updated_at: &str) -> AgentConversationIndexRow {
    AgentConversationIndexRow {
        conversation_id: id.to_owned(),
        paper_id: None,
        attachment_id: None,
        title: format!("Conversation {id}"),
        created_at: "2026-12-01T00:00:00Z".to_owned(),
        updated_at: updated_at.to_owned(),
        message_count: 0,
        compacted_at: None,
    }
}

fn message(id: &str, role: &str, text: &str, created_at: &str) -> AgentMessageIndexEntry {
    AgentMessageIndexEntry {
        message_id: id.to_owned(),
        role: role.to_owned(),
        text: text.to_owned(),
        created_at: created_at.to_owned(),
    }
}

#[tokio::test]
async fn upserts_lists_and_deletes_conversations() {
    let (_temp, storage, pool) = test_storage().await;
    let mut conv_a = conversation("conv-a", "2026-12-02T00:00:00Z");
    conv_a.paper_id = Some("paper-1".to_owned());
    conv_a.attachment_id = Some("att-1".to_owned());
    conv_a.title = "First".to_owned();
    conv_a.message_count = 3;
    let conv_b = conversation("conv-b", "2026-12-02T00:00:00Z");

    storage.agent_upsert_conversation(&conv_a).await.unwrap();
    storage.agent_upsert_conversation(&conv_b).await.unwrap();
    let listed = storage.agent_list_conversations(None).await.unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|row| row.conversation_id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-b", "conv-a"]
    );

    let mut updated_a = conv_a.clone();
    updated_a.title = "Updated".to_owned();
    updated_a.updated_at = "2026-12-03T00:00:00Z".to_owned();
    updated_a.message_count = 7;
    updated_a.compacted_at = Some("2026-12-03T00:00:00Z".to_owned());
    storage.agent_upsert_conversation(&updated_a).await.unwrap();

    let listed = storage.agent_list_conversations(None).await.unwrap();
    assert_eq!(listed, vec![updated_a, conv_b]);
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_conversations WHERE conversation_id = 'conv-a'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);

    storage.agent_delete_conversation("conv-a").await.unwrap();
    assert_eq!(
        storage
            .agent_list_conversations(None)
            .await
            .unwrap()
            .iter()
            .map(|row| row.conversation_id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-b"]
    );
    storage.agent_delete_conversation("missing").await.unwrap();
}

#[tokio::test]
async fn replaces_messages_and_searches_english_and_unicode_via_fts() {
    let (_temp, storage, pool) = test_storage().await;
    let conversation = conversation("conv-search", "2026-12-02T00:00:00Z");
    storage
        .agent_upsert_conversation(&conversation)
        .await
        .unwrap();
    let long_text = format!(
        "{} needleword {}",
        "padding ".repeat(80),
        "tail ".repeat(40)
    );
    let entries = vec![
        message(
            "m1",
            "user",
            "Figure 3 shows protein folding dynamics.",
            "2026-12-02T00:00:01Z",
        ),
        message(
            "m2",
            "assistant",
            "此图 说明 蛋白质折叠机制。",
            "2026-12-02T00:00:02Z",
        ),
        message(
            "m3",
            "user",
            "图表 3 展示了对比实验。",
            "2026-12-02T00:00:03Z",
        ),
        message("m3b", "user", "这张图说明了什么？", "2026-12-02T00:00:03Z"),
        message(
            "m4",
            "assistant",
            "Protein structure comparison.",
            "2026-12-02T00:00:04Z",
        ),
        message("m5", "user", &long_text, "2026-12-02T00:00:05Z"),
    ];
    storage
        .agent_replace_messages("conv-search", &entries)
        .await
        .unwrap();

    let index_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_message_index WHERE conversation_id = 'conv-search'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let fts_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_message_fts WHERE conversation_id = 'conv-search'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(index_count, 6);
    assert_eq!(fts_count, 6);

    let protein = storage
        .agent_search_messages("protein", None, 10)
        .await
        .unwrap();
    assert_eq!(protein.len(), 2);
    assert!(protein.iter().all(|hit| {
        hit.conversation_id == "conv-search"
            && hit.text_snippet.to_ascii_lowercase().contains("protein")
            && hit.rank.is_finite()
            && !hit.created_at.is_empty()
    }));
    assert_eq!(
        storage
            .agent_search_messages("PROTEIN", None, 10)
            .await
            .unwrap()
            .len(),
        2
    );

    let phrase = storage
        .agent_search_messages("protein folding", None, 10)
        .await
        .unwrap();
    assert_eq!(phrase.len(), 1);
    assert_eq!(phrase[0].message_id, "m1");
    assert_eq!(phrase[0].role, "user");

    let chinese = storage
        .agent_search_messages("蛋白质折叠机制", None, 10)
        .await
        .unwrap();
    assert_eq!(chinese.len(), 1);
    assert_eq!(chinese[0].message_id, "m2");
    assert_eq!(chinese[0].role, "assistant");
    let chinese_space = storage
        .agent_search_messages("图表", None, 10)
        .await
        .unwrap();
    assert_eq!(chinese_space.len(), 1);
    assert_eq!(chinese_space[0].message_id, "m3");
    let chinese_partial = storage
        .agent_search_messages("这张图", None, 10)
        .await
        .unwrap();
    assert_eq!(chinese_partial.len(), 1);
    assert_eq!(chinese_partial[0].message_id, "m3b");

    let snippet = storage
        .agent_search_messages("needleword", None, 10)
        .await
        .unwrap();
    assert_eq!(snippet.len(), 1);
    assert!(snippet[0].text_snippet.contains("needleword"));
    assert!(snippet[0].text_snippet.chars().count() <= 302);

    assert_eq!(
        storage
            .agent_search_messages("protein", None, 0)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        storage
            .agent_search_messages("protein", None, 1000)
            .await
            .unwrap()
            .len()
            <= 100
    );
    assert!(
        storage
            .agent_search_messages("", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .agent_search_messages("   \t\n", None, 10)
            .await
            .unwrap()
            .is_empty()
    );

    for query in [
        "\"protein\"",
        "(\"protein\" OR folding)*",
        "material (OR) \"unbalanced * - :",
        "%_!",
    ] {
        storage
            .agent_search_messages(query, None, 10)
            .await
            .unwrap();
    }

    storage
        .agent_replace_messages(
            "conv-search",
            &[message(
                "replacement",
                "assistant",
                "Replacement kinase result.",
                "2026-12-02T00:00:06Z",
            )],
        )
        .await
        .unwrap();
    assert!(
        storage
            .agent_search_messages("protein", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let replacement = storage
        .agent_search_messages("kinase", None, 10)
        .await
        .unwrap();
    assert_eq!(replacement.len(), 1);
    assert_eq!(replacement[0].message_id, "replacement");
}

#[tokio::test]
async fn rebuilds_mirror_atomically_and_clears_deleted_conversation() {
    let (_temp, storage, pool) = test_storage().await;
    let conv_old = conversation("conv-old", "2026-12-01T00:00:00Z");
    storage.agent_upsert_conversation(&conv_old).await.unwrap();
    storage
        .agent_replace_messages(
            "conv-old",
            &[message(
                "old",
                "user",
                "legacy searchable token",
                "2026-12-01T00:00:01Z",
            )],
        )
        .await
        .unwrap();
    assert_eq!(
        storage
            .agent_search_messages("legacy", None, 10)
            .await
            .unwrap()
            .len(),
        1
    );

    let conv_new = conversation("conv-new", "2026-12-03T00:00:00Z");
    let entries = vec![
        message("n1", "user", "rebuilt alpha token", "2026-12-03T00:00:01Z"),
        message("n2", "assistant", "重建 中文 文本", "2026-12-03T00:00:02Z"),
    ];
    storage
        .agent_rebuild_search_index(&[(conv_new.clone(), entries)])
        .await
        .unwrap();
    assert_eq!(
        storage.agent_list_conversations(None).await.unwrap(),
        vec![conv_new]
    );
    assert!(
        storage
            .agent_search_messages("legacy", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        storage
            .agent_search_messages("alpha", None, 10)
            .await
            .unwrap()[0]
            .message_id,
        "n1"
    );
    assert_eq!(
        storage
            .agent_search_messages("中文", None, 10)
            .await
            .unwrap()[0]
            .message_id,
        "n2"
    );

    storage.agent_delete_conversation("conv-new").await.unwrap();
    assert!(
        storage
            .agent_list_conversations(None)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .agent_search_messages("alpha", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let conversations: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_conversations")
        .fetch_one(&pool)
        .await
        .unwrap();
    let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_message_index")
        .fetch_one(&pool)
        .await
        .unwrap();
    let fts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_message_fts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((conversations, messages, fts), (0, 0, 0));
}

#[tokio::test]
async fn rebuild_rolls_back_when_entries_are_invalid() {
    let (_temp, storage, _pool) = test_storage().await;
    let conv = conversation("conv-stable", "2026-12-02T00:00:00Z");
    storage.agent_upsert_conversation(&conv).await.unwrap();
    storage
        .agent_replace_messages(
            "conv-stable",
            &[message(
                "stable",
                "user",
                "stable content",
                "2026-12-02T00:00:01Z",
            )],
        )
        .await
        .unwrap();

    let bad_conv = conversation("conv-bad", "2026-12-03T00:00:00Z");
    let duplicate_messages = vec![
        message("dup", "user", "first", "2026-12-03T00:00:01Z"),
        message("dup", "assistant", "duplicate id", "2026-12-03T00:00:02Z"),
    ];
    let error = storage
        .agent_rebuild_search_index(&[(bad_conv, duplicate_messages)])
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::Database(_)));
    assert_eq!(
        storage.agent_list_conversations(None).await.unwrap(),
        vec![conv]
    );
    assert_eq!(
        storage
            .agent_search_messages("stable", None, 10)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        storage
            .agent_search_messages("duplicate", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn falls_back_to_like_search_without_fts_table() {
    let (_temp, storage, pool) = test_storage().await;
    let conv = conversation("conv-like", "2026-12-02T00:00:00Z");
    storage.agent_upsert_conversation(&conv).await.unwrap();
    storage
        .agent_replace_messages(
            "conv-like",
            &[
                message(
                    "l1",
                    "user",
                    "Protein folding 100% complete",
                    "2026-12-02T00:00:01Z",
                ),
                message(
                    "l2",
                    "assistant",
                    "Unicode 蛋白质 折叠",
                    "2026-12-02T00:00:02Z",
                ),
                message(
                    "l3",
                    "user",
                    "escape_underscore marker",
                    "2026-12-02T00:00:03Z",
                ),
            ],
        )
        .await
        .unwrap();
    sqlx::query("DROP TABLE agent_message_fts")
        .execute(&pool)
        .await
        .unwrap();

    let protein = storage
        .agent_search_messages("protein", None, 10)
        .await
        .unwrap();
    assert_eq!(protein.len(), 1);
    assert_eq!(protein[0].message_id, "l1");
    assert_eq!(protein[0].rank, 0.0);
    assert_eq!(
        storage
            .agent_search_messages("protein folding", None, 10)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        storage
            .agent_search_messages("蛋白质", None, 10)
            .await
            .unwrap()[0]
            .message_id,
        "l2"
    );
    assert_eq!(
        storage
            .agent_search_messages("100%", None, 10)
            .await
            .unwrap()[0]
            .message_id,
        "l1"
    );
    assert_eq!(
        storage
            .agent_search_messages("escape_underscore", None, 10)
            .await
            .unwrap()[0]
            .message_id,
        "l3"
    );
    assert!(
        storage
            .agent_search_messages("missing-token", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .agent_search_messages("   ", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        storage
            .agent_search_messages("protein", None, 0)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn filters_conversation_lists_and_searches_by_paper() {
    let (_temp, storage, pool) = test_storage().await;
    let mut first = conversation("conv-paper-1", "2026-12-02T00:00:00Z");
    first.paper_id = Some("paper-1".to_owned());
    let mut second = conversation("conv-paper-2", "2026-12-03T00:00:00Z");
    second.paper_id = Some("paper-2".to_owned());
    storage.agent_upsert_conversation(&first).await.unwrap();
    storage.agent_upsert_conversation(&second).await.unwrap();
    storage
        .agent_replace_messages(
            "conv-paper-1",
            &[message(
                "p1",
                "user",
                "shared kinase token on paper one",
                "2026-12-02T00:00:01Z",
            )],
        )
        .await
        .unwrap();
    storage
        .agent_replace_messages(
            "conv-paper-2",
            &[message(
                "p2",
                "user",
                "shared kinase token on paper two",
                "2026-12-03T00:00:01Z",
            )],
        )
        .await
        .unwrap();

    let listed = storage
        .agent_list_conversations(Some("paper-1"))
        .await
        .unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|row| row.conversation_id.as_str())
            .collect::<Vec<_>>(),
        vec!["conv-paper-1"]
    );

    let hits = storage
        .agent_search_messages("kinase", Some("paper-1"), 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].conversation_id, "conv-paper-1");
    assert!(
        storage
            .agent_search_messages("kinase", Some("paper-missing"), 10)
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::query("DROP TABLE agent_message_fts")
        .execute(&pool)
        .await
        .unwrap();
    let like_hits = storage
        .agent_search_messages("kinase", Some("paper-2"), 10)
        .await
        .unwrap();
    assert_eq!(like_hits.len(), 1);
    assert_eq!(like_hits[0].conversation_id, "conv-paper-2");
    assert!(
        storage
            .agent_search_messages("kinase", Some("paper-missing"), 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        storage
            .agent_search_messages("kinase", None, 10)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        storage.agent_list_conversations(None).await.unwrap().len(),
        2
    );
}
