ALTER TABLE ai_providers RENAME TO ai_providers_legacy_types;

CREATE TABLE ai_providers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    provider_type TEXT NOT NULL DEFAULT 'openai-compatible'
        CHECK (provider_type IN ('openai-compatible', 'openai-completions', 'anthropic', 'gemini')),
    base_url TEXT NOT NULL,
    model TEXT NOT NULL,
    api_key TEXT NOT NULL DEFAULT '',
    is_default BOOLEAN NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    models_json TEXT NOT NULL DEFAULT '[]'
);

INSERT INTO ai_providers (
    id, name, provider_type, base_url, model, api_key, is_default,
    created_at, updated_at, models_json
)
SELECT
    id, name, provider_type, base_url, model, api_key, is_default,
    created_at, updated_at, models_json
FROM ai_providers_legacy_types;

DROP TABLE ai_providers_legacy_types;
