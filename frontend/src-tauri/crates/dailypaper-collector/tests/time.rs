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
