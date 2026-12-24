CREATE TABLE IF NOT EXISTS library_trash (
    paper_id TEXT PRIMARY KEY NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    deleted_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_library_trash_deleted_at
    ON library_trash(deleted_at);
