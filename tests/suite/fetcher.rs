use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ripen::answers::Answers;
use ripen::detector::get_project_info;
use ripen::fetcher::{Fetcher, Progress, extract_json, parse_outdated, parse_yarn_outdated};
use ripen::http::{Http, Request};
use ripen::run::{RunResult, Shell};
use ripen::types::PackageManager::{Npm, Pnpm, Yarn};
use ripen::types::{DependencyType, FetchResult, OutdatedPackage, PackageManager, ProjectInfo};
use serde_json::{Value, json};

use crate::support::{FakeRegistry, FakeShell, TempDir, answer_json, names, offline, package, packument};

fn project(package_json: Value) -> ProjectInfo {
    let directory = TempDir::new();
    directory.write("package.json", package_json.to_string());
    get_project_info(directory.path())
}

fn with_dependencies(dependencies: Value) -> ProjectInfo {
    project(json!({ "dependencies": dependencies }))
}

fn silent() -> FakeShell {
    FakeShell::printing("", 0)
}

fn outdated(http: &dyn Http, project: &ProjectInfo, show_all: bool) -> FetchResult {
    let fetcher =
        Fetcher { http, shell: &silent(), answers: &Answers::default(), is_installed: &|_| true, on_progress: &|_| {} };
    fetcher.outdated(project, show_all)
}

// ── Projects ─────────────────────────────────────────────────────────

#[test]
fn reports_only_packages_with_a_newer_registry_version() {
    let registry = FakeRegistry::new(&[("react", packument("19.0.0")), ("zod", packument("3.22.0"))]);
    let project = with_dependencies(json!({ "react": "^18.0.0", "zod": "^3.22.0" }));
    let expected = OutdatedPackage {
        target_version: Some("19.0.0".to_owned()),
        range_prefix: "^".to_owned(),
        ..OutdatedPackage::new("react", "18.0.0", "19.0.0")
    };
    assert_eq!(outdated(&registry, &project, false), Ok(vec![expected]));
}

#[test]
fn tags_dev_dependencies_with_the_right_type() {
    let registry = FakeRegistry::new(&[("vitest", packument("2.0.0"))]);
    let packages = outdated(&registry, &project(json!({ "devDependencies": { "vitest": "^1.0.0" } })), false).unwrap();
    assert_eq!((names(&packages), packages[0].kind), (vec!["vitest"], DependencyType::DevDependencies));
}

#[test]
fn includes_up_to_date_packages_when_all_are_shown() {
    let registry = FakeRegistry::new(&[("zod", packument("3.22.0"))]);
    let packages = outdated(&registry, &with_dependencies(json!({ "zod": "^3.22.0" })), true).unwrap();
    assert_eq!(names(&packages), ["zod"]);
}

#[test]
fn returns_an_empty_list_when_there_are_no_dependencies() {
    assert_eq!(outdated(&FakeRegistry::default(), &project(json!({})), false), Ok(vec![]));
}

#[test]
fn ignores_dependencies_without_a_version() {
    let registry = FakeRegistry::new(&[("react", packument("19.0.0"))]);
    let project = with_dependencies(json!({ "react": "^18.0.0", "local": "file:../x", "any": "*", "broken": 1 }));
    assert_eq!(names(&outdated(&registry, &project, false).unwrap()), ["react"]);
    assert_eq!(registry.requests.into_inner().unwrap().len(), 1);
}

#[test]
fn errors_when_package_json_cannot_be_read() {
    let project = get_project_info(TempDir::new().path());
    assert!(outdated(&FakeRegistry::default(), &project, false).unwrap_err().contains("package.json"));
}

/// The project's directory is already gone here.
#[test]
fn uses_the_parsed_package_json_without_reading_it_again() {
    let project = with_dependencies(json!({ "react": "^18.0.0" }));
    assert!(fs::metadata(&project.cwd).is_err());
    let registry = FakeRegistry::new(&[("react", packument("19.0.0"))]);
    assert_eq!(names(&outdated(&registry, &project, false).unwrap()), ["react"]);
}

#[test]
fn errors_when_every_registry_request_fails() {
    let project = with_dependencies(json!({ "react": "^18.0.0" }));
    assert!(outdated(&FakeRegistry::default(), &project, false).unwrap_err().contains("npm registry"));
}

