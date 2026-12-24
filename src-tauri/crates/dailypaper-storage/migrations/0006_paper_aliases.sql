CREATE TABLE IF NOT EXISTS paper_aliases (
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    alias_type TEXT NOT NULL CHECK (alias_type IN ('doi', 'title')),
    alias_key TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (paper_id, alias_type, alias_key)
);

CREATE INDEX IF NOT EXISTS ix_paper_aliases_lookup
    ON paper_aliases(alias_type, alias_key);
