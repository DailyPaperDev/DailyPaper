use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{GaError, client_id::validate_client_id};

pub const MAX_EVENTS_PER_BATCH: usize = 25;
pub const MAX_EVENT_PARAMS: usize = 25;
pub const MAX_EVENT_NAME_LEN: usize = 40;
pub const MAX_BATCH_BYTES: usize = 32 * 1024;
const MAX_JSON_DEPTH: usize = 8;
const MAX_COLLECTION_ITEMS: usize = 100;
const RESERVED_PARAM_NAMES: [&str; 3] = ["send_to", "event_callback", "event_timeout"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GaEvent {
    pub name: String,
    #[serde(default)]
    pub params: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GaTrackRequest {
    pub events: Vec<GaEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GaBatch {
    pub client_id: String,
    pub events: Vec<GaEvent>,
}

pub fn validate_track_request(request: &GaTrackRequest) -> Result<(), GaError> {
    validate_events(&request.events)
}

pub fn validate_batch(batch: &GaBatch) -> Result<(), GaError> {
    validate_client_id(&batch.client_id)?;
    validate_events(&batch.events)
}

fn validate_events(events: &[GaEvent]) -> Result<(), GaError> {
    if events.is_empty() {
        return Err(GaError::Validation(
            "Analytics 批次至少需要一个事件".to_owned(),
        ));
    }
    if events.len() > MAX_EVENTS_PER_BATCH {
        return Err(GaError::Validation(format!(
            "Analytics 批次最多包含 {MAX_EVENTS_PER_BATCH} 个事件"
        )));
    }
    for event in events {
        validate_event(event)?;
    }
    if serde_json::to_vec(events)?.len() > MAX_BATCH_BYTES {
        return Err(GaError::Validation(format!(
            "Analytics 批次不能超过 {MAX_BATCH_BYTES} 字节"
        )));
    }
    Ok(())
}

fn validate_event(event: &GaEvent) -> Result<(), GaError> {
    if !valid_identifier(&event.name, MAX_EVENT_NAME_LEN) {
        return Err(GaError::Validation("Analytics 事件名称无效".to_owned()));
    }
    if event.params.len() > MAX_EVENT_PARAMS {
        return Err(GaError::Validation(format!(
            "Analytics 事件参数最多 {MAX_EVENT_PARAMS} 个"
        )));
    }
    for (name, value) in &event.params {
        if !valid_identifier(name, MAX_EVENT_NAME_LEN) {
            return Err(GaError::Validation("Analytics 事件参数名称无效".to_owned()));
        }
        if RESERVED_PARAM_NAMES
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
        {
            return Err(GaError::Validation(format!(
                "Analytics 事件参数 {name} 为保留字段"
            )));
        }
        validate_json_value(value, 0)?;
    }
    Ok(())
}

fn valid_identifier(value: &str, max_len: usize) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    value.len() <= max_len
        && first.is_ascii_alphabetic()
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn validate_json_value(value: &Value, depth: usize) -> Result<(), GaError> {
    if depth > MAX_JSON_DEPTH {
        return Err(GaError::Validation("Analytics 事件参数嵌套过深".to_owned()));
    }
    match value {
        Value::Array(items) => {
            if items.len() > MAX_COLLECTION_ITEMS {
                return Err(GaError::Validation("Analytics 事件参数数组过长".to_owned()));
            }
            for item in items {
                validate_json_value(item, depth + 1)?;
            }
        }
        Value::Object(map) => {
            if map.len() > MAX_COLLECTION_ITEMS {
                return Err(GaError::Validation("Analytics 事件参数对象过大".to_owned()));
            }
            for item in map.values() {
                validate_json_value(item, depth + 1)?;
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
    Ok(())
}
