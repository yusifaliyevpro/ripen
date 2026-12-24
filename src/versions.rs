//! Parsing and comparing versions and ranges.

use std::cmp::Ordering;

/// Packages whose major version follows another program instead of being upgraded freely.
/// `@types/node` should match the Node.js version in use, so only its current major counts.
pub fn is_major_pinned(package: &str) -> bool {
    package == "@types/node"
}

/// The numbers of a version. Anything in front of them (`v`, `package@`) and after a dash is
/// ignored. Parts that aren't numbers are `None`.
pub fn parse_version(version: &str) -> Vec<Option<u64>> {
    let start = version.find(|character: char| character.is_ascii_digit()).unwrap_or(version.len());
    let numbers = version[start..].split('-').next().unwrap_or_default();
    // Like in JavaScript, nothing counts as zero.
    numbers.split('.').map(|part| if part.is_empty() { Some(0) } else { part.parse().ok() }).collect()
}

pub fn major(version: &str) -> Option<u64> {
    parse_version(version)[0]
}

/// `None` when something that isn't a number decides about it.
fn compare_numbers(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse_version(a), parse_version(b));
    for index in 0..3 {
        let part = |version: &[Option<u64>]| version.get(index).copied().unwrap_or(Some(0));
        let order = part(&a)?.cmp(&part(&b)?);
        if order.is_ne() {
            return Some(order);
        }
    }
    Some(Ordering::Equal)
}

/// Compare the numbers only, so that `1.2.0-rc.1` equals `1.2.0`.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    compare_numbers(a, b).unwrap_or(Ordering::Equal)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Identifier<'a> {
    // Numbers come before names.
    Number(u64),
    Name(&'a str),
}

/// `16.3.0-preview.6` has the identifiers `preview` and `6`.
fn prerelease_identifiers(version: &str) -> Vec<Identifier<'_>> {
    let Some((_, suffix)) = version.split_once('-') else { return Vec::new() };
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    suffix
        .split('.')
        .map(|part| match part.parse() {
            Ok(number) if is_number(part) => Identifier::Number(number),
            _ => Identifier::Name(part),
        })
        .collect()
}

/// The name of a pre-release's channel: `preview` for `16.3.0-preview.5`. `None` for stable
/// versions, and for pre-releases that only have numbers.
pub fn prerelease_channel(version: &str) -> Option<&str> {
    match prerelease_identifiers(version).into_iter().next() {
        Some(Identifier::Name(name)) => Some(name).filter(|name| !name.is_empty()),
        _ => None,
    }
}

/// Compare with the rules for pre-releases of semver §11.
pub fn compare_full_versions(a: &str, b: &str) -> Ordering {
    match compare_numbers(a, b) {
        Some(Ordering::Equal) => {}
        order => return order.unwrap_or(Ordering::Equal),
    }
    let (a, b) = (prerelease_identifiers(a), prerelease_identifiers(b));
    // A stable version is newer than all of its pre-releases.
    a.is_empty().cmp(&b.is_empty()).then_with(|| a.cmp(&b))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    compare_full_versions(latest, current).is_gt()
}

#[derive(PartialEq, Eq, Debug)]
pub struct BaseVersion<'a> {
    pub version: &'a str,
    /// Such as `^`.
    pub prefix: &'a str,
}

/// Split a range into its version and prefix. `None` for ranges without a version, such as `*`,
/// `latest`, or a URL.
pub fn parse_base_version(range: &str) -> Option<BaseVersion<'_>> {
    let range = range.strip_prefix("workspace:").unwrap_or(range);
    let end = range.find(|character| !"~^>=<".contains(character)).unwrap_or(range.len());
    let (prefix, version) = range.split_at(end);
    let version = version.trim();
    version.starts_with(|character: char| character.is_ascii_digit()).then_some(BaseVersion { version, prefix })
}