#[test]
fn reports_progress_up_to_the_last_package() {
    let registry = FakeRegistry::new(&["ink", "react", "zod"].map(|name| (name, packument("5.0.0"))));
    let progress = Mutex::new(Vec::new());
    let fetcher = Fetcher {
        http: &registry,
        shell: &silent(),
        answers: &Answers::default(),
        is_installed: &|_| true,
        on_progress: &|event| progress.lock().unwrap().push(event),
    };
    fetcher.outdated(&with_dependencies(json!({ "ink": "4", "react": "4", "zod": "4" })), false).unwrap();
    let progress = progress.into_inner().unwrap();
    let checked: Vec<_> = progress.iter().filter(|event| matches!(event, Progress::Checked(..))).collect();
    assert_eq!(checked, [0, 1, 2, 3].map(|count| Progress::Checked(count, 3)).iter().collect::<Vec<_>>());
    assert!(progress.contains(&Progress::Line("Checking react...".to_owned())));
}

#[test]
fn stays_within_the_major_version_of_pinned_packages() {
    let types = json!({
        "dist-tags": { "latest": "26.1.0" },
        "versions": { "24.0.0": {}, "24.5.0": {}, "26.0.0": {}, "26.1.0": {} },
        "time": {},
    });
    let registry = FakeRegistry::new(&[("@types/node", types)]);
    let check = |range: &str| outdated(&registry, &with_dependencies(json!({ "@types/node": range })), false).unwrap();
    assert_eq!(check("^24.0.0")[0].latest, "24.5.0");
    assert_eq!(check("^24.5.0"), []);
}

#[test]
fn compares_a_prerelease_with_the_tag_of_its_channel() {
    let next = json!({
        "dist-tags": { "latest": "15.0.5", "canary": "15.1.0-canary.3" },
        "versions": { "15.0.5": {}, "15.1.0-canary.3": {} },
        "time": { "15.1.0-canary.3": "2025-01-01T00:00:00.000Z" },
    });
    let registry = FakeRegistry::new(&[("next", next)]);
    let project = with_dependencies(json!({ "next": "^15.0.0-canary.1" }));
    let packages = outdated(&registry, &project, false).unwrap();
    assert_eq!(packages[0].latest, "15.1.0-canary.3");
    assert_eq!(packages[0].latest_published_at.as_deref(), Some("2025-01-01T00:00:00.000Z"));
}

#[test]
fn a_package_can_be_there_twice_with_different_channels() {
    let next = json!({
        "dist-tags": { "latest": "15.0.5", "canary": "15.1.0-canary.3" },
        "versions": { "15.0.5": {}, "15.1.0-canary.3": {} },
        "time": { "15.0.5": "2024-12-01T00:00:00.000Z", "15.1.0-canary.3": "2025-01-01T00:00:00.000Z" },
    });
    let registry = FakeRegistry::new(&[("next", next)]);
    let project = project(json!({
        "dependencies": { "next": "15.0.0" },
        "devDependencies": { "next": "15.0.0-canary.1" },
    }));
    let packages = outdated(&registry, &project, false).unwrap();
    let latest: Vec<&str> = packages.iter().map(|package| package.latest.as_str()).collect();
    assert_eq!(latest, ["15.0.5", "15.1.0-canary.3"]);
}

