mod support;

use tempfile::tempdir;

use dailypaper_storage::{
    AiProviderModelSpec, AiProviderPatch, DEFAULT_AI_BASE_URL, DEFAULT_AI_MODEL,
    LEGACY_AI_PROVIDER_NAME, Storage, StorageError,
};

async fn new_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

async fn legacy_key(pool: &sqlx::SqlitePool) -> Option<String> {
    sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'opencode_go_api_key'")
        .fetch_optional(pool)
        .await
        .unwrap()
}

fn create_patch(name: &str, key: &str, is_default: bool) -> AiProviderPatch {
    AiProviderPatch {
        name: Some(name.to_owned()),
        provider_type: Some("openai-compatible".to_owned()),
        base_url: Some("https://api.example.com/v1/".to_owned()),
        model: Some("model-x".to_owned()),
        models: None,
        api_key: Some(key.to_owned()),
        is_default: Some(is_default),
        clear_api_key: None,
        model_specs: None,
    }
}

fn model_spec(
    id: &str,
    context_window: Option<u32>,
    max_output_tokens: Option<u32>,
) -> AiProviderModelSpec {
    AiProviderModelSpec {
        id: id.to_owned(),
        context_window,
        max_output_tokens,
    }
}

#[tokio::test]
async fn migrates_legacy_key_once_without_leaking_plaintext() {
    let (_temp, storage, pool) = new_storage().await;
    sqlx::query("INSERT INTO app_settings (key, value) VALUES ('opencode_go_api_key', '  sk-legacy-9999  ')")
        .execute(&pool)
        .await
        .unwrap();

    assert!(storage.migrate_legacy_ai_provider().await.unwrap());
    assert!(!storage.migrate_legacy_ai_provider().await.unwrap());
    let state = storage.list_ai_providers().await.unwrap();
    assert_eq!(state.providers.len(), 1);
    assert_eq!(
        state.default_id.as_deref(),
        Some(state.providers[0].id.as_str())
    );
    assert!(state.configured);
    let provider = &state.providers[0];
    assert_eq!(provider.name, LEGACY_AI_PROVIDER_NAME);
    assert_eq!(provider.provider_type, "openai-compatible");
    assert_eq!(provider.base_url, DEFAULT_AI_BASE_URL);
    assert_eq!(provider.model, DEFAULT_AI_MODEL);
    assert_eq!(provider.api_key_hint, "…9999");
    assert!(provider.configured);
    assert!(provider.is_default);
    assert!(!provider.created_at.is_empty());
    assert_eq!(provider.created_at, provider.updated_at);

    let serialized = serde_json::to_string(&state).unwrap();
    assert!(!serialized.contains("sk-legacy-9999"));
    let active = storage.get_active_ai_provider().await.unwrap().unwrap();
    assert_eq!(active.api_key, "sk-legacy-9999");
    let debug = format!("{active:?}");
    assert!(!debug.contains("sk-legacy-9999"));
    assert!(debug.contains("<redacted>"));
    assert_eq!(format!("{active:?}").matches("<redacted>").count(), 1);

    let legacy = storage.legacy_ai_settings().await.unwrap();
    assert!(legacy.configured);
    assert_eq!(legacy.api_key_hint, "…9999");
    assert_eq!(legacy.base_url, DEFAULT_AI_BASE_URL);
    assert_eq!(legacy.model, DEFAULT_AI_MODEL);
    assert_eq!(
        legacy_key(&pool).await.as_deref(),
        Some("  sk-legacy-9999  ")
    );
}

