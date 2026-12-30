use std::fmt;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};
use url::Url;

use crate::sql::sqlite_utc_now;
use crate::{Storage, StorageError};

pub const LEGACY_AI_PROVIDER_NAME: &str = "OpenCode Go";
pub const DEFAULT_AI_BASE_URL: &str = "https://opencode.ai/zen/go/v1";
pub const DEFAULT_AI_MODEL: &str = "deepseek-v4.1-flash";
const LEGACY_KEY_SETTING: &str = "opencode_go_api_key";
const MAX_FIELD_CHARS: usize = 300;
const MAX_URL_CHARS: usize = 2000;
const MAX_PROVIDER_MODELS: usize = 32;
const MAX_MODEL_SPECS: usize = 32;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderModelSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderPublic {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub model: String,
    pub models: Vec<String>,
    pub model_specs: Vec<AiProviderModelSpec>,
    pub api_key_hint: String,
    pub configured: bool,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiProvidersState {
    pub providers: Vec<AiProviderPublic>,
    pub default_id: Option<String>,
    pub configured: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyAiSettings {
    pub configured: bool,
    pub api_key_hint: String,
    pub base_url: String,
    pub model: String,
}

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub provider_type: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub models: Option<Vec<String>>,
    #[serde(default)]
    pub model_specs: Option<Vec<AiProviderModelSpec>>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default)]
    pub clear_api_key: Option<bool>,
}

impl fmt::Debug for AiProviderPatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AiProviderPatch")
            .field("name", &self.name)
            .field("provider_type", &self.provider_type)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("models", &self.models)
            .field("model_specs", &self.model_specs)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .field("is_default", &self.is_default)
            .field("clear_api_key", &self.clear_api_key)
            .finish()
    }
}

#[derive(Clone)]
pub struct AiProviderSecret {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub model: String,
    pub models: Vec<String>,
    pub model_specs: Vec<AiProviderModelSpec>,
    pub api_key: String,
}

impl fmt::Debug for AiProviderSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AiProviderSecret")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("provider_type", &self.provider_type)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("models", &self.models)
            .field("model_specs", &self.model_specs)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

struct ProviderRow {
    id: String,
    name: String,
    provider_type: String,
    base_url: String,
    model: String,
    models: Vec<String>,
    model_specs: Vec<AiProviderModelSpec>,
    api_key: String,
    is_default: bool,
    created_at: String,
    updated_at: String,
}

