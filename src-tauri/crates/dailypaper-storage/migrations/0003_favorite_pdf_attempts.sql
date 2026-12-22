CREATE TABLE IF NOT EXISTS favorite_pdf_attempts (
    paper_id TEXT NOT NULL PRIMARY KEY CHECK (length(paper_id) > 0) REFERENCES papers(id) ON DELETE CASCADE,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_error TEXT,
    last_attempt_at TEXT
);
