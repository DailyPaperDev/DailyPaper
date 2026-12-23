use std::time::{SystemTime, UNIX_EPOCH};

fn system_now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_prime = (month as i64 + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

fn parse_date(value: &str) -> Option<(i64, u32, u32)> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return None;
    }
    let year: i64 = value[0..4].parse().ok()?;
    let month: u32 = value[5..7].parse().ok()?;
    let day: u32 = value[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some((year, month, day))
}

pub fn is_valid_date(value: &str) -> bool {
    parse_date(value).is_some()
}

pub fn shift_date(value: &str, delta_days: i64) -> Option<String> {
    let (year, month, day) = parse_date(value)?;
    let days = days_from_civil(year, month, day) + delta_days;
    let (year, month, day) = civil_from_days(days);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

pub fn days_between(start: &str, end: &str) -> Option<i64> {
    let (start_year, start_month, start_day) = parse_date(start)?;
    let (end_year, end_month, end_day) = parse_date(end)?;
    Some(
        days_from_civil(end_year, end_month, end_day)
            - days_from_civil(start_year, start_month, start_day),
    )
}

pub fn format_timestamp(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn now_seconds() -> i64 {
    system_now_seconds()
}

pub(crate) fn parse_schedule_minutes(value: &str) -> Option<u32> {
    let (hour_text, minute_text) = value.split_once(':')?;
    if hour_text.is_empty()
        || hour_text.len() > 2
        || minute_text.len() != 2
        || !hour_text.bytes().all(|byte| byte.is_ascii_digit())
        || !minute_text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let hour: u32 = hour_text.parse().ok()?;
    let minute: u32 = minute_text.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(hour * 60 + minute)
}

pub fn parse_timestamp_seconds(value: &str) -> Option<i64> {
    let text = value.trim();
    if text.len() < 19 || text.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    let (year, month, day) = parse_date(&text[..10])?;
    let rest = &text[11..];
    let offset_index = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let mut time_part = &rest[..offset_index];
    let offset_part = &rest[offset_index..];
    if let Some(dot) = time_part.find('.') {
        let fraction = &time_part[dot + 1..];
        if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        time_part = &time_part[..dot];
    }
    if time_part.len() != 8 || time_part.as_bytes()[2] != b':' || time_part.as_bytes()[5] != b':' {
        return None;
    }
    let hour: i64 = time_part[0..2].parse().ok()?;
    let minute: i64 = time_part[3..5].parse().ok()?;
    let second: i64 = time_part[6..8].parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let offset_seconds: i64 = if offset_part.is_empty() || offset_part == "Z" || offset_part == "z"
    {
        0
    } else {
        let sign = if offset_part.starts_with('+') { 1 } else { -1 };
        let digits = &offset_part[1..];
        let (offset_hour, offset_minute) = if digits.len() == 5 && digits.as_bytes()[2] == b':' {
            (
                digits[0..2].parse::<i64>().ok()?,
                digits[3..5].parse::<i64>().ok()?,
            )
        } else if digits.len() == 4 {
            (
                digits[0..2].parse::<i64>().ok()?,
                digits[2..4].parse::<i64>().ok()?,
            )
        } else {
            return None;
        };
        if offset_hour > 23 || offset_minute > 59 {
            return None;
        }
        sign * (offset_hour * 3_600 + offset_minute * 60)
    };
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset_seconds)
}

pub fn shanghai_date(seconds: i64) -> String {
    let local = seconds + 8 * 3_600;
    let (year, month, day) = civil_from_days(local.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn shanghai_minute_of_day(seconds: i64) -> u32 {
    let local_seconds = (seconds + 8 * 3_600).rem_euclid(86_400);
    ((local_seconds / 3_600) * 60 + (local_seconds % 3_600) / 60) as u32
}

pub fn shanghai_iso(seconds: i64) -> String {
    let local = seconds + 8 * 3_600;
    let (year, month, day) = civil_from_days(local.div_euclid(86_400));
    let seconds_of_day = local.rem_euclid(86_400);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}+08:00")
}

pub fn utc_now() -> String {
    format_timestamp(system_now_seconds())
}

pub fn shanghai_today() -> String {
    // Asia/Shanghai has a fixed UTC+8 offset without daylight saving time.
    let seconds = system_now_seconds() + 8 * 3_600;
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}
