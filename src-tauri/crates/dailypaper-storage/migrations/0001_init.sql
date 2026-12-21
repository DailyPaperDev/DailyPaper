CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS journals (
    name TEXT PRIMARY KEY NOT NULL,
    tier TEXT NOT NULL CHECK (tier IN ('core', 'extended', 'flagship')),
    position INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS runs (
    date TEXT PRIMARY KEY NOT NULL,
    label TEXT NOT NULL,
    run_at TEXT NOT NULL,
    window_start TEXT NOT NULL,
    window_end TEXT NOT NULL,
    window_label TEXT NOT NULL,
    summary TEXT NOT NULL,
    conclusion TEXT NOT NULL,
    sources_note TEXT NOT NULL,
    checked_journals_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS papers (
    id TEXT PRIMARY KEY NOT NULL,
    run_date TEXT NOT NULL REFERENCES runs(date),
    position INTEGER NOT NULL,
    published TEXT NOT NULL,
    journal TEXT NOT NULL REFERENCES journals(name),
    journal_group TEXT NOT NULL CHECK (journal_group IN ('core', 'extended')),
    title TEXT NOT NULL,
    short_title TEXT,
    doi TEXT COLLATE NOCASE NOT NULL UNIQUE,
    method TEXT NOT NULL,
    contribution TEXT NOT NULL,
    data_code TEXT NOT NULL,
    availability TEXT NOT NULL CHECK (availability IN ('verified', 'partial', 'unverified')),
    links_json TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    abstract TEXT,
    pool_only BOOLEAN NOT NULL DEFAULT 0,
    pdf_url TEXT,
    oa_url TEXT,
    pdf_checked_at TEXT,
    pool_added_at TEXT,
    abstract_zh TEXT,
    translated_at TEXT,
    translation_model TEXT
);

CREATE TABLE IF NOT EXISTS keywords (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    normalized TEXT NOT NULL UNIQUE CHECK (length(normalized) > 0)
);

CREATE TABLE IF NOT EXISTS paper_keywords (
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    keyword_id INTEGER NOT NULL REFERENCES keywords(id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0),
    PRIMARY KEY (paper_id, keyword_id)
);
CREATE INDEX IF NOT EXISTS ix_paper_keywords_keyword_id ON paper_keywords(keyword_id);

CREATE TABLE IF NOT EXISTS feedback (
    paper_id TEXT PRIMARY KEY NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    rating INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 5),
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS rating_archives (
    id TEXT PRIMARY KEY NOT NULL,
    label TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'manual',
    count INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    ratings_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recommendation_profile (
    id TEXT PRIMARY KEY NOT NULL,
    keywords_json TEXT NOT NULL DEFAULT '[]',
    description TEXT NOT NULL DEFAULT '',
    ai_enabled BOOLEAN NOT NULL DEFAULT 0,
    ai_keywords_json TEXT NOT NULL DEFAULT '[]',
    ai_summary TEXT NOT NULL DEFAULT '',
    ai_model TEXT,
    ai_updated_at TEXT,
    ai_error TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS daily_recommendations (
    recommend_date TEXT PRIMARY KEY NOT NULL,
    created_at TEXT NOT NULL,
    pool_count INTEGER NOT NULL,
    target_size INTEGER NOT NULL,
    recommended_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS favorites (
    paper_id TEXT PRIMARY KEY NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    folder TEXT NOT NULL DEFAULT '待精读',
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS local_pdfs (
    paper_id TEXT PRIMARY KEY NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    file_name TEXT NOT NULL,
    source_url TEXT NOT NULL,
    downloaded_at TEXT NOT NULL,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'ready' CHECK (status IN ('ready', 'failed')),
    error TEXT
);

CREATE TABLE IF NOT EXISTS pdf_annotations (
    id TEXT PRIMARY KEY NOT NULL,
    paper_id TEXT NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    page_index INTEGER NOT NULL CHECK (page_index >= 0),
    kind TEXT NOT NULL CHECK (kind IN ('highlight', 'underline', 'strikeout')),
    color TEXT NOT NULL CHECK (length(color) = 7),
    quads_json TEXT NOT NULL,
    quote TEXT NOT NULL DEFAULT '',
    prefix TEXT NOT NULL DEFAULT '',
    suffix TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_pdf_annotations_paper_id ON pdf_annotations(paper_id);

CREATE TABLE IF NOT EXISTS ai_providers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    provider_type TEXT NOT NULL DEFAULT 'openai-compatible'
        CHECK (provider_type IN ('openai-compatible', 'anthropic', 'gemini')),
    base_url TEXT NOT NULL,
    model TEXT NOT NULL,
    api_key TEXT NOT NULL DEFAULT '',
    is_default BOOLEAN NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS paper_insights (
    paper_id TEXT PRIMARY KEY NOT NULL REFERENCES papers(id) ON DELETE CASCADE,
    method_generated_at TEXT,
    contribution_generated_at TEXT,
    model TEXT,
    supplementary_url TEXT
);

INSERT OR IGNORE INTO meta (key, value) VALUES
    ('title', 'DailyPaper'),
    ('subtitle', '本地论文推荐与阅读跟踪'),
    ('description', '从公开文献来源采集论文，按个人兴趣组织阅读。'),
    ('timezone', 'Asia/Shanghai'),
    ('schedule', '每日 06:00'),
    ('updatedAt', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));