impl ProviderRow {
    fn public(&self) -> AiProviderPublic {
        AiProviderPublic {
            id: self.id.clone(),
            name: self.name.clone(),
            provider_type: self.provider_type.clone(),
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            models: self.models.clone(),
            model_specs: self.model_specs.clone(),
            api_key_hint: mask_provider_key(&self.api_key),
            configured: !self.api_key.is_empty(),
            is_default: self.is_default,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }

    fn secret(&self) -> AiProviderSecret {
        AiProviderSecret {
            id: self.id.clone(),
            name: self.name.clone(),
            provider_type: self.provider_type.clone(),
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            models: self.models.clone(),
            model_specs: self.model_specs.clone(),
            api_key: self.api_key.clone(),
        }
    }
}

fn mask_provider_key(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let characters = key.chars().collect::<Vec<_>>();
    if characters.len() <= 4 {
        return "已配置".to_owned();
    }
    format!(
        "…{}",
        characters[characters.len() - 4..]
            .iter()
            .collect::<String>()
    )
}

fn invalid(message: impl Into<String>) -> StorageError {
    StorageError::InvalidValue(message.into())
}

fn validate_field(value: &str, label: &str, required: bool) -> Result<String, StorageError> {
    let text = value.trim();
    if required && text.is_empty() {
        return Err(invalid(format!("{label} 不能为空")));
    }
    if text.chars().count() > MAX_FIELD_CHARS {
        return Err(invalid(format!("{label} 过长")));
    }
    Ok(text.to_owned())
}

fn validate_provider_type(value: &str) -> Result<String, StorageError> {
    let kind = value.trim();
    if matches!(
        kind,
        "openai-compatible" | "openai-completions" | "anthropic" | "gemini"
    ) {
        Ok(kind.to_owned())
    } else {
        Err(invalid(format!("不支持的 provider 类型：{kind}")))
    }
}

fn validate_url(value: &str) -> Result<String, StorageError> {
    let text = value.trim();
    if text.is_empty() {
        return Err(invalid("Base URL 不能为空"));
    }
    if text.chars().count() > MAX_URL_CHARS {
        return Err(invalid("Base URL 过长"));
    }
    let parsed = Url::parse(text).map_err(|_| invalid("Base URL 必须是合法的 http(s) 地址"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(invalid("Base URL 必须是合法的 http(s) 地址"));
    }
    Ok(text.trim_end_matches('/').to_owned())
}

fn normalize_provider_models(
    values: Option<&[String]>,
    primary: &str,
) -> Result<Vec<String>, StorageError> {
    let mut models = Vec::new();
    if let Some(values) = values {
        for value in values {
            let model = validate_field(value, "模型", false)?;
            if model.is_empty() || models.iter().any(|item| item == &model) {
                continue;
            }
            models.push(model);
        }
    }
    if !models.iter().any(|item| item == primary) {
        models.insert(0, primary.to_owned());
    }
    if models.len() > MAX_PROVIDER_MODELS {
        return Err(invalid(format!(
            "模型数量不能超过 {MAX_PROVIDER_MODELS} 个"
        )));
    }
    Ok(models)
}

fn models_from_json(raw: &str, primary: &str) -> Vec<String> {
    let parsed = serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .fold(Vec::new(), |mut models, item| {
            if !models.iter().any(|existing| existing == &item) {
                models.push(item);
            }
            models
        });
    normalize_provider_models(Some(&parsed), primary).unwrap_or_else(|_| vec![primary.to_owned()])
}

fn models_to_json(models: &[String]) -> String {
    serde_json::to_string(models).unwrap_or_else(|_| "[]".to_owned())
}

fn normalize_model_specs(
    values: Option<&[AiProviderModelSpec]>,
    models: &[String],
) -> Result<Vec<AiProviderModelSpec>, StorageError> {
    let Some(values) = values else {
        return Ok(Vec::new());
    };
    if values.len() > MAX_MODEL_SPECS {
        return Err(invalid(format!(
            "模型配置数量不能超过 {MAX_MODEL_SPECS} 个"
        )));
    }
    let mut model_specs: Vec<AiProviderModelSpec> = Vec::new();
    for spec in values {
        let id = spec.id.trim();
        if id.is_empty() {
            return Err(invalid("模型配置的模型 ID 不能为空"));
        }
        if !models.iter().any(|model| model == id) {
            return Err(invalid(format!("模型配置引用了未知模型：{id}")));
        }
        if spec.context_window == Some(0) {
            return Err(invalid(format!("模型 {id} 的上下文长度必须大于 0")));
        }
        if spec.max_output_tokens == Some(0) {
            return Err(invalid(format!("模型 {id} 的最大输出长度必须大于 0")));
        }
        if let (Some(context_window), Some(max_output_tokens)) =
            (spec.context_window, spec.max_output_tokens)
            && max_output_tokens >= context_window
        {
            return Err(invalid(format!(
                "模型 {id} 的最大输出长度必须小于上下文长度"
            )));
        }
        if model_specs.iter().any(|existing| existing.id == id) {
            continue;
        }
        model_specs.push(AiProviderModelSpec {
            id: id.to_owned(),
            context_window: spec.context_window,
            max_output_tokens: spec.max_output_tokens,
        });
    }
    Ok(model_specs)
}

fn model_specs_from_json(raw: &str, models: &[String]) -> Vec<AiProviderModelSpec> {
    let parsed = serde_json::from_str::<Vec<AiProviderModelSpec>>(raw).unwrap_or_default();
    let mut model_specs = Vec::new();
    for spec in parsed {
        let id = spec.id.trim();
        let valid = !id.is_empty()
            && models.iter().any(|model| model == id)
            && spec.context_window != Some(0)
            && spec.max_output_tokens != Some(0)
            && !matches!(
                (spec.context_window, spec.max_output_tokens),
                (Some(context_window), Some(max_output_tokens)) if max_output_tokens >= context_window
            );
        if !valid
            || model_specs
                .iter()
                .any(|existing: &AiProviderModelSpec| existing.id == id)
        {
            continue;
        }
        model_specs.push(AiProviderModelSpec {
            id: id.to_owned(),
            context_window: spec.context_window,
            max_output_tokens: spec.max_output_tokens,
        });
        if model_specs.len() >= MAX_MODEL_SPECS {
            break;
        }
    }
    model_specs
}

fn model_specs_to_json(model_specs: &[AiProviderModelSpec]) -> String {
    serde_json::to_string(model_specs).unwrap_or_else(|_| "[]".to_owned())
}

fn migrate_primary_model_spec(
    model_specs: &mut [AiProviderModelSpec],
    previous_model: &str,
    models: &[String],
    primary_model: &str,
) {
    if previous_model == primary_model
        || models.iter().any(|model| model == previous_model)
        || model_specs.iter().any(|spec| spec.id == primary_model)
    {
        return;
    }
    if let Some(spec) = model_specs
        .iter_mut()
        .find(|spec| spec.id == previous_model)
    {
        spec.id = primary_model.to_owned();
    }
}

fn filter_model_specs(
    model_specs: Vec<AiProviderModelSpec>,
    models: &[String],
) -> Vec<AiProviderModelSpec> {
    let mut filtered: Vec<AiProviderModelSpec> = Vec::new();
    for spec in model_specs {
        if models.iter().any(|model| model == &spec.id)
            && !filtered
                .iter()
                .any(|existing: &AiProviderModelSpec| existing.id == spec.id)
        {
            filtered.push(spec);
        }
    }
    filtered.truncate(MAX_MODEL_SPECS);
    filtered
}

async fn new_provider_id(connection: &mut SqliteConnection) -> Result<String, StorageError> {
    let suffix: String = sqlx::query_scalar("SELECT lower(hex(randomblob(6)))")
        .fetch_one(&mut *connection)
        .await?;
    Ok(format!("prov-{suffix}"))
}

fn row_from_query(row: &sqlx::sqlite::SqliteRow) -> Result<ProviderRow, StorageError> {
    let model: String = row.try_get("model")?;
    let models_json: String = row.try_get("models_json")?;
    let model_specs_json: String = row.try_get("model_specs_json")?;
    let models = models_from_json(&models_json, &model);
    let model_specs = model_specs_from_json(&model_specs_json, &models);
    Ok(ProviderRow {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        provider_type: row.try_get("provider_type")?,
        base_url: row.try_get("base_url")?,
        model,
        models,
        model_specs,
        api_key: row.try_get("api_key")?,
        is_default: row.try_get("is_default")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

async fn load_provider_row(
    connection: &mut SqliteConnection,
    provider_id: &str,
) -> Result<Option<ProviderRow>, StorageError> {
    let row = sqlx::query(
        "SELECT id, name, provider_type, base_url, model, models_json, model_specs_json, \
         api_key, is_default, created_at, updated_at FROM ai_providers WHERE id = ?",
    )
    .bind(provider_id)
    .fetch_optional(&mut *connection)
    .await?;
    row.as_ref().map(row_from_query).transpose()
}

async fn sync_legacy_key(connection: &mut SqliteConnection) -> Result<(), StorageError> {
    let key: Option<String> = sqlx::query_scalar(
        "SELECT api_key FROM ai_providers WHERE is_default = 1 \
         ORDER BY created_at ASC, rowid ASC LIMIT 1",
    )
    .fetch_optional(&mut *connection)
    .await?;
    let key = key.unwrap_or_default().trim().to_owned();
    if key.is_empty() {
        sqlx::query("DELETE FROM app_settings WHERE key = ?")
            .bind(LEGACY_KEY_SETTING)
            .execute(&mut *connection)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO app_settings (key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(LEGACY_KEY_SETTING)
        .bind(key)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

impl Storage {
    pub async fn migrate_legacy_ai_provider(&self) -> Result<bool, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM ai_providers LIMIT 1")
            .fetch_optional(&mut *transaction)
            .await?;
        if exists.is_some() {
            return Ok(false);
        }
        let legacy: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(LEGACY_KEY_SETTING)
                .fetch_optional(&mut *transaction)
                .await?;
        let key = legacy.unwrap_or_default().trim().to_owned();
        let now = sqlite_utc_now(&mut transaction).await?;
        let id = new_provider_id(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO ai_providers \
             (id, name, provider_type, base_url, model, models_json, model_specs_json, \
              api_key, is_default, created_at, updated_at) \
             VALUES (?, ?, 'openai-compatible', ?, ?, '[]', '[]', ?, 1, ?, ?)",
        )
        .bind(id)
        .bind(LEGACY_AI_PROVIDER_NAME)
        .bind(DEFAULT_AI_BASE_URL)
        .bind(DEFAULT_AI_MODEL)
        .bind(key)
        .bind(&now)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    pub async fn list_ai_providers(&self) -> Result<AiProvidersState, StorageError> {
        let pool = self.pool();
        self.migrate_legacy_ai_provider().await?;
        let rows = sqlx::query(
            "SELECT id, name, provider_type, base_url, model, models_json, model_specs_json, \
             api_key, is_default, created_at, updated_at FROM ai_providers \
             ORDER BY created_at ASC, rowid ASC",
        )
        .fetch_all(&pool)
        .await?;
        let providers = rows
            .iter()
            .map(row_from_query)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|row| row.public())
            .collect::<Vec<_>>();
        let default = providers.iter().find(|provider| provider.is_default);
        Ok(AiProvidersState {
            default_id: default.map(|provider| provider.id.clone()),
            configured: default.is_some_and(|provider| provider.configured),
            providers,
        })
    }

    pub async fn get_active_ai_provider(&self) -> Result<Option<AiProviderSecret>, StorageError> {
        let pool = self.pool();
        self.migrate_legacy_ai_provider().await?;
        let row = sqlx::query(
            "SELECT id, name, provider_type, base_url, model, models_json, model_specs_json, \
             api_key, is_default, created_at, updated_at FROM ai_providers WHERE is_default = 1 \
             ORDER BY created_at ASC, rowid ASC LIMIT 1",
        )
        .fetch_optional(&pool)
        .await?;
        row.as_ref()
            .map(row_from_query)
            .transpose()
            .map(|provider| provider.map(|row| row.secret()))
    }

    pub async fn get_private_ai_provider(
        &self,
        provider_id: &str,
    ) -> Result<AiProviderSecret, StorageError> {
        let pool = self.pool();
        self.migrate_legacy_ai_provider().await?;
        let mut connection = pool.acquire().await?;
        let row = load_provider_row(&mut connection, provider_id)
            .await?
            .ok_or_else(|| invalid("provider 不存在"))?;
        Ok(row.secret())
    }

    pub async fn legacy_ai_settings(&self) -> Result<LegacyAiSettings, StorageError> {
        let active = self.get_active_ai_provider().await?;
        Ok(match active {
            Some(active) => LegacyAiSettings {
                configured: !active.api_key.is_empty(),
                api_key_hint: mask_provider_key(&active.api_key),
                base_url: active.base_url,
                model: active.model,
            },
            None => LegacyAiSettings {
                configured: false,
                api_key_hint: String::new(),
                base_url: DEFAULT_AI_BASE_URL.to_owned(),
                model: DEFAULT_AI_MODEL.to_owned(),
            },
        })
    }

    pub async fn create_ai_provider(
        &self,
        input: AiProviderPatch,
    ) -> Result<AiProviderPublic, StorageError> {
        let pool = self.pool();
        let name = validate_field(input.name.as_deref().unwrap_or_default(), "名称", true)?;
        let kind = validate_provider_type(
            input
                .provider_type
                .as_deref()
                .unwrap_or("openai-compatible"),
        )?;
        let base_url = validate_url(input.base_url.as_deref().unwrap_or_default())?;
        let model = validate_field(input.model.as_deref().unwrap_or_default(), "模型", true)?;
        let models = normalize_provider_models(input.models.as_deref(), &model)?;
        let model_specs = normalize_model_specs(input.model_specs.as_deref(), &models)?;
        let api_key = validate_field(
            input.api_key.as_deref().unwrap_or_default(),
            "API Key",
            false,
        )?;
        let mut is_default = input.is_default.unwrap_or(false);

        let mut transaction = pool.begin().await?;
        if is_default {
            sqlx::query("UPDATE ai_providers SET is_default = 0")
                .execute(&mut *transaction)
                .await?;
        } else {
            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers")
                .fetch_one(&mut *transaction)
                .await?;
            if count == 0 {
                is_default = true;
            }
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        let id = new_provider_id(&mut transaction).await?;
        sqlx::query(
            "INSERT INTO ai_providers \
             (id, name, provider_type, base_url, model, models_json, model_specs_json, \
              api_key, is_default, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(&kind)
        .bind(&base_url)
        .bind(&model)
        .bind(models_to_json(&models))
        .bind(model_specs_to_json(&model_specs))
        .bind(&api_key)
        .bind(is_default)
        .bind(&now)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        sync_legacy_key(&mut transaction).await?;
        transaction.commit().await?;
        Ok(AiProviderPublic {
            id,
            name,
            provider_type: kind,
            base_url,
            model,
            models,
            model_specs,
            api_key_hint: mask_provider_key(&api_key),
            configured: !api_key.is_empty(),
            is_default,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn update_ai_provider(
        &self,
        provider_id: &str,
        input: AiProviderPatch,
    ) -> Result<AiProviderPublic, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let mut row = load_provider_row(&mut transaction, provider_id)
            .await?
            .ok_or_else(|| invalid("provider 不存在"))?;
        if let Some(name) = input.name.as_deref() {
            row.name = validate_field(name, "名称", true)?;
        }
        if let Some(kind) = input.provider_type.as_deref() {
            row.provider_type = validate_provider_type(kind)?;
        }
        if let Some(base_url) = input.base_url.as_deref() {
            row.base_url = validate_url(base_url)?;
        }
        let previous_model = row.model.clone();
        if let Some(model) = input.model.as_deref() {
            row.model = validate_field(model, "模型", true)?;
        }
        if let Some(models) = input.models.as_deref() {
            row.models = normalize_provider_models(Some(models), &row.model)?;
        } else if row.model != previous_model {
            let mut models = row.models.clone();
            if let Some(existing) = models.iter_mut().find(|item| **item == previous_model) {
                *existing = row.model.clone();
            } else if !models.iter().any(|item| item == &row.model) {
                models.insert(0, row.model.clone());
            }
            row.models = normalize_provider_models(Some(&models), &row.model)?;
        } else {
            row.models = normalize_provider_models(Some(&row.models), &row.model)?;
        }
        let model_specs = match input.model_specs.as_deref() {
            Some(model_specs) => normalize_model_specs(Some(model_specs), &row.models)?,
            None => {
                let mut existing = row.model_specs.clone();
                migrate_primary_model_spec(&mut existing, &previous_model, &row.models, &row.model);
                filter_model_specs(existing, &row.models)
            }
        };
        row.model_specs = model_specs;
        if let Some(api_key) = input.api_key.as_deref() {
            let key = validate_field(api_key, "API Key", false)?;
            if !key.is_empty() {
                row.api_key = key;
            }
        }
        if input.clear_api_key.unwrap_or(false) {
            row.api_key.clear();
        }
        if input.is_default.unwrap_or(false) {
            sqlx::query("UPDATE ai_providers SET is_default = 0")
                .execute(&mut *transaction)
                .await?;
            row.is_default = true;
        }
        row.updated_at = sqlite_utc_now(&mut transaction).await?;
        sqlx::query(
            "UPDATE ai_providers SET name = ?, provider_type = ?, base_url = ?, model = ?, \
             models_json = ?, model_specs_json = ?, api_key = ?, is_default = ?, \
             updated_at = ? WHERE id = ?",
        )
        .bind(&row.name)
        .bind(&row.provider_type)
        .bind(&row.base_url)
        .bind(&row.model)
        .bind(models_to_json(&row.models))
        .bind(model_specs_to_json(&row.model_specs))
        .bind(&row.api_key)
        .bind(row.is_default)
        .bind(&row.updated_at)
        .bind(&row.id)
        .execute(&mut *transaction)
        .await?;
        sync_legacy_key(&mut transaction).await?;
        transaction.commit().await?;
        Ok(row.public())
    }

    pub async fn set_default_ai_provider(
        &self,
        provider_id: &str,
    ) -> Result<AiProvidersState, StorageError> {
        let pool = self.pool();
        self.migrate_legacy_ai_provider().await?;
        let mut transaction = pool.begin().await?;
        if load_provider_row(&mut transaction, provider_id)
            .await?
            .is_none()
        {
            return Err(invalid("provider 不存在"));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE ai_providers SET is_default = (id = ?), updated_at = CASE WHEN id = ? THEN ? ELSE updated_at END")
            .bind(provider_id)
            .bind(provider_id)
            .bind(&now)
            .execute(&mut *transaction)
            .await?;
        sync_legacy_key(&mut transaction).await?;
        transaction.commit().await?;
        self.list_ai_providers().await
    }

    pub async fn delete_ai_provider(
        &self,
        provider_id: &str,
    ) -> Result<AiProvidersState, StorageError> {
        let pool = self.pool();
        self.migrate_legacy_ai_provider().await?;
        let mut transaction = pool.begin().await?;
        let row = load_provider_row(&mut transaction, provider_id)
            .await?
            .ok_or_else(|| invalid("provider 不存在"))?;
        sqlx::query("DELETE FROM ai_providers WHERE id = ?")
            .bind(provider_id)
            .execute(&mut *transaction)
            .await?;
        if row.is_default {
            let fallback: Option<String> = sqlx::query_scalar(
                "SELECT id FROM ai_providers ORDER BY created_at ASC, rowid ASC LIMIT 1",
            )
            .fetch_optional(&mut *transaction)
            .await?;
            if let Some(fallback_id) = fallback {
                sqlx::query("UPDATE ai_providers SET is_default = 1 WHERE id = ?")
                    .bind(fallback_id)
                    .execute(&mut *transaction)
                    .await?;
            }
        }
        sync_legacy_key(&mut transaction).await?;
        transaction.commit().await?;
        self.list_ai_providers().await
    }

    pub async fn update_legacy_ai_settings(
        &self,
        api_key: Option<&str>,
        clear: bool,
    ) -> Result<LegacyAiSettings, StorageError> {
        let active = self
            .get_active_ai_provider()
            .await?
            .ok_or_else(|| invalid("请先创建一个 provider"))?;
        let patch = if clear {
            AiProviderPatch {
                clear_api_key: Some(true),
                ..Default::default()
            }
        } else if let Some(api_key) = api_key {
            let key = validate_field(api_key, "API Key", true)?;
            AiProviderPatch {
                api_key: Some(key),
                ..Default::default()
            }
        } else {
            return Err(invalid("缺少 apiKey；清空请传 clear=true"));
        };
        self.update_ai_provider(&active.id, patch).await?;
        self.legacy_ai_settings().await
    }
}
