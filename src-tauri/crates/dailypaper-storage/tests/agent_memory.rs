mod support;

use dailypaper_storage::{
    AgentConversationIndexRow, AgentMemoryInput, AgentMemoryKind, AgentMemoryListQuery,
    AgentMemoryScope, AgentMemorySearchQuery, AgentMemorySourceInput, AgentMemorySourceKind,
    AgentMemoryStatus, Storage, StorageError,
};
use serde_json::json;
use tempfile::tempdir;

async fn test_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

fn source(kind: AgentMemorySourceKind) -> AgentMemorySourceInput {
    AgentMemorySourceInput {
        kind,
        ..Default::default()
    }
}

fn paper_page(paper_id: &str, page_index: u32, quote: &str) -> AgentMemorySourceInput {
    AgentMemorySourceInput {
        kind: AgentMemorySourceKind::PaperPage,
        paper_id: Some(paper_id.to_owned()),
        page_index: Some(page_index),
        quote: Some(quote.to_owned()),
        ..Default::default()
    }
}

fn message_source(
    paper_id: Option<&str>,
    conversation_id: &str,
    message_id: &str,
) -> AgentMemorySourceInput {
    AgentMemorySourceInput {
        kind: AgentMemorySourceKind::Message,
        paper_id: paper_id.map(str::to_owned),
        conversation_id: Some(conversation_id.to_owned()),
        message_id: Some(message_id.to_owned()),
        ..Default::default()
    }
}

fn candidate(
    scope: AgentMemoryScope,
    scope_id: &str,
    kind: AgentMemoryKind,
    text: &str,
) -> AgentMemoryInput {
    AgentMemoryInput {
        scope,
        scope_id: scope_id.to_owned(),
        kind,
        text: text.to_owned(),
        importance: 0.5,
        confidence: 0.5,
        status: AgentMemoryStatus::Active,
        metadata: json!({}),
        sources: Vec::new(),
        entities: Vec::new(),
        conflicts_with: Vec::new(),
        superseded_by: None,
    }
}

fn paper_candidate(
    paper_id: &str,
    kind: AgentMemoryKind,
    text: &str,
    page_index: u32,
) -> AgentMemoryInput {
    let mut input = candidate(AgentMemoryScope::Paper, paper_id, kind, text);
    input.sources = vec![paper_page(paper_id, page_index, text)];
    input
}

fn search_query(query: &str) -> AgentMemorySearchQuery {
    AgentMemorySearchQuery {
        query: query.to_owned(),
        limit: 10,
        ..Default::default()
    }
}

fn conversation(id: &str, paper_id: &str) -> AgentConversationIndexRow {
    AgentConversationIndexRow {
        conversation_id: id.to_owned(),
        paper_id: Some(paper_id.to_owned()),
        attachment_id: None,
        title: format!("Conversation {id}"),
        created_at: "2026-12-30T00:00:00Z".to_owned(),
        updated_at: "2026-12-30T00:00:00Z".to_owned(),
        message_count: 2,
        compacted_at: None,
    }
}

async fn table_exists(pool: &sqlx::SqlitePool, name: &str) -> bool {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?")
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap();
    count > 0
}

async fn assert_fts_matches_memories(pool: &sqlx::SqlitePool) {
    let memories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_memories")
        .fetch_one(pool)
        .await
        .unwrap();
    if table_exists(pool, "agent_memory_fts_word").await {
        let indexed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_memory_fts_word")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(indexed, memories);
    }
    if table_exists(pool, "agent_memory_fts_trigram").await {
        let indexed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_memory_fts_trigram")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(indexed, memories);
    }
}

#[tokio::test]
async fn initializes_memory_schema_and_fts_tables() {
    let (_temp, storage, pool) = test_storage().await;
    for table in [
        "agent_memories",
        "agent_memory_sources",
        "agent_memory_entities",
        "agent_memory_fts_word",
    ] {
        assert!(table_exists(&pool, table).await, "missing {table}");
    }
    if table_exists(&pool, "agent_memory_fts_trigram").await {
        let sql: String = sqlx::query_scalar(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'agent_memory_fts_trigram'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(sql.contains("tokenize='trigram'"));
    }
    let record = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-schema",
            AgentMemoryKind::Fact,
            "Schema smoke test memory.",
            0,
        ))
        .await
        .unwrap();
    assert_eq!(record.source_count, 1);
    assert!(record.sources[0].id > 0);
    assert_fts_matches_memories(&pool).await;
}

