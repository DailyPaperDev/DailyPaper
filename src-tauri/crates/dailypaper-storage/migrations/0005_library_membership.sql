CREATE TABLE IF NOT EXISTS library_papers (
    paper_id TEXT NOT NULL PRIMARY KEY REFERENCES papers(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_library_papers_added_at
    ON library_papers(added_at);

INSERT OR IGNORE INTO library_papers (paper_id, added_at)
SELECT p.id, COALESCE(NULLIF(p.pool_added_at, ''), p.run_date)
FROM papers p
WHERE p.data_code = '文献库导入，尚未核实数据或代码。';

INSERT OR IGNORE INTO library_papers (paper_id, added_at)
SELECT paper_id, MIN(added_at) FROM library_attachments GROUP BY paper_id;

INSERT OR IGNORE INTO library_papers (paper_id, added_at)
SELECT paper_id, MIN(added_at) FROM library_collection_papers GROUP BY paper_id;

INSERT OR IGNORE INTO library_papers (paper_id, added_at)
SELECT paper_id, MIN(added_at) FROM library_paper_tags GROUP BY paper_id;
