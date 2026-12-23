use dailypaper_collector::time::{
    format_timestamp, is_valid_date, shanghai_today, shift_date, utc_now,
};

#[test]
fn validates_and_shifts_iso_dates_across_leap_years() {
    assert!(is_valid_date("2026-12-21"));
    assert!(is_valid_date("2024-02-29"));
    assert!(!is_valid_date("2023-02-29"));
    assert!(!is_valid_date("2026-13-01"));
    assert!(!is_valid_date("2026-1-01"));
    assert!(!is_valid_date("not-a-date"));
    assert_eq!(shift_date("2026-01-03", -7).as_deref(), Some("2025-12-27"));
    assert_eq!(shift_date("2024-03-01", -1).as_deref(), Some("2024-02-29"));
    assert_eq!(shift_date("2026-12-21", 0).as_deref(), Some("2026-12-21"));
    assert_eq!(shift_date("bad", -1), None);
}

#[test]
fn formats_known_timestamps_and_shanghai_dates() {
    assert_eq!(format_timestamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_timestamp(1_766_281_599), "2025-12-21T01:46:39Z");
    assert_eq!(
        shift_date(&format_timestamp(1_766_281_599)[..10], -20).as_deref(),
        Some("2025-12-01")
    );
    let now = utc_now();
    assert!(is_valid_date(&now[..10]));
    assert!(now.ends_with('Z'));
    let today = shanghai_today();
    assert!(is_valid_date(&today));
}

#[test]
fn parses_timestamps_and_formats_shanghai_values() {
    use dailypaper_collector::time::{
        now_seconds, parse_timestamp_seconds, shanghai_date, shanghai_iso, shanghai_minute_of_day,
    };

    assert_eq!(parse_timestamp_seconds("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        parse_timestamp_seconds("1970-01-01T08:00:00+08:00"),
        Some(0)
    );
    assert_eq!(
        parse_timestamp_seconds("2026-12-21T06:00:00.250+08:00"),
        Some(1_797_804_000)
    );
    assert_eq!(
        parse_timestamp_seconds("2026-12-20T22:00:00Z"),
        Some(1_797_804_000)
    );
    assert_eq!(
        parse_timestamp_seconds("2026-12-20T22:00:00-00:00"),
        Some(1_797_804_000)
    );
    assert_eq!(parse_timestamp_seconds("bad"), None);
    assert_eq!(parse_timestamp_seconds("2026-12-21 06:00:00Z"), None);
    assert_eq!(parse_timestamp_seconds("2026-12-21T24:00:00Z"), None);
    assert_eq!(parse_timestamp_seconds("2026-12-21T06:00:00+25:00"), None);

    let noon_shanghai = 1_797_912_000; // 2026-12-22T04:00:00Z = 12:00 Asia/Shanghai
    assert_eq!(shanghai_date(noon_shanghai), "2026-12-22");
    assert_eq!(shanghai_minute_of_day(noon_shanghai), 12 * 60);
    assert_eq!(shanghai_iso(noon_shanghai), "2026-12-22T12:00:00+08:00");
    assert_eq!(shanghai_date(1_797_897_599), "2026-12-22"); // 2026-12-21T23:59:59Z -> +8
    assert!(now_seconds() > 0);
}

#[test]
fn computes_signed_days_between_iso_dates() {
    use dailypaper_collector::time::days_between;

    assert_eq!(days_between("2026-12-23", "2026-12-23"), Some(0));
    assert_eq!(days_between("2026-12-23", "2026-12-30"), Some(7));
    assert_eq!(days_between("2024-02-28", "2024-03-01"), Some(2));
    assert_eq!(days_between("2026-12-30", "2026-12-23"), Some(-7));
    assert_eq!(days_between("bad", "2026-12-23"), None);
}
