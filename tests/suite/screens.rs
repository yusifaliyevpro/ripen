//! Compares whole screens, with colors, to the ones of the TypeScript version. They are recorded by
//! `oracle/record.mjs`.

use std::time::Duration;

use indexmap::IndexMap;
use ink_tui::ColorLevel;
use ink_tui::prelude::*;
use ink_tui::testing::{TestStdin, TestStdout, advance, render_to, set_color_level, settle};
use ripen::http::Request;
use ripen::registry::Registry;
use ripen::services::{SERVICES, Services};
use ripen::types::{DependencyType, OutdatedPackage, PackageManager, RipenConfig};
use ripen::ui::{ChangelogPanel, PackageList, SelfUpdatePrompt, Settings, TerminalOutputBox, VersionPicker};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::support::{FakeShell, answer, answer_json};
use crate::ui::Fake;

#[derive(Deserialize)]
struct Scenario {
    name: String,
    columns: usize,
    rows: usize,
    screen: String,
    props: Value,
    keys: Vec<String>,
    frame: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    name: String,
    current: String,
    wanted: String,
    latest: String,
    r#type: String,
    manager: Option<PackageManager>,
    #[serde(default)]
    selected: bool,
    target_version: Option<String>,
}

impl From<Package> for OutdatedPackage {
    fn from(package: Package) -> Self {
        Self {
            wanted: package.wanted,
            kind: match package.r#type.as_str() {
                "dependencies" => DependencyType::Dependencies,
                "devDependencies" => DependencyType::DevDependencies,
                _ => DependencyType::Global,
            },
            manager: package.manager,
            selected: package.selected,
            target_version: package.target_version,
            ..Self::new(package.name, package.current, package.latest)
        }
    }
}

fn get<T: DeserializeOwned>(props: &Value, name: &str) -> T {
    serde_json::from_value(props[name].clone()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

#[component]
fn LiveSettings(initial: RipenConfig) -> Element {
    let (config, set_config) = use_state(|| initial);
    jsx! { <Settings config={config} onConfigChange={move |config| set_config.set(config)} onClose={|| {}} /> }
}

/// Services that get their answers through the real registry code.
fn services(props: Value) -> Fake {
    let package: OutdatedPackage = get::<Package>(&props, "package").into();
    let http = move |request: &Request<'_>| {
        if request.url.contains("raw.githubusercontent.com") {
            let file = props["file"].as_str().filter(|_| request.url.ends_with("/HEAD/CHANGELOG.md"));
            return file.map_or_else(|| answer(404, ""), |file| answer(200, file));
        }
        if request.url.contains("api.github.com") {
            let status = props["releases"].as_u64();
            return status.map_or_else(|| answer_json(props["releases"].clone()), |status| answer(status as u16, ""));
        }
        if request.url.ends_with("/latest") {
            return answer_json(json!({ "version": "1.0.0", "repository": { "url": "https://github.com/o/r.git" } }));
        }
        answer_json(props["packument"].clone())
    };
    let registry = Registry::new(http, FakeShell::printing("", 1));
    let from = if package.current == package.latest { "" } else { &package.current };
    Fake {
        versions: Some(registry.fetch_versions(&package.name, &package.current)),
        changelog: Some(registry.fetch_changelog(&package.name, from, &package.latest, &|| {})),
        repo_url: registry.fetch_repo_url(&package.name),
        ..Fake::default()
    }
}

fn screen(name: &str, props: &Value) -> Element {
    match name {
        "list" => {
            let packages: Vec<Package> = get(props, "packages");
            let packages: Vec<OutdatedPackage> = packages.into_iter().map(Into::into).collect();
            let frequency: IndexMap<String, u64> = get(props, "frequency");
            jsx! {
                <PackageList
                    packages={Shared::new(packages)}
                    config={get::<RipenConfig>(props, "config")}
                    frequency={Shared::new(frequency)}
                    showAll={get::<bool>(props, "showAll")}
                    onToggle={|_| {}}
                    onToggleMany={|_| {}}
                    onSelectVersion={|_| {}}
                    onViewChangelog={|_| {}}
                    onConfirm={|| {}}
                />
            }
        }
        "settings" => jsx! { <LiveSettings initial={get::<RipenConfig>(props, "config")} /> },
        "loading" => jsx! {
            <TerminalOutputBox
                message={get::<String>(props, "message")}
                command={get::<String>(props, "command")}
                outputLines={get::<Vec<String>>(props, "outputLines")}
                maxLines={get::<usize>(props, "maxLines")}
            />
        },
        "self-update" => jsx! {
            <SelfUpdatePrompt
                currentVersion={get::<String>(props, "currentVersion")}
                latestVersion={get::<String>(props, "latestVersion")}
                onUpdate={|| {}}
                onSkip={|| {}}
            />
        },
        _ => {
            let services = Shared::from(std::rc::Rc::new(services(props.clone())) as std::rc::Rc<dyn Services>);
            let package: OutdatedPackage = get::<Package>(props, "package").into();
            let screen = if name == "versions" {
                jsx! { <VersionPicker package={package} onSelect={|_, _| {}} onCancel={|| {}} /> }
            } else {
                jsx! { <ChangelogPanel package={package} onClose={|| {}} /> }
            };
            jsx! { <SERVICES value={services}>{screen}</SERVICES> }
        }
    }
}

#[test]
fn look_like_the_ones_of_the_typescript_version() {
    set_color_level(ColorLevel::TrueColor);
    let mut differences = Vec::new();
    for line in include_str!("../fixtures/screens.jsonl").lines() {
        let scenario: Scenario = serde_json::from_str(line).unwrap();
        let stdout = TestStdout::new(scenario.columns);
        stdout.set_size(Some(scenario.columns), Some(scenario.rows));
        let options =
            RenderOptions { debug: true, exit_on_ctrl_c: false, patch_console: false, ..RenderOptions::default() };
        let app = render_to(stdout, TestStdin::new(), screen(&scenario.screen, &scenario.props), options);
        settle();
        for key in &scenario.keys {
            app.stdin.write(key);
            advance(Duration::from_millis(15));
        }
        if app.last_frame() != scenario.frame {
            let first = app
                .last_frame()
                .lines()
                .zip(scenario.frame.lines())
                .find(|(actual, expected)| actual != expected)
                .map(|(actual, expected)| format!("  actual:   {actual:?}\n  expected: {expected:?}"));
            differences.push(format!("{}:\n{}", scenario.name, first.unwrap_or_else(|| "  another height".to_owned())));
        }
    }
    assert!(differences.is_empty(), "{} screens differ\n{}", differences.len(), differences.join("\n"));
}