#[tokio::test]
async fn migration_0016_upgrades_legacy_database_without_losing_data() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("legacy.db");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE agent_conversations (
            conversation_id TEXT PRIMARY KEY NOT NULL,
            paper_id TEXT,
            attachment_id TEXT,
            title TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            message_count INTEGER NOT NULL DEFAULT 0,
            compacted_at TEXT
        );
        CREATE TABLE pdf_annotations (
            id TEXT PRIMARY KEY NOT NULL,
            paper_id TEXT NOT NULL,
            quote TEXT NOT NULL DEFAULT ''
        );
        INSERT INTO agent_conversations (
            conversation_id, paper_id, title, created_at, updated_at, message_count
        ) VALUES (
            'legacy-conv', 'paper-1', 'Legacy conversation',
            '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z', 3
        );
        INSERT INTO pdf_annotations (id, paper_id, quote)
        VALUES ('annotation-1', 'paper-1', 'kept annotation');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let migration = include_str!("../migrations/0016_agent_memory.sql");
    sqlx::raw_sql(migration).execute(&pool).await.unwrap();
    sqlx::raw_sql(migration).execute(&pool).await.unwrap();

    let conversation_title: String = sqlx::query_scalar(
        "SELECT title FROM agent_conversations WHERE conversation_id = 'legacy-conv'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(conversation_title, "Legacy conversation");
    let annotation_quote: String =
        sqlx::query_scalar("SELECT quote FROM pdf_annotations WHERE id = 'annotation-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(annotation_quote, "kept annotation");
    for table in [
        "agent_memories",
        "agent_memory_sources",
        "agent_memory_entities",
        "agent_memory_fts_word",
    ] {
        assert!(table_exists(&pool, table).await, "missing {table}");
    }
}

#[tokio::test]
async fn exact_and_near_duplicates_merge_sources_and_quality() {
    let (_temp, storage, pool) = test_storage().await;

    let mut exact = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Protein folding is essential.",
        1,
    );
    exact.importance = 0.4;
    exact.confidence = 0.4;
    exact.metadata = json!({"first": 1});
    let first = storage.agent_upsert_memory(&exact).await.unwrap();

    let mut exact_again = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "protein folding is essential",
        2,
    );
    exact_again.importance = 0.8;
    exact_again.confidence = 0.7;
    exact_again.metadata = json!({"second": 2});
    let merged = storage.agent_upsert_memory(&exact_again).await.unwrap();
    assert_eq!(merged.id, first.id);
    assert_eq!(merged.source_count, 2);
    assert_eq!(merged.importance, 0.8);
    assert_eq!(merged.confidence, 0.7);
    assert_eq!(merged.metadata, json!({"first": 1, "second": 2}));

    let mut near_a = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Protein folding is governed by hydrophobic interactions in water.",
        3,
    );
    near_a.importance = 0.6;
    near_a.confidence = 0.6;
    let near_first = storage.agent_upsert_memory(&near_a).await.unwrap();

    let mut near_b = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Protein folding is governed by hydrophobic interactions within water.",
        4,
    );
    near_b.importance = 0.9;
    near_b.confidence = 0.8;
    let near_merged = storage.agent_upsert_memory(&near_b).await.unwrap();
    assert_eq!(near_merged.id, near_first.id);
    assert_eq!(near_merged.source_count, 2);
    assert_eq!(near_merged.importance, 0.9);
    assert_eq!(near_merged.confidence, 0.8);

    let duplicate_source = paper_page("paper-1", 4, near_b.text.as_str());
    let unchanged = storage
        .agent_link_memory_source(&near_merged.id, &duplicate_source)
        .await
        .unwrap();
    assert_eq!(unchanged.source_count, 2);

    let other_paper = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-2",
            AgentMemoryKind::Fact,
            "Protein folding is essential.",
            1,
        ))
        .await
        .unwrap();
    assert_ne!(other_paper.id, first.id);
    assert_eq!(
        storage
            .agent_list_memories(&AgentMemoryListQuery::default())
            .await
            .unwrap()
            .len(),
        3
    );
    assert_fts_matches_memories(&pool).await;
}

