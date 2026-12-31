mod support;

use serde_json::{Map, Value, json};
use tempfile::tempdir;

use dailypaper_storage::{AiFeatures, AiFeaturesUpdateError, Storage, StorageError};

async fn seeded_storage() -> (tempfile::TempDir, Storage, sqlx::SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Legacy', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         VALUES ('paper-1', '2026-12-20', 1, '2026-12-19', 'Nature', 'core', 'Paper title', '10.1000/paper', '', '', '', 'verified', '[]', '[]', 'English abstract', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    (temp, storage, pool)
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

#[tokio::test]
async fn reads_and_partially_updates_ai_feature_switches() {
    let (_temp, storage, pool) = seeded_storage().await;
    assert_eq!(
        storage.ai_features().await.unwrap(),
        AiFeatures {
            translation: true,
            insights: true,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true
        }
    );

    let saved = storage
        .update_ai_features(&map(json!({"translation": false})))
        .await
        .unwrap();
    assert_eq!(
        saved,
        AiFeatures {
            translation: false,
            insights: true,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true
        }
    );
    assert_eq!(storage.ai_features().await.unwrap(), saved);
    let bootstrap = storage.bootstrap().await.unwrap();
    assert!(!bootstrap.ai_features.translation);
    assert!(bootstrap.ai_features.insights);

    let saved = storage
        .update_ai_features(&map(json!({"insights": false})))
        .await
        .unwrap();
    assert_eq!(
        saved,
        AiFeatures {
            translation: false,
            insights: false,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true
        }
    );
    let raw: String =
        sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'ai_features'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let stored: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        stored,
        json!({
            "translation": false,
            "insights": false,
            "recommendation": true,
            "agentFollowUps": true,
            "agentMemory": true,
            "agentAutoCompact": true
        })
    );

    let noop = storage.update_ai_features(&Map::new()).await.unwrap();
    assert_eq!(noop, saved);

    for (payload, expected) in [
        (json!({"unknown": true}), "不支持的 AI 功能：unknown"),
        (json!({"translation": "yes"}), "AI 功能开关必须是布尔值"),
        (json!({"translation": null}), "AI 功能开关必须是布尔值"),
    ] {
        let error = storage.update_ai_features(&map(payload)).await.unwrap_err();
        assert!(matches!(error, AiFeaturesUpdateError::Validation(message) if message == expected));
    }
    assert_eq!(storage.ai_features().await.unwrap(), saved);

    sqlx::query("UPDATE app_settings SET value = 'not-json' WHERE key = 'ai_features'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        storage.ai_features().await.unwrap(),
        AiFeatures {
            translation: true,
            insights: true,
            recommendation: true,
            agent_follow_ups: true,
            agent_memory: true,
            agent_auto_compact: true
        }
    );
    let recovered = storage
        .update_ai_features(&map(
            json!({"recommendation": false, "agentFollowUps": false}),
        ))
        .await
        .unwrap();
    assert!(!recovered.recommendation);
    assert!(recovered.translation);
    assert!(!recovered.agent_follow_ups);
}

