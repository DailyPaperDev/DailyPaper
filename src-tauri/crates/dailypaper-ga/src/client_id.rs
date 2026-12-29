use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use dailypaper_storage::{Storage, StorageError};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::GaError;

pub const CLIENT_ID_PATH: &str = "analytics/client.json";
const CLIENT_ID_VERSION: u32 = 1;
const MAX_CLIENT_ID_PART_LENGTH: usize = 16;

static CLIENT_ID_WRITE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn default_version() -> u32 {
    CLIENT_ID_VERSION
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct StoredClientId {
    #[serde(default = "default_version")]
    version: u32,
    client_id: String,
}

fn valid_client_id_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= MAX_CLIENT_ID_PART_LENGTH
        && part.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn validate_client_id(value: &str) -> Result<(), GaError> {
    let mut parts = value.split('.');
    let first = parts.next().unwrap_or_default();
    let second = parts.next().unwrap_or_default();
    if parts.next().is_some() || !valid_client_id_part(first) || !valid_client_id_part(second) {
        return Err(GaError::Validation(
            "Analytics client ID 格式无效".to_owned(),
        ));
    }
    Ok(())
}

pub fn generate_client_id() -> String {
    let random = rand::rng().random_range(1..=u32::MAX);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    format!("{random}.{timestamp}")
}

pub async fn load_client_id(storage: &Storage) -> Result<Option<String>, GaError> {
    let raw = match storage.read_private_json(CLIENT_ID_PATH).await {
        Ok(value) => value,
        Err(StorageError::InvalidStoredData(_)) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let Some(raw) = raw else {
        return Ok(None);
    };
    let Ok(stored) = serde_json::from_value::<StoredClientId>(raw) else {
        return Ok(None);
    };
    if stored.version != CLIENT_ID_VERSION || validate_client_id(&stored.client_id).is_err() {
        return Ok(None);
    }
    Ok(Some(stored.client_id))
}

pub async fn load_or_create_client_id(storage: &Storage) -> Result<String, GaError> {
    let _guard = CLIENT_ID_WRITE_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .await;
    if let Some(client_id) = load_client_id(storage).await? {
        return Ok(client_id);
    }

    let client_id = generate_client_id();
    let stored = StoredClientId {
        version: CLIENT_ID_VERSION,
        client_id: client_id.clone(),
    };
    let value = serde_json::to_value(&stored)?;
    storage.write_private_json(CLIENT_ID_PATH, &value).await?;
    Ok(client_id)
}
