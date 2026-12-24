use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use ripen::http::{Http, Request, Response};
use ripen::registry::Registry;
use ripen::run::{RunResult, Shell};
use ripen::types::{ChangelogEntry, ChangelogFile, ChangelogResult, Installation, PackageManager};
use serde_json::{Value, json};

use crate::support::{FakeShell, answer, answer_json, offline};

/// Without a GitHub token.
fn registry<H: Http>(http: H) -> Registry<H, FakeShell> {
    Registry::new(http, FakeShell::printing("", 1))
}

fn always(status: u16, body: Value) -> impl Http {
    move |_: &Request<'_>| answer(status, body.to_string())
}

// ── Versions ─────────────────────────────────────────────────────────

const NPM: Installation = Installation::PackageManager(PackageManager::Npm);

/// What is asked for, and the version that ripen makes of the answer.
fn latest_version(installation: Installation, answer: impl Fn() -> io::Result<Response> + Send + Sync) -> [String; 2] {
    let asked = Mutex::new(Vec::new());
    let http = |request: &Request<'_>| {
        asked.lock().unwrap().push(request.url.to_owned());
        // npm answers with 406 when asked for abbreviated metadata here.
        assert!(request.headers.is_empty());
        answer()
    };
    let version = registry(http).fetch_latest_version(installation);
    [asked.into_inner().unwrap().join(" "), version.unwrap_or_else(|| "none".to_owned())]
}

#[test]
fn asks_npm_for_the_latest_version_when_installed_with_a_package_manager() {
    let url = "https://registry.npmjs.org/ripencli/latest";
    for manager in [PackageManager::Npm, PackageManager::Pnpm, PackageManager::Yarn, PackageManager::Bun] {
        assert_eq!(latest_version(manager.into(), || answer_json(json!({ "version": "3.4.5" }))), [url, "3.4.5"]);
    }
    assert_eq!(latest_version(NPM, || answer_json(json!({ "version": 42 }))), [url, "none"]);
}

#[test]
fn asks_crates_io_for_the_latest_version_when_built_by_cargo_or_pnpm() {
    let url = "https://index.crates.io/ri/pe/ripencli";
    // Versions are in the order in which they were published.
    let lines = [
        json!({ "name": "ripencli", "vers": "2.9.0", "deps": [], "yanked": false }),
        json!({ "name": "ripencli", "vers": "2.10.0", "deps": [], "yanked": false }),
        json!({ "name": "ripencli", "vers": "2.8.1", "deps": [], "yanked": false }),
        json!({ "name": "ripencli", "vers": "2.11.0", "deps": [], "yanked": true }),
        json!({ "name": "ripencli", "vers": "3.0.0-rc.1", "deps": [], "yanked": false }),
    ];
    let index = lines.map(|line| line.to_string() + "\n").concat();
    for installation in [Installation::Cargo, Installation::PnpmCrate] {
        assert_eq!(latest_version(installation, || answer(200, index.as_str())), [url, "2.10.0"]);
        assert_eq!(latest_version(installation, || answer(200, "<html>")), [url, "none"]);
    }
}

#[test]
fn asks_github_for_the_latest_version_when_downloaded_from_there() {
    let url = "https://github.com/yusifaliyevpro/ripen/releases/latest";
    // GitHub redirects to the newest release.
    let ends_at = |address: &str| {
        let url = address.to_owned();
        move || Ok(Response { url: url.clone(), ..answer(200, "<html>")? })
    };
    for installation in [Installation::Download, Installation::PnpmRelease] {
        let release = ends_at("https://github.com/yusifaliyevpro/ripen/releases/tag/v3.4.5");
        assert_eq!(latest_version(installation, release), [url, "3.4.5"]);
        let no_releases = ends_at("https://github.com/yusifaliyevpro/ripen/releases");
        assert_eq!(latest_version(installation, no_releases), [url, "none"]);
    }
}

#[test]
fn finds_no_latest_version_without_an_answer() {
    for installation in [NPM, Installation::Cargo, Installation::Download] {
        assert_eq!(latest_version(installation, || answer(500, "{}"))[1], "none");
        assert_eq!(latest_version(installation, offline)[1], "none");
    }
}

