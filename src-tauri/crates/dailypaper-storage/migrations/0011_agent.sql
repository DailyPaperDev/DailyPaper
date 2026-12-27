ALTER TABLE pdf_annotations ADD COLUMN attachment_id TEXT;
ALTER TABLE pdf_annotations ADD COLUMN source TEXT NOT NULL DEFAULT 'user'
    CHECK (source IN ('user', 'agent'));
ALTER TABLE pdf_annotations ADD COLUMN status TEXT NOT NULL DEFAULT 'confirmed'
    CHECK (status IN ('pending', 'confirmed', 'discarded'));
ALTER TABLE pdf_annotations ADD COLUMN conversation_id TEXT;
ALTER TABLE pdf_annotations ADD COLUMN run_id TEXT;
ALTER TABLE pdf_annotations ADD COLUMN tool_call_id TEXT;

CREATE INDEX IF NOT EXISTS ix_pdf_annotations_paper_attachment
    ON pdf_annotations(paper_id, attachment_id);
CREATE INDEX IF NOT EXISTS ix_pdf_annotations_paper_source_status
    ON pdf_annotations(paper_id, source, status);
CREATE INDEX IF NOT EXISTS ix_pdf_annotations_conversation_id
    ON pdf_annotations(conversation_id);

CREATE TABLE IF NOT EXISTS agent_conversations (
    conversation_id TEXT PRIMARY KEY NOT NULL,
    paper_id TEXT,
    attachment_id TEXT,
    title TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    message_count INTEGER NOT NULL DEFAULT 0 CHECK (message_count >= 0),
    compacted_at TEXT
);
CREATE INDEX IF NOT EXISTS ix_agent_conversations_paper_updated
    ON agent_conversations(paper_id, updated_at);

CREATE TABLE IF NOT EXISTS agent_message_index (
    conversation_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    role TEXT NOT NULL,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (conversation_id, message_id)
);
CREATE INDEX IF NOT EXISTS ix_agent_message_index_conversation_id
    ON agent_message_index(conversation_id);

CREATE VIRTUAL TABLE IF NOT EXISTS agent_message_fts USING fts5(
    conversation_id UNINDEXED,
    message_id UNINDEXED,
    role UNINDEXED,
    text,
    tokenize='unicode61'
);
