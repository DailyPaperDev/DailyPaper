-- Long-term agent memory. The unicode61 word index is always available because
-- FTS5 is already required by agent_message_fts. The trigram index depends on
-- the SQLite build and is created at runtime after probing tokenizer support.

CREATE TABLE IF NOT EXISTS agent_memories (
    id TEXT PRIMARY KEY NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('user', 'paper', 'conversation')),
    scope_id TEXT NOT NULL CHECK (length(trim(scope_id)) > 0),
    kind TEXT NOT NULL CHECK (
        kind IN ('fact', 'decision', 'preference', 'question', 'summary', 'entity')
    ),
    text TEXT NOT NULL CHECK (length(trim(text)) > 0),
    normalized_text TEXT NOT NULL CHECK (length(trim(normalized_text)) > 0),
    fingerprint TEXT NOT NULL CHECK (length(fingerprint) = 40),
    importance REAL NOT NULL DEFAULT 0.5 CHECK (importance >= 0.0 AND importance <= 1.0),
    confidence REAL NOT NULL DEFAULT 0.5 CHECK (confidence >= 0.0 AND confidence <= 1.0),
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'superseded', 'archived')),
    conflict BOOLEAN NOT NULL DEFAULT 0 CHECK (conflict IN (0, 1)),
    source_count INTEGER NOT NULL DEFAULT 0 CHECK (source_count >= 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    last_recalled_at TEXT,
    superseded_by TEXT,
    metadata_json TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS ix_agent_memories_scope_status
    ON agent_memories(scope, scope_id, status, updated_at DESC);
CREATE INDEX IF NOT EXISTS ix_agent_memories_lookup
    ON agent_memories(scope, scope_id, kind, fingerprint);
CREATE INDEX IF NOT EXISTS ix_agent_memories_kind_updated
    ON agent_memories(kind, updated_at DESC);
CREATE INDEX IF NOT EXISTS ix_agent_memories_last_recalled
    ON agent_memories(last_recalled_at);

CREATE TABLE IF NOT EXISTS agent_memory_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    memory_id TEXT NOT NULL REFERENCES agent_memories(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (
        kind IN (
            'paper_page', 'paper_section', 'figure', 'attachment_page',
            'annotation', 'message', 'compaction', 'web'
        )
    ),
    source_key TEXT NOT NULL CHECK (length(source_key) = 40),
    paper_id TEXT,
    conversation_id TEXT,
    run_id TEXT,
    message_id TEXT,
    attachment_id TEXT,
    source_id TEXT,
    page_index INTEGER CHECK (page_index IS NULL OR page_index >= 0),
    section TEXT,
    locator TEXT,
    quote TEXT,
    url TEXT,
    created_at TEXT NOT NULL,
    UNIQUE (memory_id, source_key)
);

CREATE INDEX IF NOT EXISTS ix_agent_memory_sources_memory
    ON agent_memory_sources(memory_id, id);
CREATE INDEX IF NOT EXISTS ix_agent_memory_sources_paper
    ON agent_memory_sources(paper_id, memory_id);
CREATE INDEX IF NOT EXISTS ix_agent_memory_sources_conversation
    ON agent_memory_sources(conversation_id, memory_id);
CREATE INDEX IF NOT EXISTS ix_agent_memory_sources_kind
    ON agent_memory_sources(kind, paper_id);

CREATE TABLE IF NOT EXISTS agent_memory_entities (
    memory_id TEXT NOT NULL REFERENCES agent_memories(id) ON DELETE CASCADE,
    entity TEXT NOT NULL CHECK (length(trim(entity)) > 0),
    normalized_entity TEXT NOT NULL CHECK (length(trim(normalized_entity)) > 0),
    created_at TEXT NOT NULL,
    PRIMARY KEY (memory_id, normalized_entity)
);

CREATE INDEX IF NOT EXISTS ix_agent_memory_entities_normalized
    ON agent_memory_entities(normalized_entity, memory_id);

CREATE VIRTUAL TABLE IF NOT EXISTS agent_memory_fts_word USING fts5(
    normalized_text,
    content='agent_memories',
    content_rowid='rowid',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_ai
AFTER INSERT ON agent_memories
BEGIN
    INSERT INTO agent_memory_fts_word(rowid, normalized_text)
    VALUES (new.rowid, new.normalized_text);
END;

CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_ad
AFTER DELETE ON agent_memories
BEGIN
    INSERT INTO agent_memory_fts_word(agent_memory_fts_word, rowid, normalized_text)
    VALUES ('delete', old.rowid, old.normalized_text);
END;

CREATE TRIGGER IF NOT EXISTS agent_memories_fts_word_au
AFTER UPDATE OF normalized_text ON agent_memories
BEGIN
    INSERT INTO agent_memory_fts_word(agent_memory_fts_word, rowid, normalized_text)
    VALUES ('delete', old.rowid, old.normalized_text);
    INSERT INTO agent_memory_fts_word(rowid, normalized_text)
    VALUES (new.rowid, new.normalized_text);
END;

-- Keep conversation deletion consistent even when the storage layer calls the
-- existing agent_delete_conversation implementation directly.
CREATE TRIGGER IF NOT EXISTS agent_conversations_memory_cleanup
AFTER DELETE ON agent_conversations
BEGIN
    DELETE FROM agent_memories
    WHERE scope = 'conversation' AND scope_id = old.conversation_id;

    DELETE FROM agent_memory_sources
    WHERE conversation_id = old.conversation_id;

    UPDATE agent_memories
    SET source_count = (
            SELECT COUNT(*) FROM agent_memory_sources AS source
            WHERE source.memory_id = agent_memories.id
        ),
        status = CASE
            WHEN scope = 'paper' AND (
                SELECT COUNT(*) FROM agent_memory_sources AS source
                WHERE source.memory_id = agent_memories.id
            ) = 0 AND status = 'active' THEN 'archived'
            ELSE status
        END,
        updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
    WHERE source_count <> (
            SELECT COUNT(*) FROM agent_memory_sources AS source
            WHERE source.memory_id = agent_memories.id
      );
END;