#[test]
fn tries_a_broken_request_three_times() {
    let project = with_dependencies(json!({ "react": "^18.0.0" }));
    let calls = AtomicUsize::new(0);
    let recovers = |_: &Request<'_>| {
        if calls.fetch_add(1, Ordering::Relaxed) < 2 { offline() } else { answer_json(packument("19.0.0")) }
    };
    assert_eq!(names(&outdated(&recovers, &project, false).unwrap()), ["react"]);
    assert_eq!(calls.swap(0, Ordering::Relaxed), 3);

    let fails = |_: &Request<'_>| {
        calls.fetch_add(1, Ordering::Relaxed);
        offline()
    };
    assert!(outdated(&fails, &project, false).is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

// ── Global packages ──────────────────────────────────────────────────

/// Check all package managers and return the result and the lines for the output box.
fn global(
    shell: &dyn Shell,
    http: &dyn Http,
    is_installed: fn(PackageManager) -> bool,
    show_all: bool,
    excluded: &[PackageManager],
) -> (Vec<OutdatedPackage>, Vec<String>) {
    let lines = Mutex::new(Vec::new());
    let on_progress = |event| {
        if let Progress::Line(line) = event {
            lines.lock().unwrap().push(line);
        }
    };
    let fetcher =
        Fetcher { http, shell, answers: &Answers::default(), is_installed: &is_installed, on_progress: &on_progress };
    let packages = fetcher.global_outdated(Path::new("."), show_all, excluded).unwrap();
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    (packages, lines)
}

fn commands(is_installed: fn(PackageManager) -> bool, show_all: bool, excluded: &[PackageManager]) -> Vec<String> {
    global(&silent(), &FakeRegistry::default(), is_installed, show_all, excluded).1
}

#[test]
fn shows_the_commands_of_every_manager() {
    let expected =
        ["$ npm outdated --global --json", "$ pnpm outdated --global --json", "$ yarn outdated --global --json"];
    assert_eq!(commands(|_| true, false, &[]), expected);
    let expected = ["$ npm list -g --depth=0 --json", "$ pnpm list -g --json", "$ yarn global list --depth=0 --json"];
    assert_eq!(commands(|_| true, true, &[]), expected);
}

#[test]
fn skips_managers_that_are_missing_or_excluded() {
    let without_yarn = ["$ npm outdated --global --json", "$ pnpm outdated --global --json"];
    assert_eq!(commands(|manager| manager != Yarn, false, &[]), without_yarn);
    assert_eq!(commands(|_| true, false, &[Pnpm, Yarn]), ["$ npm outdated --global --json"]);
    assert_eq!(commands(|_| true, true, &[Npm, Yarn]), ["$ pnpm list -g --json"]);
}

fn global_outdated(manager: PackageManager, shell: &dyn Shell) -> FetchResult {
    let http = FakeRegistry::default();
    let fetcher =
        Fetcher { http: &http, shell, answers: &Answers::default(), is_installed: &|_| true, on_progress: &|_| {} };
    fetcher.outdated_global(manager, Path::new("."))
}

#[test]
fn parses_npm_outdated_json_into_global_packages() {
    let output = json!({ "react": { "current": "18.0.0", "wanted": "18.2.0", "latest": "19.0.0" } });
    let expected = OutdatedPackage {
        wanted: "18.2.0".to_owned(),
        kind: DependencyType::Global,
        target_version: Some("19.0.0".to_owned()),
        ..OutdatedPackage::new("react", "18.0.0", "19.0.0")
    };
    assert_eq!(global_outdated(Npm, &FakeShell::printing(output.to_string(), 1)), Ok(vec![expected]));
}

#[test]
fn ignores_warnings_of_pnpm_in_front_of_the_json() {
    let output = "WARN deprecated\n{\"typescript\":{\"current\":\"5.0.0\",\"wanted\":\"5.2.0\",\"latest\":\"5.3.0\"}}";
    let packages = global_outdated(Pnpm, &FakeShell::printing(output, 1)).unwrap();
    assert_eq!((names(&packages), packages[0].latest.as_str()), (vec!["typescript"], "5.3.0"));
}

#[test]
fn parses_the_table_of_yarn() {
    let output = r#"{"type":"table","data":{"body":[["lodash","4.17.20","4.17.21","4.17.21","dependencies"]]}}"#;
    let packages = global_outdated(Yarn, &FakeShell::printing(output, 1)).unwrap();
    assert_eq!((names(&packages), packages[0].current.as_str()), (vec!["lodash"], "4.17.20"));
}

#[test]
fn treats_empty_output_as_no_outdated_packages() {
    assert_eq!(global_outdated(Npm, &silent()), Ok(vec![]));
}

#[test]
fn explains_what_went_wrong() {
    let fail = |stdout: &str, stderr: &str, exit_code| {
        let result = RunResult { stdout: stdout.to_owned(), stderr: stderr.to_owned(), exit_code: Some(exit_code) };
        global_outdated(Npm, &FakeShell(Ok(result))).unwrap_err()
    };
    assert_eq!(fail("", "boom", 2), "boom");
    assert_eq!(fail("", "", 2), "npm outdated exited with code 2");
    assert_eq!(fail("no json here", "the real error", 0), "the real error");
    assert!(fail(r#"{"react":{"current":"18.0.0"}}"#, "", 1).contains("Failed to parse"));
    let missing = FakeShell(Err(io::ErrorKind::NotFound.into()));
    assert!(global_outdated(Npm, &missing).unwrap_err().starts_with("Could not run npm:"));
}

#[test]
fn forwards_only_warnings_and_errors() {
    let stderr = "npm warn deprecated foo\nregular progress line\n".to_owned();
    let shell = FakeShell(Ok(RunResult { stdout: String::new(), stderr, exit_code: Some(0) }));
    let (_, lines) = global(&shell, &FakeRegistry::default(), |manager| manager == Npm, false, &[]);
    assert_eq!(lines, ["$ npm outdated --global --json", "npm warn deprecated foo"]);
}

fn installed(manager: PackageManager, output: &str, registry: &FakeRegistry) -> Vec<String> {
    let is_installed: fn(PackageManager) -> bool = match manager {
        Npm => |manager| manager == Npm,
        Pnpm => |manager| manager == Pnpm,
        _ => |manager| manager == Yarn,
    };
    let (packages, _) = global(&FakeShell::printing(output, 0), registry, is_installed, true, &[]);
    let describe = |package: &OutdatedPackage| {
        assert_eq!((package.kind, package.manager), (DependencyType::Global, Some(manager)));
        format!("{}@{} -> {}", package.name, package.current, package.latest)
    };
    packages.iter().map(describe).collect()
}

#[test]
fn lists_installed_packages_of_every_manager() {
    let registry = FakeRegistry::new(&[("a", packument("2.0.0")), ("@scope/b", packument("3.0.0"))]);
    let expected = ["a@1.0.0 -> 2.0.0", "@scope/b@1.2.3 -> 3.0.0"];
    let list = json!({ "dependencies": { "a": { "version": "1.0.0" }, "@scope/b": { "version": "1.2.3" } } });
    assert_eq!(installed(Npm, &list.to_string(), &registry), expected);
    assert_eq!(installed(Pnpm, &json!([list]).to_string(), &registry), expected);
    let tree = r#"{"type":"tree","data":{"trees":[{"name":"a@1.0.0"},{"name":"@scope/b@1.2.3"}]}}"#;
    assert_eq!(installed(Yarn, tree, &registry), expected);
}

// ── Parsers ──────────────────────────────────────────────────────────

#[test]
fn extracts_the_first_json_object() {
    assert_eq!(extract_json("{\"a\":1}"), Some("{\"a\":1}"));
    assert_eq!(extract_json("WARN foo\n{\"pkg\":{\"latest\":\"2\"}}"), Some("{\"pkg\":{\"latest\":\"2\"}}"));
    assert_eq!(extract_json("noise {\"a\":{\"b\":2}} trailing"), Some("{\"a\":{\"b\":2}}"));
    assert_eq!(extract_json("no json here"), None);
    let with_brace = r#"{"pkg":{"latest":"2","location":"/home/a}b/\"node_modules"}}"#;
    assert_eq!(extract_json(&format!("{with_brace}\nnotice")), Some(with_brace));
    assert_eq!(extract_json("WARN {not json}\n{\"a\":1}"), Some("{\"a\":1}"));
}

#[test]
fn fills_in_what_package_managers_leave_out() {
    let parse = |info: Value| parse_outdated(serde_json::from_value(json!({ "pkg": info })).unwrap()).remove(0);
    let package = parse(json!({ "latest": "1.0.0" }));
    assert_eq!((package.wanted.as_str(), package.current.as_str(), package.dependent.as_str()), ("1.0.0", "N/A", ""));
    assert_eq!(parse(json!({ "latest": "1.0.0", "dependent": "my-app" })).dependent, "my-app");
}

#[test]
fn reads_the_table_from_the_output_of_yarn() {
    let table = r#"{"type":"table","data":{"body":[["a","1.0.0","2.0.0","2.0.0","deps"]]}}"#;
    let expected = OutdatedPackage {
        dependent: "deps".to_owned(),
        kind: DependencyType::Global,
        target_version: Some("2.0.0".to_owned()),
        ..package("a")
    };
    assert_eq!(
        parse_yarn_outdated(&format!("garbage line\n{{\"type\":\"info\",\"data\":\"x\"}}\n{table}")),
        [expected]
    );
    assert_eq!(parse_yarn_outdated(r#"{"type":"info","data":"nothing"}"#), []);
    assert_eq!(parse_yarn_outdated(r#"{"type":"table","data":{"body":[[123,456]]}}"#), []);
}