fn some_versions() -> Value {
    json!({
        "dist-tags": { "latest": "2.0.0", "next": "3.0.0-rc.1" },
        "versions": { "1.0.0": {}, "2.0.0": {}, "2.0.0-beta.1": {}, "3.0.0-rc.1": {} },
        "time": {
            "1.0.0": "2024-01-01T00:00:00.000Z",
            "2.0.0": "2025-01-01T06:30:00.000Z",
            "3.0.0-rc.1": "2025-06-01T00:00:00.000Z",
        },
    })
}

fn versions(packument: Value, package: &str, current: &str) -> Vec<String> {
    let versions = registry(always(200, packument)).fetch_versions(package, current);
    versions.into_iter().map(|version| version.version).collect()
}

#[test]
fn lists_versions_newest_first_and_hides_untagged_prereleases() {
    assert_eq!(versions(some_versions(), "pkg", ""), ["3.0.0-rc.1", "2.0.0", "1.0.0"]);
}

#[test]
fn shows_prereleases_of_the_same_channel() {
    let expected = ["3.0.0-rc.1", "2.0.0", "2.0.0-beta.1", "1.0.0"];
    assert_eq!(versions(some_versions(), "pkg", "2.0.0-beta.0"), expected);
}

#[test]
fn attaches_tags_and_the_full_publish_time() {
    let versions = registry(always(200, some_versions())).fetch_versions("pkg", "2.0.0-beta.0");
    assert_eq!(versions[1].tag.as_deref(), Some("latest"));
    assert_eq!(versions[1].date, "2025-01-01T06:30:00.000Z");
    assert_eq!((&versions[2].tag, versions[2].date.as_str()), (&None, ""));
}

#[test]
fn has_no_versions_when_something_goes_wrong() {
    assert_eq!(registry(always(404, json!({}))).fetch_versions("pkg", ""), []);
    assert_eq!(registry(always(200, json!({ "versions": "not-an-object" }))).fetch_versions("pkg", ""), []);
}

#[test]
fn lists_only_the_latest_of_other_majors_for_pinned_packages() {
    let packument = json!({
        "dist-tags": { "latest": "26.1.0" },
        "versions": { "22.5.0": {}, "24.0.0": {}, "24.5.0": {}, "26.0.0": {}, "26.1.0": {} },
        "time": {},
    });
    assert_eq!(versions(packument, "@types/node", "24.0.0"), ["26.1.0", "24.5.0", "24.0.0", "22.5.0"]);
}

#[test]
fn derives_the_repository_from_the_manifest() {
    let fetch = |repository: Value| {
        registry(always(200, json!({ "version": "1.0.0", "repository": repository }))).fetch_repo_url("pkg")
    };
    let expected = "https://github.com/facebook/react";
    assert_eq!(fetch(json!({ "url": "git+https://github.com/facebook/react.git" })), expected);
    assert_eq!(fetch(json!("git@github.com:facebook/react.git")), expected);
    assert_eq!(fetch(json!("https://github.com/facebook/react/tree/main/packages/react")), expected);
    assert_eq!(fetch(json!("https://gitlab.com/a/b")), "");
    assert_eq!(fetch(Value::Null), "");
}

#[test]
fn asks_only_once_for_each_package() {
    let requests = AtomicUsize::new(0);
    let is_offline = AtomicBool::new(true);
    let http = |_: &Request<'_>| {
        requests.fetch_add(1, Ordering::Relaxed);
        if is_offline.load(Ordering::Relaxed) {
            return offline();
        }
        answer_json(
            json!({ "version": "1.0.0", "repository": "github:x", "dist-tags": {}, "versions": {}, "time": {} }),
        )
    };
    let registry = registry(http);
    let ask = || {
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| registry.fetch_repo_url("pkg"));
                scope.spawn(|| registry.fetch_versions("pkg", ""));
            }
        });
        requests.swap(0, Ordering::Relaxed)
    };
    assert_eq!(ask(), 8, "failures aren't remembered");
    is_offline.store(false, Ordering::Relaxed);
    assert_eq!(ask(), 2);
    assert_eq!(ask(), 0);
}

#[test]
fn keeps_only_characters_github_allows_in_a_repository() {
    let cases = [
        ("git+https://github.com/my-org/my_repo.js.git#main", "https://github.com/my-org/my_repo.js"),
        ("https://github.com/a/b\"&echo INJECTED&\"", "https://github.com/a/b"),
        ("https://github.com/a/b$(id)", "https://github.com/a/b"),
        ("https://github.com/a/b`id`", "https://github.com/a/b"),
        ("https://github.com/a\"&calc&\"/b", ""),
    ];
    for (repository, expected) in cases {
        let registry = registry(always(200, json!({ "version": "1.0.0", "repository": repository })));
        assert_eq!(registry.fetch_repo_url("pkg"), expected, "{repository}");
    }
}

