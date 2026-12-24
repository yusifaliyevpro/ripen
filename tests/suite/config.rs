use ripen::config::Store;
use ripen::types::{Frequency, RipenConfig};

use crate::support::TempDir;

#[test]
fn returns_defaults_when_no_config_file_exists() {
    let config = Store::new(TempDir::new().path()).load_config();
    assert_eq!(config, RipenConfig::default());
    assert!(config.excluded_global_managers.is_empty());
}

#[test]
fn round_trips_a_saved_config() {
    let directory = TempDir::new();
    let store = Store::new(directory.path().join("new"));
    let custom =
        RipenConfig { group_by_scope: true, group_scopes: vec!["@heroui".to_owned()], ..RipenConfig::default() };
    store.save_config(&custom);
    assert_eq!(store.load_config(), custom);
}

#[test]
fn merges_a_partial_config_over_the_defaults() {
    let directory = TempDir::new();
    directory.write("config.json", r#"{"frequencySort": true}"#);
    let expected = RipenConfig { frequency_sort: true, ..RipenConfig::default() };
    assert_eq!(Store::new(directory.path()).load_config(), expected);
}

#[test]
fn falls_back_to_defaults_on_malformed_json() {
    let directory = TempDir::new();
    directory.write("config.json", "{ not valid json");
    assert_eq!(Store::new(directory.path()).load_config(), RipenConfig::default());
}

/// Both versions of ripen use the same file.
#[test]
fn writes_the_same_file_as_the_typescript_version() {
    let directory = TempDir::new();
    let text = r#"{
  "groupByScope": false,
  "groupScopes": [],
  "groupsOnTop": false,
  "frequencySort": false,
  "separateDevDeps": true,
  "sfwFirewall": false,
  "excludedGlobalManagers": [
    "yarn"
  ],
  "somethingNew": 1
}
"#;
    directory.write("config.json", text);
    let store = Store::new(directory.path());
    store.save_config(&store.load_config());
    assert_eq!(std::fs::read_to_string(directory.path().join("config.json")).unwrap(), text);
}

#[test]
fn returns_an_empty_map_when_nothing_is_tracked() {
    assert!(Store::new(TempDir::new().path()).load_frequency().is_empty());
}

#[test]
fn increments_counts_across_calls() {
    let directory = TempDir::new();
    let store = Store::new(directory.path());
    store.increment_frequency(["react", "zod"]);
    store.increment_frequency(["react"]);
    assert_eq!(store.load_frequency(), Frequency::from([("react".to_owned(), 2), ("zod".to_owned(), 1)]));
}

#[test]
fn round_trips_the_cached_latest_version() {
    let directory = TempDir::new();
    let store = Store::new(directory.path());
    assert_eq!(store.load_cached_latest_version(), None);
    store.save_cached_latest_version("2.5.0");
    assert_eq!(store.load_cached_latest_version().as_deref(), Some("2.5.0"));
}

#[test]
fn ignores_a_broken_update_cache() {
    let directory = TempDir::new();
    for text in ["{ not json", r#"{"latestVersion": 123}"#, "{}"] {
        directory.write("update-check.json", text);
        assert_eq!(Store::new(directory.path()).load_cached_latest_version(), None);
    }
}