#[tokio::test]
async fn conflicts_preserve_both_records_and_mark_them() {
    let (_temp, storage, _pool) = test_storage().await;
    let first = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "Kinase A activates the pathway.",
            1,
        ))
        .await
        .unwrap();

    let mut explicit = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Kinase A inhibits the pathway.",
        2,
    );
    explicit.conflicts_with = vec![first.id.clone()];
    let conflict = storage.agent_upsert_memory(&explicit).await.unwrap();
    assert_ne!(conflict.id, first.id);
    assert!(conflict.conflict);
    let first_reloaded = storage.agent_get_memory(&first.id).await.unwrap().unwrap();
    assert!(first_reloaded.conflict);
    assert_eq!(first_reloaded.status, AgentMemoryStatus::Active);
    assert_eq!(conflict.status, AgentMemoryStatus::Active);

    let base = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-2",
            AgentMemoryKind::Fact,
            "Smad2 enters the nucleus",
            1,
        ))
        .await
        .unwrap();
    let negated = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-2",
            AgentMemoryKind::Fact,
            "Smad2 enters the nucleus not",
            2,
        ))
        .await
        .unwrap();
    assert_ne!(negated.id, base.id);
    assert!(negated.conflict);
    assert!(
        storage
            .agent_get_memory(&base.id)
            .await
            .unwrap()
            .unwrap()
            .conflict
    );
    assert_eq!(
        storage
            .agent_list_memories(&AgentMemoryListQuery {
                scope: Some(AgentMemoryScope::Paper),
                scope_id: Some("paper-2".to_owned()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn indexes_entities_and_searches_english_and_chinese() {
    let (_temp, storage, pool) = test_storage().await;
    let mut brca = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "BRCA1 repairs DNA double-strand breaks through homologous recombination.",
        1,
    );
    brca.entities = vec!["BRCA1".to_owned(), "homologous recombination".to_owned()];
    let brca = storage.agent_upsert_memory(&brca).await.unwrap();

    let chinese = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Summary,
            "蛋白质折叠机制依赖疏水作用和分子伴侣。",
            2,
        ))
        .await
        .unwrap();

    let user = storage
        .agent_upsert_memory(&candidate(
            AgentMemoryScope::User,
            "",
            AgentMemoryKind::Preference,
            "请优先使用中文回答，并引用图表。",
        ))
        .await
        .unwrap();
    assert_eq!(user.scope_id, "global");

    let mut brca_query = search_query("BRCA1");
    brca_query.scopes = vec![AgentMemoryScope::Paper];
    brca_query.paper_id = Some("paper-1".to_owned());
    let hits = storage.agent_search_memories(&brca_query).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].memory.id, brca.id);
    assert_eq!(hits[0].score_components.entity, 1.0);
    assert!(hits[0].score_components.lexical > 0.0);
    assert!(
        hits[0]
            .lexical_sources
            .iter()
            .any(|source| source == "fts_word" || source == "fts_trigram")
    );
    assert!(
        hits[0]
            .lexical_sources
            .iter()
            .any(|source| source == "entity")
    );
    assert_eq!(hits[0].memory.source_count, 1);

    let mut english_query = search_query("homologous recombination");
    english_query.scopes = vec![AgentMemoryScope::Paper];
    english_query.paper_id = Some("paper-1".to_owned());
    let english = storage.agent_search_memories(&english_query).await.unwrap();
    assert_eq!(english[0].memory.id, brca.id);

    let mut chinese_query = search_query("蛋白质折叠");
    chinese_query.scopes = vec![AgentMemoryScope::Paper];
    chinese_query.paper_id = Some("paper-1".to_owned());
    let chinese_hits = storage.agent_search_memories(&chinese_query).await.unwrap();
    assert_eq!(chinese_hits[0].memory.id, chinese.id);
    assert!(chinese_hits[0].score_components.lexical > 0.0);

    let mut short_query = search_query("蛋白");
    short_query.scopes = vec![AgentMemoryScope::Paper];
    short_query.paper_id = Some("paper-1".to_owned());
    let short_hits = storage.agent_search_memories(&short_query).await.unwrap();
    assert_eq!(short_hits[0].memory.id, chinese.id);
    assert!(
        short_hits[0]
            .lexical_sources
            .iter()
            .any(|source| source == "like")
    );

    let mut global_query = search_query("中文");
    global_query.paper_id = Some("paper-1".to_owned());
    let global_hits = storage.agent_search_memories(&global_query).await.unwrap();
    assert!(global_hits.iter().any(|hit| hit.memory.id == user.id));

    let entity_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM agent_memory_entities WHERE memory_id = ?")
            .bind(&brca.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(entity_count >= 2);
}