// ── Changelogs ───────────────────────────────────────────────────────

fn release(tag: &str, body: &str) -> Value {
    json!({ "tag_name": tag, "body": body, "html_url": format!("url {tag}"), "draft": false, "prerelease": false })
}

/// A package with a repository, whose releases and files are given.
struct Repo {
    directory: Option<&'static str>,
    releases: (u16, Value),
    files: Vec<(&'static str, &'static str)>,
}

impl Repo {
    fn with_releases(releases: Vec<Value>) -> Self {
        Self { directory: None, releases: (200, releases.into()), files: Vec::new() }
    }

    fn with_files(files: &[(&'static str, &'static str)]) -> Self {
        Self { files: files.to_vec(), ..Self::with_releases(Vec::new()) }
    }
}

impl Http for Repo {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        if request.url.contains("registry.npmjs.org") {
            let repository = json!({ "url": "https://github.com/owner/repo.git", "directory": self.directory });
            return answer_json(json!({ "version": "1.0.0", "repository": repository }));
        }
        if request.url == "https://api.github.com/repos/owner/repo/releases?per_page=30" {
            return answer(self.releases.0, self.releases.1.to_string());
        }
        let path = request.url.strip_prefix("https://raw.githubusercontent.com/owner/repo/HEAD/").unwrap();
        let file = self.files.iter().find(|(name, _)| *name == path);
        file.map_or_else(|| answer(404, "404"), |(_, text)| answer(200, *text))
    }
}

fn changelog(repo: Repo, from: &str, to: &str) -> ChangelogResult {
    registry(repo).fetch_changelog("pkg", from, to, &|| {})
}

fn entries(result: &ChangelogResult) -> Vec<(&str, &str)> {
    result.entries.iter().map(|entry| (entry.version.as_str(), entry.body.as_str())).collect()
}

#[test]
fn returns_the_releases_of_the_range_oldest_first() {
    let releases = vec![release("v2.0.0", "two"), release("v1.5.0", "one-five"), release("v1.0.0", "one")];
    let result = changelog(Repo::with_releases(releases), "1.0.0", "2.0.0");
    assert_eq!(entries(&result), [("v1.5.0", "one-five"), ("v2.0.0", "two")]);
}

#[test]
fn skips_drafts_and_prereleases() {
    let (mut draft, mut prerelease) = (release("v1.9.0", ""), release("v1.8.0", ""));
    draft["draft"] = true.into();
    prerelease["prerelease"] = true.into();
    let result = changelog(Repo::with_releases(vec![release("v2.0.0", "stable"), draft, prerelease]), "1.0.0", "2.0.0");
    assert_eq!(entries(&result), [("v2.0.0", "stable")]);
}

#[test]
fn shows_the_history_of_the_major_version_when_up_to_date() {
    let releases = ["v2.2.0", "v2.1.0", "v2.0.0", "v1.5.0"].map(|tag| release(tag, ""));
    let result = changelog(Repo::with_releases(releases.into()), "", "2.1.0");
    assert_eq!(entries(&result), [("v2.0.0", ""), ("v2.1.0", "")]);
}

#[test]
fn falls_back_to_the_newest_release_when_the_range_matches_nothing() {
    let releases = vec![release("v1.2.0", "newest"), release("v1.1.0", "older")];
    assert_eq!(entries(&changelog(Repo::with_releases(releases), "5.0.0", "6.0.0")), [("v1.2.0", "newest")]);
}

#[test]
fn has_no_entries_without_a_repository_or_with_invalid_releases() {
    let empty = ChangelogResult::default();
    let without = registry(always(200, json!({ "version": "1.0.0" })));
    assert_eq!(without.fetch_changelog("pkg", "1.0.0", "2.0.0", &|| {}), empty);
    let invalid = Repo::with_releases(vec![json!({ "tag_name": 123, "draft": "nope" })]);
    assert_eq!(changelog(invalid, "1.0.0", "2.0.0"), empty);
}

const CHANGELOG: &str = "# Changelog
## [2.0.0] - 2024-02-01
- two
## [1.5.0] - 2024-01-01
- one-five
## [1.0.0] - 2023-01-01
- one";
const FILE_URL: &str = "https://github.com/owner/repo/blob/HEAD/CHANGELOG.md";

