mod support;

use tempfile::tempdir;

use dailypaper_storage::{
    AiProviderPatch, DEFAULT_AI_BASE_URL, DEFAULT_AI_MODEL, LEGACY_AI_PROVIDER_NAME, Storage,
    StorageError,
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

    let too_many = (0..33)
        .map(|index| format!("model-{index}"))
        .collect::<Vec<_>>();
    let error = storage
        .update_ai_provider(
            &created.id,
            AiProviderPatch {
                models: Some(too_many),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::InvalidValue(message) if message.contains("32")));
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