#[tokio::test]
async fn falls_back_to_like_when_fts_is_unavailable_and_rebuilds() {
    let (_temp, storage, pool) = test_storage().await;
    let protein = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "Protein folding kinetics are fast.",
            1,
        ))
        .await
        .unwrap();
    let short = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "AI model evaluation matters.",
            2,
        ))
        .await
        .unwrap();

    for trigger in [
        "DROP TRIGGER IF EXISTS agent_memories_fts_word_ai",
        "DROP TRIGGER IF EXISTS agent_memories_fts_word_ad",
        "DROP TRIGGER IF EXISTS agent_memories_fts_word_au",
        "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_ai",
        "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_ad",
        "DROP TRIGGER IF EXISTS agent_memories_fts_trigram_au",
    ] {
        sqlx::query(trigger).execute(&pool).await.unwrap();
    }
    sqlx::query("DROP TABLE IF EXISTS agent_memory_fts_word")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP TABLE IF EXISTS agent_memory_fts_trigram")
        .execute(&pool)
        .await
        .unwrap();

    let protein_hits = storage
        .agent_search_memories(&search_query("protein"))
        .await
        .unwrap();
    assert_eq!(protein_hits[0].memory.id, protein.id);
    assert_eq!(protein_hits[0].lexical_sources, vec!["like".to_owned()]);

    let short_hits = storage
        .agent_search_memories(&search_query("AI"))
        .await
        .unwrap();
    assert_eq!(short_hits[0].memory.id, short.id);
    assert!(
        short_hits[0]
            .lexical_sources
            .iter()
            .any(|source| source == "like")
    );

    storage.agent_rebuild_memory_search_index().await.unwrap();
    let rebuilt = storage
        .agent_search_memories(&search_query("protein"))
        .await
        .unwrap();
    assert_eq!(rebuilt[0].memory.id, protein.id);
    assert!(
        rebuilt[0]
            .lexical_sources
            .iter()
            .any(|source| source.starts_with("fts_"))
    );
    assert_fts_matches_memories(&pool).await;
}

