use rand::RngCore;
use serde::Serialize;

use crate::GaError;

pub fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0_u8; bytes];
    rand::rng().fill_bytes(&mut buffer);
    buffer.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn new_request_id() -> String {
    random_hex(16)
}

pub fn new_session_token() -> String {
    random_hex(32)
}

pub fn to_js_json<T: Serialize>(value: &T) -> Result<String, GaError> {
    let serialized = serde_json::to_string(value)?;
    Ok(serialized
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029"))
}