#[test]
fn parses_a_changelog_file_when_there_are_no_releases() {
    let tries = AtomicUsize::new(0);
    let result =
        registry(Repo::with_files(&[("CHANGELOG.md", CHANGELOG)])).fetch_changelog("pkg", "1.0.0", "2.0.0", &|| {
            tries.fetch_add(1, Ordering::Relaxed);
        });
    assert_eq!(tries.into_inner(), 1);
    assert_eq!(entries(&result), [("1.5.0", "- one-five"), ("2.0.0", "- two")]);
    assert_eq!(result.entries[1].url, format!("{FILE_URL}#200---2024-02-01"));
    let file = ChangelogFile { name: "CHANGELOG.md".to_owned(), url: FILE_URL.to_owned(), is_structured: true };
    assert_eq!(result.file, Some(file));
}

#[test]
fn shows_the_whole_file_when_no_section_matches() {
    for (text, from, to) in [("# Changelog\n\nSee our blog.\n", "1.0.0", "2.0.0"), (CHANGELOG, "5.0.0", "6.0.0")] {
        let result = changelog(Repo::with_files(&[("CHANGELOG.md", text)]), from, to);
        let body = text.trim().to_owned();
        let expected = ChangelogEntry { version: "CHANGELOG.md".to_owned(), body, url: FILE_URL.to_owned() };
        assert_eq!(result.entries, [expected]);
        assert!(!result.file.unwrap().is_structured);
    }
}

#[test]
fn prefers_the_changelog_file_of_the_package_in_a_monorepo() {
    let files = [("packages/pkg/CHANGELOG.md", "## 2.0.0\n- pkg two"), ("CHANGELOG.md", "## 2.0.0\n- root two")];
    let repo = Repo { directory: Some("./packages/pkg/"), ..Repo::with_files(&files) };
    let result = changelog(repo, "1.0.0", "2.0.0");
    assert_eq!(entries(&result), [("2.0.0", "- pkg two")]);
    assert_eq!(result.file.unwrap().name, "packages/pkg/CHANGELOG.md");
}

#[test]
fn reports_the_rate_limit_only_without_a_changelog_file() {
    let limited = |files| Repo { releases: (403, Value::Null), ..Repo::with_files(files) };
    let result = changelog(limited(&[("CHANGELOG.md", CHANGELOG)]), "1.0.0", "2.0.0");
    assert_eq!((result.entries.len(), result.is_rate_limited), (2, false));
    let result = changelog(limited(&[]), "1.0.0", "2.0.0");
    assert_eq!(result, ChangelogResult { is_rate_limited: true, ..ChangelogResult::default() });
}

#[test]
fn does_not_fetch_a_file_when_releases_cover_the_range() {
    let http = |request: &Request<'_>| {
        assert!(!request.url.contains("raw.githubusercontent"));
        Repo::with_releases(vec![release("v2.0.0", "release two")]).get(request)
    };
    let result = registry(http).fetch_changelog("pkg", "1.0.0", "2.0.0", &|| panic!("no file is needed"));
    assert_eq!((entries(&result), &result.file), (vec![("v2.0.0", "release two")], &None));
}

// ── GitHub token ─────────────────────────────────────────────────────

struct CountingShell(AtomicUsize);

impl Shell for &CountingShell {
    fn run(
        &self,
        program: &str,
        arguments: &[&str],
        _: Option<&Path>,
        _: &(dyn Fn(&str) + Sync),
    ) -> io::Result<RunResult> {
        assert_eq!((program, arguments), ("gh", &["auth", "token"][..]));
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(RunResult { stdout: "test-token\n".to_owned(), stderr: String::new(), exit_code: Some(0) })
    }
}

#[test]
fn asks_for_the_github_token_once_and_sends_it_to_github_only() {
    let shell = CountingShell(AtomicUsize::new(0));
    let http = |request: &Request<'_>| {
        let has_token = request.headers.contains(&("authorization", "Bearer test-token"));
        assert_eq!(has_token, request.url.starts_with("https://api.github.com/"));
        Repo::with_releases(vec![release("v2.0.0", "")]).get(request)
    };
    let registry = Registry::new(http, &shell);
    assert_eq!(registry.github_token(), Some("test-token"));
    assert_eq!(registry.fetch_changelog("pkg", "1.0.0", "2.0.0", &|| {}).entries.len(), 1);
    assert_eq!(shell.0.load(Ordering::Relaxed), 1);
}