#[tokio::test]
async fn isolates_papers_and_rejects_unverifiable_paper_sources() {
    let (_temp, storage, _pool) = test_storage().await;
    let paper_one = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "Shared kinase mechanism paper one.",
            1,
        ))
        .await
        .unwrap();
    let paper_two = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-2",
            AgentMemoryKind::Fact,
            "Shared kinase mechanism paper two.",
            1,
        ))
        .await
        .unwrap();

    let mut conv_one = candidate(
        AgentMemoryScope::Conversation,
        "conv-1",
        AgentMemoryKind::Decision,
        "Shared kinase conversation one.",
    );
    conv_one.sources = vec![message_source(Some("paper-1"), "conv-1", "m1")];
    let conv_one = storage.agent_upsert_memory(&conv_one).await.unwrap();

    let mut conv_two = candidate(
        AgentMemoryScope::Conversation,
        "conv-2",
        AgentMemoryKind::Decision,
        "Shared kinase conversation two.",
    );
    conv_two.sources = vec![message_source(Some("paper-2"), "conv-2", "m2")];
    let conv_two = storage.agent_upsert_memory(&conv_two).await.unwrap();

    let mut conv_three = candidate(
        AgentMemoryScope::Conversation,
        "conv-3",
        AgentMemoryKind::Decision,
        "Shared kinase conversation three on paper one.",
    );
    conv_three.sources = vec![message_source(Some("paper-1"), "conv-3", "m3")];
    let conv_three = storage.agent_upsert_memory(&conv_three).await.unwrap();

    let mut scoped = search_query("Shared kinase");
    scoped.paper_id = Some("paper-1".to_owned());
    scoped.conversation_id = Some("conv-1".to_owned());
    let hit_ids = storage
        .agent_search_memories(&scoped)
        .await
        .unwrap()
        .into_iter()
        .map(|hit| hit.memory.id)
        .collect::<Vec<_>>();
    assert!(hit_ids.contains(&paper_one.id));
    assert!(hit_ids.contains(&conv_one.id));
    assert!(!hit_ids.contains(&paper_two.id));
    assert!(!hit_ids.contains(&conv_two.id));
    assert!(!hit_ids.contains(&conv_three.id));

    let listed = storage
        .agent_list_memories(&AgentMemoryListQuery {
            paper_id: Some("paper-1".to_owned()),
            conversation_id: Some("conv-1".to_owned()),
            ..AgentMemoryListQuery::default()
        })
        .await
        .unwrap();
    let listed_ids = listed
        .into_iter()
        .map(|memory| memory.id)
        .collect::<Vec<_>>();
    assert!(listed_ids.contains(&paper_one.id));
    assert!(listed_ids.contains(&conv_one.id));
    assert!(!listed_ids.contains(&conv_two.id));
    assert!(!listed_ids.contains(&conv_three.id));

    let mut strict = scoped.clone();
    strict.scopes = vec![AgentMemoryScope::Paper];
    let strict_hits = storage.agent_search_memories(&strict).await.unwrap();
    assert_eq!(strict_hits.len(), 1);
    assert_eq!(strict_hits[0].memory.id, paper_one.id);

    let mut web_only = candidate(
        AgentMemoryScope::Paper,
        "paper-1",
        AgentMemoryKind::Fact,
        "Web-only paper claim.",
    );
    let mut web = source(AgentMemorySourceKind::Web);
    web.url = Some("https://example.org/article".to_owned());
    web_only.sources = vec![web.clone()];
    assert!(matches!(
        storage.agent_upsert_memory(&web_only).await,
        Err(StorageError::InvalidValue(_))
    ));

    let mut message_only = candidate(
        AgentMemoryScope::Paper,
        "paper-1",
        AgentMemoryKind::Fact,
        "Message-only memory is not paper proof.",
    );
    message_only.sources = vec![message_source(Some("paper-1"), "conv-1", "m-message")];
    assert!(matches!(
        storage.agent_upsert_memory(&message_only).await,
        Err(StorageError::InvalidValue(_))
    ));

    let mut wrong_paper =
        paper_candidate("paper-1", AgentMemoryKind::Fact, "Wrong paper source.", 3);
    wrong_paper.sources[0].paper_id = Some("paper-2".to_owned());
    assert!(matches!(
        storage.agent_upsert_memory(&wrong_paper).await,
        Err(StorageError::InvalidValue(_))
    ));

    let mut proof_and_web = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Verified paper claim with web context.",
        4,
    );
    proof_and_web.sources.push(web.clone());
    let verified = storage.agent_upsert_memory(&proof_and_web).await.unwrap();
    assert_eq!(verified.source_count, 2);

    let mut web_conversation = candidate(
        AgentMemoryScope::Conversation,
        "conv-web",
        AgentMemoryKind::Question,
        "What does the external article say?",
    );
    web_conversation.sources = vec![web];
    let web_record = storage
        .agent_upsert_memory(&web_conversation)
        .await
        .unwrap();
    assert_eq!(web_record.sources[0].kind, AgentMemorySourceKind::Web);
}

