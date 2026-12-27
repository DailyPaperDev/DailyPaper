use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha1::{Digest, Sha1};

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn unique_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{}-{nanos}-{counter}", std::process::id());
    format!("{prefix}-{}", &sha1_hex(seed.as_bytes())[..16])
}

pub fn utc_now_rfc3339() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = elapsed.as_secs();
    let millis = elapsed.subsec_millis();
    let days = (seconds / 86_400) as i64;
    let seconds_of_day = seconds % 86_400;
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn civil_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let shifted = days_since_epoch + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year as i32, month as u32, day as u32)
}

pub fn safe_component(value: &str, max_len: usize) -> String {
    let mut cleaned = String::new();
    for ch in value.trim().chars() {
        if cleaned.len() >= max_len {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            cleaned.push(ch);
        } else {
            cleaned.push('_');
        }
    }
    if cleaned.is_empty() {
        "item".to_owned()
    } else {
        cleaned
    }
}

pub fn is_sha1_hex(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut result: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        result.push('…');
    }
    result
}

pub fn decode_base64_image(raw: &str) -> Result<(Vec<u8>, Option<String>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("图片数据为空".to_owned());
    }
    let (encoded, media_type) = if let Some(rest) = trimmed.strip_prefix("data:") {
        let Some((metadata, payload)) = rest.split_once(',') else {
            return Err("图片 data URL 格式无效".to_owned());
        };
        let media_type = metadata
            .split(';')
            .next()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        (payload, media_type)
    } else {
        (trimmed, None)
    };
    let cleaned: String = encoded
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .collect();
    let bytes = STANDARD
        .decode(cleaned.as_bytes())
        .map_err(|_| "图片 base64 数据无效".to_owned())?;
    if bytes.is_empty() {
        return Err("图片数据为空".to_owned());
    }
    Ok((bytes, media_type))
}

pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn normalize_image_media_type(value: &str) -> String {
    let normalized = value.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "" | "image/jpg" | "image/jpeg" | "jpg" | "jpeg" => "image/jpeg".to_owned(),
        "image/png" | "png" => "image/png".to_owned(),
        "image/webp" | "webp" => "image/webp".to_owned(),
        "image/gif" | "gif" => "image/gif".to_owned(),
        "image/svg" | "image/svg+xml" | "svg" => "image/svg+xml".to_owned(),
        other if other.starts_with("image/") => other.to_owned(),
        _ => "image/png".to_owned(),
    }
}

pub fn is_svg_media_type(value: &str) -> bool {
    matches!(normalize_image_media_type(value).as_str(), "image/svg+xml")
}

pub fn image_extension(media_type: &str) -> &'static str {
    match normalize_image_media_type(media_type).as_str() {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "image/png" => "png",
        _ => "bin",
    }
}

pub fn media_type_from_extension(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "image/png",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_timestamp_has_rfc3339_shape() {
        let value = utc_now_rfc3339();
        assert_eq!(value.len(), 24);
        assert!(value.ends_with('Z'));
        assert!(value.contains('T'));
    }

    #[test]
    fn base64_data_url_decodes_media_type_and_payload() {
        let encoded = STANDARD.encode([1_u8, 2, 3, 4]);
        let (bytes, media) =
            decode_base64_image(&format!("data:image/png;base64,{encoded}")).expect("decode");
        assert_eq!(bytes, vec![1, 2, 3, 4]);
        assert_eq!(media.as_deref(), Some("image/png"));
    }

    #[test]
    fn normalizes_svg_media_types_and_extensions() {
        assert_eq!(normalize_image_media_type("image/svg+xml"), "image/svg+xml");
        assert_eq!(normalize_image_media_type("svg"), "image/svg+xml");
        assert!(is_svg_media_type("image/svg"));
        assert_eq!(image_extension("image/svg+xml"), "svg");
        assert_eq!(media_type_from_extension("svg"), "image/svg+xml");
    }

    #[test]
    fn safe_component_replaces_path_characters() {
        assert_eq!(safe_component("../a/b c", 32), "___a_b_c");
        assert_eq!(safe_component("", 32), "item");
    }
}
