use ripen::changelog_file::{github_slug, parse_changelog_file};

const KEEP_A_CHANGELOG: &str = "# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

- wip

## [5.5.0] - 2026-10-16

### Changed
- Updated `argparse` to v3.

## [5.4.3] - 2026-10-06

### Fixed
- Fixed loading a whitespace-only block scalar.

[5.5.0]: https://github.com/nodeca/js-yaml/compare/5.4.3...5.5.0
[5.4.3]: https://github.com/nodeca/js-yaml/compare/5.4.2...5.4.3
";

fn versions(text: &str) -> Vec<String> {
    parse_changelog_file(text).into_iter().map(|section| section.version).collect()
}

#[test]
fn splits_a_keep_a_changelog_file_into_versioned_sections_skipping_unreleased() {
    let sections = parse_changelog_file(KEEP_A_CHANGELOG);
    assert_eq!(versions(KEEP_A_CHANGELOG), ["5.5.0", "5.4.3"]);
    assert_eq!(sections[0].heading, "[5.5.0] - 2026-10-16");
    assert_eq!(sections[0].body, "### Changed\n- Updated `argparse` to v3.");
}

#[test]
fn drops_trailing_link_reference_definitions_from_the_last_section() {
    let sections = parse_changelog_file(KEEP_A_CHANGELOG);
    assert_eq!(sections[1].body, "### Fixed\n- Fixed loading a whitespace-only block scalar.");
}

#[test]
fn handles_changesets_and_conventional_changelog_headings() {
    let text = "# pkg
## 2.0.0
### Major Changes
- big
## [1.1.0](https://github.com/o/r/compare/v1.0.0...v1.1.0) (2024-01-01)
- feature
### v1.0.1 (2023-12-01)
- fix
## 1.0.0-beta.1
- first";
    assert_eq!(versions(text), ["2.0.0", "1.1.0", "1.0.1", "1.0.0-beta.1"]);
    assert_eq!(parse_changelog_file(text)[0].body, "### Major Changes\n- big");
}

#[test]
fn returns_no_sections_when_the_file_has_no_version_headings() {
    assert!(parse_changelog_file("# Changelog\n\nSee the website for release notes.").is_empty());
    assert!(parse_changelog_file("## 1.2\n## v1\n#1.2.3\n#### 1.2.3").is_empty());
}

#[test]
fn slugs_match_the_anchors_of_github() {
    assert_eq!(github_slug("[5.5.0] - 2026-10-16"), "550---2026-10-16");
    assert_eq!(github_slug("v1.0.1 (2023-12-01)"), "v101-2023-12-01");
    assert_eq!(github_slug("[1.1.0](https://github.com/o/r) (2024-01-01)"), "110-2024-01-01");
}
