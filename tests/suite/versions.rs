use std::cmp::Ordering::{Equal, Greater, Less};

use ripen::versions::{
    BaseVersion, compare_full_versions, compare_versions, is_major_pinned, is_newer_version, parse_base_version,
    parse_version, prerelease_channel,
};

fn numbers(version: &str) -> Vec<u64> {
    parse_version(version).into_iter().map(Option::unwrap).collect()
}

#[test]
fn splits_a_version_into_its_numbers() {
    assert_eq!(numbers("1.2.3"), [1, 2, 3]);
    assert_eq!(numbers("v9.3.0"), [9, 3, 0]);
    assert_eq!(numbers("package@v2.1.0"), [2, 1, 0]);
    assert_eq!(numbers("16.3.0-preview.5"), [16, 3, 0]);
    assert_eq!(numbers("6"), [6]);
    assert_eq!(numbers("6.2"), [6, 2]);
}

#[test]
fn orders_by_major_then_minor_then_patch() {
    assert_eq!(compare_versions("2.0.0", "1.9.9"), Greater);
    assert_eq!(compare_versions("1.2.0", "1.1.9"), Greater);
    assert_eq!(compare_versions("1.1.2", "1.1.1"), Greater);
    assert_eq!(compare_versions("1.0.0", "2.0.0"), Less);
    assert_eq!(compare_versions("1.1.1", "1.1.1"), Equal);
}

#[test]
fn treats_missing_segments_as_zero() {
    assert_eq!(compare_versions("1.2", "1.2.0"), Equal);
    assert_eq!(compare_versions("1.3", "1.2.9"), Greater);
}

#[test]
fn ignores_the_prerelease_suffix_when_only_comparing_numbers() {
    assert_eq!(compare_versions("1.2.0", "1.2.0-rc.1"), Equal);
}

#[test]
fn knows_the_channel_of_a_prerelease() {
    assert_eq!(prerelease_channel("16.3.0-preview.5"), Some("preview"));
    assert_eq!(prerelease_channel("3.0.0-beta.8"), Some("beta"));
    assert_eq!(prerelease_channel("1.2.3"), None);
    assert_eq!(prerelease_channel("1.0.0-0"), None);
}

#[test]
fn compares_prereleases_like_semver() {
    assert_eq!(compare_full_versions("2.0.0", "1.0.0"), Greater);
    assert_eq!(compare_full_versions("1.0.0", "1.0.0"), Equal);
    assert_eq!(compare_full_versions("1.2.0", "1.2.0-rc.1"), Greater);
    assert_eq!(compare_full_versions("1.2.0-rc.1", "1.2.0"), Less);
    assert_eq!(compare_full_versions("1.2.0-rc.2", "1.2.0-rc.1"), Greater);
    assert_eq!(compare_full_versions("16.3.0-preview.10", "16.3.0-preview.9"), Greater);
    assert_eq!(compare_full_versions("1.0.0-beta", "1.0.0-beta.1"), Less);
    assert_eq!(compare_full_versions("1.0.0-1", "1.0.0-alpha"), Less);
}

#[test]
fn is_only_newer_when_strictly_greater() {
    assert!(is_newer_version("1.0.0", "1.1.0"));
    assert!(!is_newer_version("1.0.0", "1.0.0"));
    assert!(!is_newer_version("1.0.0", "0.9.0"));
    assert!(is_newer_version("16.3.0-preview.5", "16.3.0-preview.6"));
    assert!(is_newer_version("3.0.0-beta.8", "3.0.0"));
    assert!(!is_newer_version("3.0.0", "3.0.0-beta.8"));
}

#[test]
fn never_updates_versions_it_does_not_understand() {
    assert!(!is_newer_version("1.x", "1.2.3"));
}

#[test]
fn splits_a_range_into_version_and_prefix() {
    for (range, version, prefix) in [
        ("^9.3.0", "9.3.0", "^"),
        ("~1.2.3", "1.2.3", "~"),
        (">=2.0.0", "2.0.0", ">="),
        ("1.2.3", "1.2.3", ""),
        ("workspace:^1.0.0", "1.0.0", "^"),
        ("6", "6", ""),
        ("^6.2", "6.2", "^"),
    ] {
        assert_eq!(parse_base_version(range), Some(BaseVersion { version, prefix }));
    }
}

#[test]
fn has_no_version_for_unparseable_ranges() {
    for range in ["*", "latest", "git+https://github.com/x/y.git", "file:../local", ""] {
        assert_eq!(parse_base_version(range), None);
    }
}

#[test]
fn pins_the_major_version_of_node_types() {
    assert!(is_major_pinned("@types/node"));
    assert!(!is_major_pinned("react"));
}
