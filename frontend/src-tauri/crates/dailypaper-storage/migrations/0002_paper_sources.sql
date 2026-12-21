CREATE TABLE IF NOT EXISTS paper_sources (
    paper_id TEXT NOT NULL CHECK (length(paper_id) > 0) REFERENCES papers(id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (length(source) > 0),
    source_id TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    published TEXT NOT NULL DEFAULT '',
    journal TEXT NOT NULL DEFAULT '',
    issn TEXT NOT NULL DEFAULT '',
    authors_json TEXT NOT NULL DEFAULT '[]',
    keywords_json TEXT NOT NULL DEFAULT '[]',
    extra_json TEXT NOT NULL DEFAULT '{}',
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (paper_id, source, source_id)
);

CREATE INDEX IF NOT EXISTS ix_paper_sources_source_id
    ON paper_sources(source, source_id);