#[tokio::test]
async fn conversation_delete_cleans_memories_sources_and_preserves_user_scope() {
    let (_temp, storage, pool) = test_storage().await;
    storage
        .agent_upsert_conversation(&conversation("conv-1", "paper-1"))
        .await
        .unwrap();
    storage
        .agent_upsert_conversation(&conversation("conv-2", "paper-1"))
        .await
        .unwrap();

    let mut conv_memory = candidate(
        AgentMemoryScope::Conversation,
        "conv-1",
        AgentMemoryKind::Decision,
        "Conversation one decision.",
    );
    conv_memory.sources = vec![message_source(Some("paper-1"), "conv-1", "m1")];
    let conv_memory = storage.agent_upsert_memory(&conv_memory).await.unwrap();

    let mut other_conv = candidate(
        AgentMemoryScope::Conversation,
        "conv-2",
        AgentMemoryKind::Decision,
        "Conversation two decision.",
    );
    other_conv.sources = vec![message_source(Some("paper-1"), "conv-2", "m2")];
    let other_conv = storage.agent_upsert_memory(&other_conv).await.unwrap();

    let mut shared_paper = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Paper memory with two conversation sources.",
        1,
    );
    shared_paper
        .sources
        .push(message_source(Some("paper-1"), "conv-1", "m3"));
    let shared_paper = storage.agent_upsert_memory(&shared_paper).await.unwrap();

    let mut single_source_paper = paper_candidate(
        "paper-1",
        AgentMemoryKind::Fact,
        "Paper memory sourced only by one conversation.",
        2,
    );
    single_source_paper.sources[0].conversation_id = Some("conv-1".to_owned());
    let single_source_paper = storage
        .agent_upsert_memory(&single_source_paper)
        .await
        .unwrap();

    let user = storage
        .agent_upsert_memory(&candidate(
            AgentMemoryScope::User,
            "global",
            AgentMemoryKind::Preference,
            "Always answer in Chinese.",
        ))
        .await
        .unwrap();

    storage.agent_delete_conversation("conv-1").await.unwrap();
    assert!(
        storage
            .agent_get_memory(&conv_memory.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        storage
            .agent_get_memory(&other_conv.id)
            .await
            .unwrap()
            .is_some()
    );
    assert!(storage.agent_get_memory(&user.id).await.unwrap().is_some());

    let shared = storage
        .agent_get_memory(&shared_paper.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(shared.status, AgentMemoryStatus::Active);
    assert_eq!(shared.source_count, 1);
    assert_eq!(shared.sources[0].kind, AgentMemorySourceKind::PaperPage);

    let archived = storage
        .agent_get_memory(&single_source_paper.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(archived.status, AgentMemoryStatus::Archived);
    assert_eq!(archived.source_count, 0);
    assert!(archived.sources.is_empty());

    let remaining_sources: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_memory_sources WHERE conversation_id = 'conv-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining_sources, 0);
    assert_fts_matches_memories(&pool).await;

    let mut conv_three = candidate(
        AgentMemoryScope::Conversation,
        "conv-3",
        AgentMemoryKind::Decision,
        "Conversation three decision.",
    );
    conv_three.sources = vec![message_source(Some("paper-2"), "conv-3", "m5")];
    let conv_three = storage.agent_upsert_memory(&conv_three).await.unwrap();
    let mut paper_three = paper_candidate(
        "paper-2",
        AgentMemoryKind::Fact,
        "Paper memory sourced only by conversation three.",
        2,
    );
    paper_three.sources[0].conversation_id = Some("conv-3".to_owned());
    let paper_three = storage.agent_upsert_memory(&paper_three).await.unwrap();

    let cleanup = storage
        .agent_cleanup_conversation_memories("conv-3")
        .await
        .unwrap();
    assert_eq!(cleanup.conversation_memories_deleted, 1);
    assert_eq!(cleanup.paper_sources_removed, 1);
    assert_eq!(cleanup.paper_memories_archived, 1);
    assert!(
        storage
            .agent_get_memory(&conv_three.id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        storage
            .agent_get_memory(&paper_three.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        AgentMemoryStatus::Archived
    );
    let repeated = storage
        .agent_cleanup_conversation_memories("conv-3")
        .await
        .unwrap();
    assert_eq!(
        repeated,
        dailypaper_storage::AgentConversationMemoryCleanup::default()
    );
    assert_fts_matches_memories(&pool).await;
}

#[tokio::test]
async fn failed_memory_write_rolls_back_rows_sources_and_fts() {
    let (_temp, storage, pool) = test_storage().await;
    let baseline = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "Baseline durable memory.",
            1,
        ))
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_memory_entity BEFORE INSERT ON agent_memory_entities \
         WHEN NEW.normalized_entity = 'abort' \
         BEGIN SELECT RAISE(ABORT, 'forced entity failure'); END",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut failing = paper_candidate("paper-1", AgentMemoryKind::Fact, "Rollback test memory.", 2);
    failing.entities = vec!["abort".to_owned()];
    let error = storage.agent_upsert_memory(&failing).await.unwrap_err();
    assert!(matches!(error, StorageError::Database(_)));

    let listed = storage
        .agent_list_memories(&AgentMemoryListQuery::default())
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, baseline.id);
    assert!(
        storage
            .agent_search_memories(&search_query("rollback"))
            .await
            .unwrap()
            .is_empty()
    );
    let source_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_memory_sources")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(source_count, 1);
    assert_fts_matches_memories(&pool).await;

    sqlx::query("DROP TRIGGER fail_memory_entity")
        .execute(&pool)
        .await
        .unwrap();
    let recovered = storage.agent_upsert_memory(&failing).await.unwrap();
    assert_ne!(recovered.id, baseline.id);
    assert_fts_matches_memories(&pool).await;
}

#[tokio::test]
async fn lists_recalls_deletes_and_resets_memories() {
    let (_temp, storage, pool) = test_storage().await;
    let user = storage
        .agent_upsert_memory(&candidate(
            AgentMemoryScope::User,
            "",
            AgentMemoryKind::Preference,
            "Use concise citations.",
        ))
        .await
        .unwrap();
    let paper_one = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-1",
            AgentMemoryKind::Fact,
            "Unique alpha memory.",
            1,
        ))
        .await
        .unwrap();
    let paper_two = storage
        .agent_upsert_memory(&paper_candidate(
            "paper-2",
            AgentMemoryKind::Fact,
            "Unique beta memory.",
            1,
        ))
        .await
        .unwrap();

    assert_eq!(
        storage
            .agent_list_memories(&AgentMemoryListQuery {
                scope: Some(AgentMemoryScope::User),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        storage
            .agent_list_memories(&AgentMemoryListQuery {
                scope: Some(AgentMemoryScope::Paper),
                scope_id: Some("paper-1".to_owned()),
                kind: Some(AgentMemoryKind::Fact),
                status: Some(AgentMemoryStatus::Active),
                limit: 10,
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );

    let recalled = storage
        .agent_record_memory_recall(&[paper_one.id.clone(), paper_two.id.clone()])
        .await
        .unwrap();
    assert_eq!(recalled, 2);
    let paper_one = storage
        .agent_get_memory(&paper_one.id)
        .await
        .unwrap()
        .unwrap();
    assert!(paper_one.last_recalled_at.is_some());

    assert!(storage.agent_delete_memory(&user.id).await.unwrap());
    assert!(!storage.agent_delete_memory(&user.id).await.unwrap());
    assert!(
        storage
            .agent_search_memories(&search_query("concise citations"))
            .await
            .unwrap()
            .is_empty()
    );

    let reset = storage
        .agent_reset_memories(Some(AgentMemoryScope::Paper), Some("paper-1"))
        .await
        .unwrap();
    assert_eq!(reset, 1);
    assert!(
        storage
            .agent_get_memory(&paper_two.id)
            .await
            .unwrap()
            .is_some()
    );
    let reset_all = storage.agent_reset_memories(None, None).await.unwrap();
    assert_eq!(reset_all, 1);
    assert!(
        storage
            .agent_list_memories(&AgentMemoryListQuery::default())
            .await
            .unwrap()
            .is_empty()
    );
    assert_fts_matches_memories(&pool).await;
}
