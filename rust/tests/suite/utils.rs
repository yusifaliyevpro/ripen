use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ripen::utils::{format_age, is_from_today};

/// 2026-08-01T12:00:00Z
fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_785_585_600)
}

#[test]
fn formats_ages_in_the_largest_unit_that_fits() {
    for (date, age) in [
        ("2026-08-01T11:55:00.000Z", "5m"),
        ("2026-07-31T15:00:00.000Z", "21h"),
        ("2026-07-29T12:00:00.000Z", "3d"),
        ("2026-06-02T12:00:00.000Z", "2mo"),
        ("2024-08-01T12:00:00.000Z", "2y"),
    ] {
        assert_eq!(format_age(date, now()), age, "{date}");
    }
}

#[test]
fn switches_units_exactly_at_each_boundary() {
    for (date, age) in [
        ("2026-08-01T11:00:00.000Z", "1h"),
        ("2026-08-01T11:01:00.000Z", "59m"),
        ("2026-07-31T12:00:00.000Z", "1d"),
        ("2026-07-31T13:00:00.000Z", "23h"),
        ("2026-07-02T12:00:00.000Z", "1mo"),
        ("2025-08-01T12:00:00.000Z", "1y"),
    ] {
        assert_eq!(format_age(date, now()), age, "{date}");
    }
}

#[test]
fn has_no_age_for_dates_that_are_missing_broken_or_in_the_future() {
    for date in ["", "2026-08-01T13:00:00.000Z", "yesterday", "2026-08-01"] {
        assert_eq!(format_age(date, now()), "", "{date}");
    }
}

#[test]
fn knows_what_is_from_today() {
    assert!(is_from_today("2026-07-31T12:00:01.000Z", now()));
    assert!(!is_from_today("2026-07-31T12:00:00.000Z", now()));
}