#[tokio::test]
async fn creates_without_legacy_key_and_validates_inputs() {
    let (_temp, storage, pool) = new_storage().await;
    let state = storage.list_ai_providers().await.unwrap();
    assert_eq!(state.providers.len(), 1);
    assert!(!state.providers[0].configured);
    assert_eq!(state.providers[0].api_key_hint, "");
    assert!(state.default_id.is_some());
    assert_eq!(legacy_key(&pool).await, None);
    let legacy = storage.legacy_ai_settings().await.unwrap();
    assert!(!legacy.configured);
    assert_eq!(legacy.api_key_hint, "");

    let err = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("  ".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(err, StorageError::InvalidValue(message) if message == "名称 不能为空"));

    let err = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("n".to_owned()),
            provider_type: Some("unknown".to_owned()),
            base_url: Some("https://example.com".to_owned()),
            model: Some("m".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(
        matches!(err, StorageError::InvalidValue(message) if message == "不支持的 provider 类型：unknown")
    );

    for bad_url in [" ", "ftp://example.com", "https://"] {
        let err = storage
            .create_ai_provider(AiProviderPatch {
                name: Some("n".to_owned()),
                provider_type: Some("openai-compatible".to_owned()),
                base_url: Some(bad_url.to_owned()),
                model: Some("m".to_owned()),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(matches!(err, StorageError::InvalidValue(message) if message.contains("Base URL")));
    }

    let err = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("n".to_owned()),
            base_url: Some("https://example.com".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(err, StorageError::InvalidValue(message) if message == "模型 不能为空"));

    let err = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("n".repeat(301)),
            base_url: Some("https://example.com".to_owned()),
            model: Some("m".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(err, StorageError::InvalidValue(message) if message == "名称 过长"));

    let too_long_url = format!("https://example.com/{}", "a".repeat(2000));
    let err = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("n".to_owned()),
            base_url: Some(too_long_url),
            model: Some("m".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(err, StorageError::InvalidValue(message) if message == "Base URL 过长"));

    let short_key = storage
        .create_ai_provider(AiProviderPatch {
            name: Some(" Short ".to_owned()),
            base_url: Some(" https://api.example.com/v1// ".to_owned()),
            model: Some(" model ".to_owned()),
            api_key: Some("abcd".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(short_key.name, "Short");
    assert_eq!(short_key.provider_type, "openai-compatible");
    assert_eq!(short_key.base_url, "https://api.example.com/v1");
    assert_eq!(short_key.model, "model");
    assert_eq!(short_key.api_key_hint, "已配置");
    assert!(short_key.configured);
    assert!(!short_key.is_default, "existing default stays default");

    for action in ["get_private", "update", "set_default", "delete"] {
        let result = match action {
            "get_private" => storage.get_private_ai_provider("missing").await.map(|_| ()),
            "update" => storage
                .update_ai_provider("missing", AiProviderPatch::default())
                .await
                .map(|_| ()),
            "set_default" => storage.set_default_ai_provider("missing").await.map(|_| ()),
            _ => storage.delete_ai_provider("missing").await.map(|_| ()),
        };
        assert!(matches!(
            result,
            Err(StorageError::InvalidValue(message)) if message == "provider 不存在"
        ));
    }
}

#[tokio::test]
async fn switches_defaults_updates_keys_deletes_and_syncs_legacy_setting() {
    let (_temp, storage, pool) = new_storage().await;
    sqlx::query(
        "INSERT INTO app_settings (key, value) VALUES ('opencode_go_api_key', 'sk-legacy-9999')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let initial = storage.list_ai_providers().await.unwrap();
    let legacy_id = initial.providers[0].id.clone();

    let created = storage
        .create_ai_provider(create_patch("OpenAI", "sk-new-1111", true))
        .await
        .unwrap();
    assert!(created.is_default);
    assert_eq!(created.api_key_hint, "…1111");
    assert_eq!(created.base_url, "https://api.example.com/v1");
    assert_eq!(
        storage
            .get_active_ai_provider()
            .await
            .unwrap()
            .unwrap()
            .api_key,
        "sk-new-1111"
    );
    assert_eq!(legacy_key(&pool).await.as_deref(), Some("sk-new-1111"));

    let state = storage.list_ai_providers().await.unwrap();
    assert_eq!(state.default_id.as_deref(), Some(created.id.as_str()));
    assert_eq!(state.providers.len(), 2);
    assert_eq!(
        state
            .providers
            .iter()
            .filter(|provider| provider.is_default)
            .count(),
        1
    );

    let second = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Claude".to_owned()),
            provider_type: Some("anthropic".to_owned()),
            base_url: Some("https://api.anthropic.com".to_owned()),
            model: Some("claude-3".to_owned()),
            api_key: Some("sk-anthropic-2222".to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(!second.is_default);
    assert_eq!(second.provider_type, "anthropic");

    let switched = storage.set_default_ai_provider(&legacy_id).await.unwrap();
    assert_eq!(switched.default_id.as_deref(), Some(legacy_id.as_str()));
    assert_eq!(legacy_key(&pool).await.as_deref(), Some("sk-legacy-9999"));
    assert_eq!(
        storage
            .get_active_ai_provider()
            .await
            .unwrap()
            .unwrap()
            .api_key,
        "sk-legacy-9999"
    );

    let kept = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                api_key: Some(String::new()),
                model: Some("gpt-4o".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(kept.model, "gpt-4o");
    assert!(kept.configured);
    assert_eq!(
        storage
            .get_private_ai_provider(&created.id)
            .await
            .unwrap()
            .api_key,
        "sk-new-1111"
    );

    let cleared = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                clear_api_key: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(!cleared.configured);
    assert_eq!(cleared.api_key_hint, "");

    let promoted = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                is_default: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(promoted.is_default);
    assert_eq!(
        legacy_key(&pool).await,
        None,
        "empty default key removes legacy row"
    );

    let legacy_settings = storage.legacy_ai_settings().await.unwrap();
    assert!(!legacy_settings.configured);
    assert_eq!(legacy_settings.base_url, "https://api.example.com/v1");
    assert_eq!(legacy_settings.model, "gpt-4o");

    let updated = storage
        .update_legacy_ai_settings(Some("  sk-restored-3333  "), false)
        .await
        .unwrap();
    assert!(updated.configured);
    assert_eq!(updated.api_key_hint, "…3333");
    assert_eq!(legacy_key(&pool).await.as_deref(), Some("sk-restored-3333"));
    assert!(matches!(
        storage.update_legacy_ai_settings(Some("   "), false).await,
        Err(StorageError::InvalidValue(message)) if message == "API Key 不能为空"
    ));
    assert!(matches!(
        storage.update_legacy_ai_settings(None, false).await,
        Err(StorageError::InvalidValue(message)) if message == "缺少 apiKey；清空请传 clear=true"
    ));
    let cleared_legacy = storage.update_legacy_ai_settings(None, true).await.unwrap();
    assert!(!cleared_legacy.configured);
    assert_eq!(legacy_key(&pool).await, None);

    let after_delete = storage.delete_ai_provider(&second.id).await.unwrap();
    assert_eq!(after_delete.providers.len(), 2);
    assert_eq!(
        after_delete.default_id.as_deref(),
        Some(created.id.as_str())
    );

    let delete_default = storage.delete_ai_provider(&created.id).await.unwrap();
    assert_eq!(delete_default.providers.len(), 1);
    assert_eq!(
        delete_default.default_id.as_deref(),
        Some(legacy_id.as_str())
    );
    assert!(delete_default.providers[0].is_default);
    assert_eq!(
        legacy_key(&pool).await.as_deref(),
        Some("sk-legacy-9999"),
        "fallback default mirrors its key into the legacy setting"
    );

    let remaining_id = delete_default.providers[0].id.clone();
    let recreated = storage.delete_ai_provider(&remaining_id).await.unwrap();
    assert_eq!(recreated.providers.len(), 1);
    assert_eq!(recreated.providers[0].name, LEGACY_AI_PROVIDER_NAME);
    assert!(!recreated.providers[0].configured);
    assert!(recreated.providers[0].is_default);
    assert!(recreated.default_id.is_some());
    assert!(
        recreated.providers[0].id != remaining_id,
        "a fresh empty legacy provider replaces the deleted final provider"
    );
}

#[tokio::test]
async fn normalizes_multiple_models_and_keeps_the_primary_model_in_sync() {
    let (_temp, storage, pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Multi Model".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec![
                "  model-a  ".to_owned(),
                "model-x".to_owned(),
                "model-a".to_owned(),
                "   ".to_owned(),
                "model-b".to_owned(),
            ]),
            api_key: Some("sk-multi".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
            model_specs: None,
        })
        .await
        .unwrap();
    assert_eq!(created.models, vec!["model-a", "model-x", "model-b"]);

    let replaced = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                models: Some(vec!["model-c".to_owned(), "model-d".to_owned()]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(replaced.models, vec!["model-x", "model-c", "model-d"]);
    assert_eq!(replaced.model, "model-x");

    let primary_changed = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model: Some("model-d".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(primary_changed.model, "model-d");
    assert_eq!(primary_changed.models, vec!["model-d", "model-c"]);

    let stored_json: String =
        sqlx::query_scalar("SELECT models_json FROM ai_providers WHERE id = ?")
            .bind(&created.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored_json, "[\"model-d\",\"model-c\"]");

    let many_models = std::iter::once("model-d".to_owned())
        .chain((0..40).map(|index| format!("model-{index}")))
        .collect::<Vec<_>>();
    let updated = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                models: Some(many_models),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.models.len(), 41);
    assert!(updated.models.iter().any(|model| model == "model-d"));
}

#[tokio::test]
async fn falls_back_to_the_primary_model_for_legacy_empty_model_lists() {
    let (_temp, storage, pool) = new_storage().await;
    let created = storage
        .create_ai_provider(create_patch("Legacy Models", "sk-legacy-models", true))
        .await
        .unwrap();
    sqlx::query("UPDATE ai_providers SET models_json = '[]' WHERE id = ?")
        .bind(&created.id)
        .execute(&pool)
        .await
        .unwrap();

    let state = storage.list_ai_providers().await.unwrap();
    let provider = state
        .providers
        .iter()
        .find(|provider| provider.id == created.id)
        .unwrap();
    assert_eq!(provider.model, "model-x");
    assert_eq!(provider.models, vec!["model-x"]);
}

#[tokio::test]
async fn accepts_openai_completions_provider_type() {
    let (_temp, storage, _pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Completions".to_owned()),
            provider_type: Some("openai-completions".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            api_key: Some("sk-completions".to_owned()),
            is_default: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(created.provider_type, "openai-completions");

    let stored = storage.get_private_ai_provider(&created.id).await.unwrap();
    assert_eq!(stored.provider_type, "openai-completions");
}

#[tokio::test]
async fn migration_0014_preserves_provider_rows_and_allows_completions() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("legacy.db");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE ai_providers (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            provider_type TEXT NOT NULL DEFAULT 'openai-compatible'
                CHECK (provider_type IN ('openai-compatible', 'anthropic', 'gemini')),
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
        ) VALUES (
            'legacy', 'Legacy', 'openai-compatible', 'https://api.example.com/v1',
            'legacy-model', 'sk-legacy', 1, '2026-01-01T00:00:00Z',
            '2026-01-01T00:00:00Z', '[\"legacy-model\"]'
        );",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::raw_sql(include_str!(
        "../migrations/0014_ai_provider_completions.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let table_sql: String = sqlx::query_scalar(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'ai_providers'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(table_sql.contains("openai-completions"));
    let preserved: (String, String, String) = sqlx::query_as(
        "SELECT provider_type, api_key, models_json FROM ai_providers WHERE id = 'legacy'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(preserved.0, "openai-compatible");
    assert_eq!(preserved.1, "sk-legacy");
    assert_eq!(preserved.2, "[\"legacy-model\"]");

    sqlx::query(
        "INSERT INTO ai_providers (
            id, name, provider_type, base_url, model, api_key, is_default,
            created_at, updated_at, models_json
        ) VALUES (
            'completions', 'Completions', 'openai-completions', 'https://api.example.com/v1',
            'completion-model', 'sk-new', 0, '2026-01-01T00:00:00Z',
            '2026-01-01T00:00:00Z', '[\"completion-model\"]'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn migration_0015_adds_model_specs_json_with_empty_default() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("legacy-0014.db");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE ai_providers (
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
        ) VALUES (
            'legacy', 'Legacy', 'openai-compatible', 'https://api.example.com/v1',
            'legacy-model', 'sk-legacy', 1, '2026-01-01T00:00:00Z',
            '2026-01-01T00:00:00Z', '[\"legacy-model\"]'
        );",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::raw_sql(include_str!(
        "../migrations/0015_ai_provider_model_specs.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let column: (String, i64) = sqlx::query_as(
        "SELECT name, \"notnull\" FROM pragma_table_info('ai_providers') \
         WHERE name = 'model_specs_json'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column.0, "model_specs_json");
    assert_eq!(column.1, 1);

    let preserved: (String, String, String, String) = sqlx::query_as(
        "SELECT model, api_key, models_json, model_specs_json FROM ai_providers WHERE id = 'legacy'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(preserved.0, "legacy-model");
    assert_eq!(preserved.1, "sk-legacy");
    assert_eq!(preserved.2, "[\"legacy-model\"]");
    assert_eq!(preserved.3, "[]");

    sqlx::query(
        "INSERT INTO ai_providers (
            id, name, provider_type, base_url, model, api_key, is_default,
            created_at, updated_at, models_json
        ) VALUES (
            'fresh', 'Fresh', 'openai-compatible', 'https://api.example.com/v1',
            'fresh-model', '', 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '[]'
        )",
    )
    .execute(&pool)
    .await
    .unwrap();
    let default_specs: String =
        sqlx::query_scalar("SELECT model_specs_json FROM ai_providers WHERE id = 'fresh'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(default_specs, "[]");
}

#[tokio::test]
async fn migration_0015_failure_preserves_existing_provider_row() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("duplicate-model-specs.db");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE ai_providers (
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
        ) VALUES (
            'legacy', 'Legacy', 'openai-compatible', 'https://api.example.com/v1',
            'legacy-model', 'sk-legacy', 1, '2026-01-01T00:00:00Z',
            '2026-01-01T00:00:00Z', '[\"legacy-model\"]'
        );",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "ALTER TABLE ai_providers ADD COLUMN model_specs_json TEXT NOT NULL DEFAULT '[]'",
    )
    .execute(&pool)
    .await
    .unwrap();

    let result = sqlx::raw_sql(include_str!(
        "../migrations/0015_ai_provider_model_specs.sql"
    ))
    .execute(&pool)
    .await;
    assert!(result.is_err());

    use sqlx::Row;
    let preserved = sqlx::query(
        "SELECT id, name, provider_type, base_url, model, api_key, is_default, \
         created_at, updated_at, models_json FROM ai_providers WHERE id = 'legacy'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(preserved.get::<String, _>("id"), "legacy");
    assert_eq!(preserved.get::<String, _>("name"), "Legacy");
    assert_eq!(
        preserved.get::<String, _>("provider_type"),
        "openai-compatible"
    );
    assert_eq!(
        preserved.get::<String, _>("base_url"),
        "https://api.example.com/v1"
    );
    assert_eq!(preserved.get::<String, _>("model"), "legacy-model");
    assert_eq!(preserved.get::<String, _>("api_key"), "sk-legacy");
    assert!(preserved.get::<bool, _>("is_default"));
    assert_eq!(
        preserved.get::<String, _>("created_at"),
        "2026-01-01T00:00:00Z"
    );
    assert_eq!(
        preserved.get::<String, _>("updated_at"),
        "2026-01-01T00:00:00Z"
    );
    assert_eq!(
        preserved.get::<String, _>("models_json"),
        "[\"legacy-model\"]"
    );
}

#[tokio::test]
async fn persists_model_specs_through_create_list_and_secret_reads() {
    let (_temp, storage, pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Specs".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
            model_specs: Some(vec![
                model_spec(" model-x ", Some(128_000), Some(8_192)),
                model_spec("model-a", Some(64_000), None),
            ]),
            api_key: Some("sk-specs-1234".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .unwrap();

    assert_eq!(created.models, vec!["model-x", "model-a", "model-b"]);
    assert_eq!(
        created.model_specs,
        vec![
            model_spec("model-x", Some(128_000), Some(8_192)),
            model_spec("model-a", Some(64_000), None),
        ]
    );

    let stored_json: String =
        sqlx::query_scalar("SELECT model_specs_json FROM ai_providers WHERE id = ?")
            .bind(&created.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let stored: serde_json::Value = serde_json::from_str(&stored_json).unwrap();
    assert_eq!(
        stored,
        serde_json::json!([
            {"id": "model-x", "contextWindow": 128000, "maxOutputTokens": 8192},
            {"id": "model-a", "contextWindow": 64000}
        ])
    );

    let state = storage.list_ai_providers().await.unwrap();
    let listed = state
        .providers
        .iter()
        .find(|provider| provider.id == created.id)
        .unwrap();
    assert_eq!(listed.model_specs, created.model_specs);

    let secret = storage.get_private_ai_provider(&created.id).await.unwrap();
    assert_eq!(secret.model_specs, created.model_specs);
    assert_eq!(secret.models, created.models);

    let active = storage.get_active_ai_provider().await.unwrap().unwrap();
    assert_eq!(active.model_specs, created.model_specs);

    let debug = format!("{secret:?}");
    assert!(!debug.contains("sk-specs-1234"));
    assert!(debug.contains("<redacted>"));
    assert!(debug.contains("model_specs"));
}

#[tokio::test]
async fn validates_model_spec_limits_and_rejects_unknown_models() {
    let (_temp, storage, _pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Validation".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
            api_key: Some("sk-validation".to_owned()),
            is_default: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(created.model_specs.is_empty());

    async fn update_specs(
        storage: &Storage,
        provider_id: &str,
        specs: Vec<AiProviderModelSpec>,
    ) -> Result<dailypaper_storage::AiProviderPublic, StorageError> {
        storage
            .update_ai_provider(
                provider_id,
                AiProviderPatch {
                    model_specs: Some(specs),
                    ..Default::default()
                },
            )
            .await
    }

    let error = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Empty Spec Id".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            model_specs: Some(vec![model_spec("  ", Some(1_024), None)]),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(
        matches!(error, StorageError::InvalidValue(message) if message == "模型配置的模型 ID 不能为空")
    );

    let error = update_specs(
        &storage,
        &created.id,
        vec![model_spec("model-gone", Some(1_024), None)],
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, StorageError::InvalidValue(message) if message.contains("未知模型") && message.contains("model-gone"))
    );

    let error = update_specs(
        &storage,
        &created.id,
        vec![model_spec("model-x", Some(0), None)],
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, StorageError::InvalidValue(message) if message.contains("上下文长度必须大于 0"))
    );

    let error = update_specs(
        &storage,
        &created.id,
        vec![model_spec("model-x", None, Some(0))],
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, StorageError::InvalidValue(message) if message.contains("最大输出长度必须大于 0"))
    );

    for (context_window, max_output_tokens) in [(4_096, 4_096), (4_096, 8_192)] {
        let error = update_specs(
            &storage,
            &created.id,
            vec![model_spec(
                "model-x",
                Some(context_window),
                Some(max_output_tokens),
            )],
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, StorageError::InvalidValue(message) if message.contains("最大输出长度必须小于上下文长度"))
        );
    }

    let many_models = ["model-x", "model-a", "model-b"]
        .into_iter()
        .map(str::to_owned)
        .chain((0..40).map(|index| format!("model-{index}")))
        .collect::<Vec<_>>();
    let with_many_models = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                models: Some(many_models.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(with_many_models.models.len(), 43);
    let many_specs = many_models
        .iter()
        .map(|model| model_spec(model, Some(1_024), None))
        .collect::<Vec<_>>();
    let with_many_specs = update_specs(&storage, &created.id, many_specs)
        .await
        .unwrap();
    assert_eq!(with_many_specs.model_specs.len(), 43);

    let deduped = update_specs(
        &storage,
        &created.id,
        vec![
            model_spec("model-a", Some(64_000), None),
            model_spec(" model-a ", Some(128_000), Some(8_192)),
            model_spec("model-b", None, Some(2_048)),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        deduped.model_specs,
        vec![
            model_spec("model-a", Some(64_000), None),
            model_spec("model-b", None, Some(2_048)),
        ]
    );
}

#[tokio::test]
async fn updates_model_specs_when_models_are_removed_or_renamed() {
    let (_temp, storage, _pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Rename".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
            model_specs: Some(vec![
                model_spec("model-x", Some(128_000), Some(8_192)),
                model_spec("model-a", Some(64_000), None),
                model_spec("model-b", None, Some(2_048)),
            ]),
            api_key: Some("sk-rename".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .unwrap();

    let updated = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                name: Some("Renamed".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.model_specs, created.model_specs);

    let removed = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                models: Some(vec!["model-x".to_owned(), "model-a".to_owned()]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(removed.models, vec!["model-x", "model-a"]);
    assert_eq!(
        removed.model_specs,
        vec![
            model_spec("model-x", Some(128_000), Some(8_192)),
            model_spec("model-a", Some(64_000), None),
        ]
    );

    let renamed = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model: Some("model-y".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.models, vec!["model-y", "model-a"]);
    assert_eq!(
        renamed.model_specs,
        vec![
            model_spec("model-y", Some(128_000), Some(8_192)),
            model_spec("model-a", Some(64_000), None),
        ]
    );
    let stored = storage.get_private_ai_provider(&created.id).await.unwrap();
    assert_eq!(stored.model_specs, renamed.model_specs);

    let error = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model_specs: Some(vec![model_spec("model-z", Some(128_000), None)]),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::InvalidValue(message) if message.contains("未知模型")));
    let unchanged = storage.get_private_ai_provider(&created.id).await.unwrap();
    assert_eq!(unchanged.model_specs, renamed.model_specs);

    let replaced = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model_specs: Some(vec![model_spec("model-a", Some(32_000), Some(4_096))]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        replaced.model_specs,
        vec![model_spec("model-a", Some(32_000), Some(4_096))]
    );

    let cleared = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model_specs: Some(Vec::new()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(cleared.model_specs.is_empty());
}

#[tokio::test]
async fn transfers_primary_model_spec_when_model_and_models_update_together() {
    let (_temp, storage, _pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Combined Update".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
            model_specs: Some(vec![
                model_spec("model-x", Some(128_000), Some(8_192)),
                model_spec("model-a", Some(64_000), None),
                model_spec("model-b", None, Some(2_048)),
            ]),
            api_key: Some("sk-combined".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .unwrap();

    let updated = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model: Some("model-y".to_owned()),
                models: Some(vec!["model-y".to_owned(), "model-a".to_owned()]),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(updated.model, "model-y");
    assert_eq!(updated.models, vec!["model-y", "model-a"]);
    assert_eq!(
        updated.model_specs,
        vec![
            model_spec("model-y", Some(128_000), Some(8_192)),
            model_spec("model-a", Some(64_000), None),
        ]
    );
}

#[tokio::test]
async fn preserves_existing_specs_when_switching_to_a_model_with_a_spec() {
    let (_temp, storage, _pool) = new_storage().await;
    let created = storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Existing Spec".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://api.example.com/v1".to_owned()),
            model: Some("model-x".to_owned()),
            models: Some(vec!["model-a".to_owned(), "model-b".to_owned()]),
            model_specs: Some(vec![
                model_spec("model-x", Some(128_000), Some(8_192)),
                model_spec("model-a", Some(64_000), Some(4_096)),
                model_spec("model-b", None, Some(2_048)),
            ]),
            api_key: Some("sk-existing".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .unwrap();

    let kept_previous = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model: Some("model-a".to_owned()),
                models: Some(vec![
                    "model-x".to_owned(),
                    "model-a".to_owned(),
                    "model-b".to_owned(),
                ]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(kept_previous.model, "model-a");
    assert_eq!(kept_previous.models, vec!["model-x", "model-a", "model-b"]);
    assert_eq!(kept_previous.model_specs, created.model_specs);

    let removed_previous = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                model: Some("model-b".to_owned()),
                models: Some(vec!["model-b".to_owned()]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(removed_previous.model, "model-b");
    assert_eq!(removed_previous.models, vec!["model-b"]);
    assert_eq!(
        removed_previous.model_specs,
        vec![model_spec("model-b", None, Some(2_048))]
    );
}

#[tokio::test]
async fn falls_back_to_empty_specs_for_corrupt_or_stale_json() {
    let (_temp, storage, pool) = new_storage().await;
    let created = storage
        .create_ai_provider(create_patch("Corrupt", "sk-corrupt", true))
        .await
        .unwrap();

    sqlx::query("UPDATE ai_providers SET model_specs_json = ? WHERE id = ?")
        .bind("not-json")
        .bind(&created.id)
        .execute(&pool)
        .await
        .unwrap();
    let state = storage.list_ai_providers().await.unwrap();
    let listed = state
        .providers
        .iter()
        .find(|provider| provider.id == created.id)
        .unwrap();
    assert!(listed.model_specs.is_empty());
    let secret = storage.get_private_ai_provider(&created.id).await.unwrap();
    assert!(secret.model_specs.is_empty());

    sqlx::query("UPDATE ai_providers SET model_specs_json = ? WHERE id = ?")
        .bind(
            r#"[{"id":"model-x","contextWindow":128000,"maxOutputTokens":8192},{"id":"gone","contextWindow":4096},{"id":"model-x","contextWindow":0}]"#,
        )
        .bind(&created.id)
        .execute(&pool)
        .await
        .unwrap();
    let state = storage.list_ai_providers().await.unwrap();
    let listed = state
        .providers
        .iter()
        .find(|provider| provider.id == created.id)
        .unwrap();
    assert_eq!(
        listed.model_specs,
        vec![model_spec("model-x", Some(128_000), Some(8_192))]
    );
}
