CREATE TABLE IF NOT EXISTS library_collections (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) > 0),
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (length(name) > 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS library_collection_papers (
    collection_id TEXT NOT NULL REFERENCES library_collections(id) ON DELETE CASCADE,
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    PRIMARY KEY (collection_id, paper_id)
);
CREATE INDEX IF NOT EXISTS ix_library_collection_papers_paper_id
    ON library_collection_papers(paper_id);

CREATE TABLE IF NOT EXISTS library_tags (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) > 0),
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (length(name) > 0),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS library_paper_tags (
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES library_tags(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    PRIMARY KEY (paper_id, tag_id)
);
CREATE INDEX IF NOT EXISTS ix_library_paper_tags_tag_id
    ON library_paper_tags(tag_id);

CREATE TABLE IF NOT EXISTS library_attachments (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) > 0),
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    file_name TEXT NOT NULL UNIQUE CHECK (length(file_name) > 0),
    display_name TEXT NOT NULL CHECK (length(display_name) > 0),
    source_url TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL DEFAULT 'uploaded'
        CHECK (kind IN ('uploaded', 'downloaded')),
    size_bytes INTEGER NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),
    page_count INTEGER CHECK (page_count IS NULL OR page_count >= 0),
    added_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_library_attachments_paper_id
    ON library_attachments(paper_id);