#[tokio::test]
async fn caches_abstract_translations_and_generated_insights() {
    let (_temp, storage, pool) = seeded_storage().await;
    let source = storage
        .get_paper_abstract_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.id, "paper-1");
    assert_eq!(source.abstract_text, "English abstract");
    assert_eq!(source.abstract_zh, "");
    assert_eq!(source.translation_model, "");
    assert!(
        storage
            .get_paper_abstract_source("missing")
            .await
            .unwrap()
            .is_none()
    );

    let saved = storage
        .set_abstract_translation("paper-1", "  中文译文  ", "model-a")
        .await
        .unwrap();
    assert_eq!(saved.paper_id, "paper-1");
    assert_eq!(saved.abstract_zh, "中文译文");
    assert_eq!(saved.translation_model, "model-a");
    assert!(!saved.translated_at.is_empty());
    let source = storage
        .get_paper_abstract_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.abstract_zh, "中文译文");
    assert_eq!(source.translation_model, "model-a");
    let translated_at: Option<String> =
        sqlx::query_scalar("SELECT translated_at FROM papers WHERE id = 'paper-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(translated_at.as_deref(), Some(saved.translated_at.as_str()));

    assert!(matches!(
        storage.set_abstract_translation("paper-1", "  ", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "译文不能为空"
    ));
    assert!(matches!(
        storage.set_abstract_translation("missing", "译", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：missing"
    ));

    let insight = storage
        .get_paper_insight_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(insight.title, "Paper title");
    assert_eq!(insight.method, "");
    assert_eq!(insight.contribution, "");
    assert_eq!(insight.insight_model, "");
    assert!(
        storage
            .get_paper_insight_source("missing")
            .await
            .unwrap()
            .is_none()
    );

    let method = storage
        .set_generated_insight("paper-1", "method", "  - 方法要点  ", "model-b")
        .await
        .unwrap();
    assert_eq!(method.text, "- 方法要点");
    assert_eq!(method.model, "model-b");
    assert!(!method.generated_at.is_empty());
    let insight = storage
        .get_paper_insight_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(insight.method, "- 方法要点");
    assert_eq!(insight.contribution, "");
    assert_eq!(insight.insight_model, "model-b");

    let contribution = storage
        .set_generated_insight("paper-1", "contribution", "- 贡献要点", "model-c")
        .await
        .unwrap();
    assert_eq!(contribution.text, "- 贡献要点");
    let row = sqlx::query(
        "SELECT method_generated_at, contribution_generated_at, model FROM paper_insights WHERE paper_id = 'paper-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    use sqlx::Row;
    assert_eq!(
        row.get::<Option<String>, _>("method_generated_at")
            .as_deref(),
        Some(method.generated_at.as_str())
    );
    assert_eq!(
        row.get::<Option<String>, _>("contribution_generated_at")
            .as_deref(),
        Some(contribution.generated_at.as_str())
    );
    assert_eq!(
        row.get::<Option<String>, _>("model").as_deref(),
        Some("model-c")
    );
    let insight = storage
        .get_paper_insight_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(insight.method, "- 方法要点");
    assert_eq!(insight.contribution, "- 贡献要点");
    assert_eq!(insight.insight_model, "model-c");

    for field in ["summary", ""] {
        assert!(matches!(
            storage.set_generated_insight("paper-1", field, "x", "m").await,
            Err(StorageError::InvalidValue(message)) if message == "不支持的解读字段"
        ));
    }
    assert!(matches!(
        storage.set_generated_insight("paper-1", "method", " ", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "生成内容不能为空"
    ));
    assert!(matches!(
        storage.set_generated_insight("missing", "method", "x", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：missing"
    ));
}

#[tokio::test]
async fn caches_title_translation_independently_from_the_abstract() {
    let (_temp, storage, pool) = seeded_storage().await;
    let source = storage
        .get_paper_title_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.id, "paper-1");
    assert_eq!(source.title, "Paper title");
    assert_eq!(source.title_zh, "");
    assert_eq!(source.title_translation_model, "");
    assert!(
        storage
            .get_paper_title_source("missing")
            .await
            .unwrap()
            .is_none()
    );

    let saved = storage
        .set_title_translation("paper-1", "  中文标题  ", "model-title")
        .await
        .unwrap();
    assert_eq!(saved.paper_id, "paper-1");
    assert_eq!(saved.title_zh, "中文标题");
    assert_eq!(saved.title_translation_model, "model-title");
    assert!(!saved.title_translated_at.is_empty());
    let source = storage
        .get_paper_title_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.title_zh, "中文标题");
    assert_eq!(source.title_translation_model, "model-title");
    let stored_at: Option<String> =
        sqlx::query_scalar("SELECT title_translated_at FROM papers WHERE id = 'paper-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        stored_at.as_deref(),
        Some(saved.title_translated_at.as_str())
    );
    let abstract_source = storage
        .get_paper_abstract_source("paper-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(abstract_source.abstract_zh, "");
    assert_eq!(abstract_source.translation_model, "");

    assert!(matches!(
        storage.set_title_translation("paper-1", " \n ", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "译文不能为空"
    ));
    assert!(matches!(
        storage.set_title_translation("missing", "译", "m").await,
        Err(StorageError::InvalidValue(message)) if message == "未知的论文 id：missing"
    ));
}
