use std::future::{pending, ready};
use std::time::{Duration, SystemTime};

use ink_tui::ansi::strip_ansi;
use ink_tui::prelude::*;
use ink_tui::testing::{TestInstance, TestStdin, TestStdout, advance, render_to, settle};
use ripen::fetcher::Progress;
use ripen::services::{SERVICES, Scan, Services, Task};
use ripen::types::DependencyType::{DevDependencies, Global};
use ripen::types::{
    ChangelogEntry, ChangelogFile, ChangelogResult, FetchResult, Frequency, Installation, OutdatedPackage,
    PackageManager, ProjectInfo, RegistryVersion, RipenConfig,
};
use ripen::ui::{App, ChangelogPanel, Outcome, PackageList, Settings, TerminalOutputBox, VersionPicker};

use crate::support::{Calls, DOWN, ESCAPE, PAGE_DOWN, RIGHT, UP, package, package_of};

/// Services with fixed answers. Questions without one are never answered.
#[derive(Default)]
pub struct Fake {
    pub cached_version: Option<String>,
    pub latest_version: Option<String>,
    pub latest_version_requests: Calls<Installation>,
    pub saved_versions: Calls<String>,
    pub outdated: Option<FetchResult>,
    pub versions: Option<Vec<RegistryVersion>>,
    pub changelog: Option<ChangelogResult>,
    pub changelog_requests: Calls<[String; 3]>,
    pub tries_file: bool,
    pub repo_url: String,
    pub config: RipenConfig,
    pub opened: Calls<String>,
    pub copied: Calls<String>,
    pub has_no_clipboard: bool,
    pub updated: Calls<String>,
}

impl<T: Clone> Default for Calls<T> {
    fn default() -> Self {
        Self::new()
    }
}

fn answer<T: Clone + 'static>(value: &Option<T>) -> Task<T> {
    match value {
        Some(value) => Box::pin(ready(value.clone())),
        None => Box::pin(pending()),
    }
}

impl Services for Fake {
    fn outdated(&self, _: Scan, on_progress: Box<dyn Fn(Progress)>) -> Task<FetchResult> {
        on_progress(Progress::Line("Checking react...".to_owned()));
        on_progress(Progress::Checked(1, 2));
        answer(&self.outdated)
    }

    fn versions(&self, _: &str, _: &str) -> Task<Vec<RegistryVersion>> {
        answer(&self.versions)
    }

    fn changelog(&self, package: &str, from: &str, to: &str, on_file: Box<dyn Fn()>) -> Task<ChangelogResult> {
        self.changelog_requests.add([package, from, to].map(str::to_owned));
        if self.tries_file {
            on_file();
        }
        answer(&self.changelog)
    }

    fn repo_url(&self, _: &str) -> Task<String> {
        answer(&Some(self.repo_url.clone()))
    }

    fn latest_version(&self, installation: Installation) -> Task<Option<String>> {
        self.latest_version_requests.add(installation);
        answer(&Some(self.latest_version.clone()))
    }

    fn prepare_github_token(&self) {}

    fn load_config(&self) -> RipenConfig {
        self.config.clone()
    }

    fn save_config(&self, _: &RipenConfig) {}

    fn load_frequency(&self) -> Frequency {
        Frequency::new()
    }

    fn increment_frequency(&self, packages: &[&str]) {
        packages.iter().for_each(|package| self.updated.add((*package).to_owned()));
    }

    fn load_cached_latest_version(&self) -> Option<String> {
        self.cached_version.clone()
    }

    fn save_cached_latest_version(&self, version: &str) {
        self.saved_versions.add(version.to_owned());
    }

    fn open_in_browser(&self, url: &str) {
        self.opened.add(url.to_owned());
    }

    fn copy_to_clipboard(&self, text: &str) -> bool {
        self.copied.add(text.to_owned());
        !self.has_no_clipboard
    }
}

impl From<Fake> for Shared<Fake> {
    fn from(fake: Fake) -> Self {
        Self::new(fake)
    }
}

fn show_on(rows: usize, element: Element) -> TestInstance {
    let stdout = TestStdout::new(100);
    stdout.set_size(Some(100), Some(rows));
    let options = RenderOptions { debug: true, exit_on_ctrl_c: false, patch_console: false, ..Default::default() };
    let app = render_to(stdout, TestStdin::new(), element, options);
    settle();
    app
}

fn show(element: Element) -> TestInstance {
    show_on(24, element)
}

pub fn with_services(fake: &Shared<Fake>, element: Element) -> TestInstance {
    let services = Shared::from(fake.clone().into_rc() as std::rc::Rc<dyn Services>);
    show(jsx! { <SERVICES value={services}>{element}</SERVICES> })
}

fn text(app: &TestInstance) -> String {
    strip_ansi(&app.last_frame()).into_owned()
}

fn lines(app: &TestInstance) -> Vec<String> {
    text(app).split('\n').map(str::to_owned).collect()
}

#[track_caller]
fn assert_shows(app: &TestInstance, expected: &str) {
    assert!(text(app).contains(expected), "{expected:?} is missing in\n{}", text(app));
}

#[track_caller]
fn assert_hides(app: &TestInstance, unexpected: &str) {
    assert!(!text(app).contains(unexpected), "{unexpected:?} is in\n{}", text(app));
}

fn press(app: &TestInstance, keys: &[&str]) {
    for key in keys {
        app.stdin.write(key);
        // Escape only counts once nothing follows it.
        advance(Duration::from_millis(50));
    }
}

// ── App ──────────────────────────────────────────────────────────────

fn app(fake: &Shared<Fake>) -> TestInstance {
    let project =
        ProjectInfo { manager: PackageManager::Npm, cwd: ".".into(), name: "demo".to_owned(), package_json: None };
    let app = jsx! {
        <App
            project={project}
            global={false}
            showAll={false}
            version="1.0.0"
            installation={Installation::from(PackageManager::Npm)}
        />
    };
    with_services(fake, app)
}

#[test]
fn ctrl_c_cancels() {
    let app = app(&Fake::default().into());
    assert_shows(&app, "ripen");
    assert_shows(&app, "Checking for outdated packages… (1/2)");
    assert_shows(&app, "Checking react...");
    app.stdin.write("\x03");
    assert_eq!(app.wait_for_result().unwrap(), Some(Outcome::Cancelled));
}

#[test]
fn ends_right_away_when_everything_is_up_to_date() {
    let app = app(&Fake { outdated: Some(Ok(vec![])), ..Fake::default() }.into());
    assert_eq!(app.wait_for_result().unwrap(), Some(Outcome::Empty));
}

#[test]
fn shows_why_the_scan_failed() {
    let app = app(&Fake { outdated: Some(Err("no network".to_owned())), ..Fake::default() }.into());
    assert_shows(&app, "✗ Could not fetch outdated packages");
    assert_shows(&app, "no network");
}

#[test]
fn copies_the_command_for_the_selected_packages() {
    let fake = Shared::new(Fake { outdated: Some(Ok(vec![package("react"), package("zod")])), ..Fake::default() });
    let app = app(&fake);
    press(&app, &["\r"]);
    assert_eq!(fake.copied.all(), [""; 0], "nothing is selected");
    press(&app, &[DOWN, " ", "\r"]);
    assert_eq!(app.wait_for_result().unwrap(), Some(Outcome::Copied));
    assert_eq!(fake.copied.all(), ["npm add react@2.0.0"]);
    assert_eq!(fake.updated.all(), ["react"]);
}

#[test]
fn hands_over_the_command_when_there_is_no_clipboard() {
    let outdated = Some(Ok(vec![package("react")]));
    let app = app(&Fake { outdated, has_no_clipboard: true, ..Fake::default() }.into());
    press(&app, &[DOWN, " ", "\r"]);
    assert_eq!(app.wait_for_result().unwrap(), Some(Outcome::NotCopied("npm add react@2.0.0".to_owned())));
}

#[test]
fn picks_another_version() {
    let versions = ["2.0.0", "1.5.0", "1.0.0"].map(|version| version_of(version, 1));
    let fake = Shared::new(Fake {
        outdated: Some(Ok(vec![package("react")])),
        versions: Some(versions.into()),
        ..Fake::default()
    });
    let app = app(&fake);
    press(&app, &[DOWN, "v"]);
    assert_shows(&app, "Pick version — react");
    press(&app, &[DOWN, "\r"]);
    assert_shows(&app, "1 selected");
    press(&app, &["\r"]);
    assert_eq!(fake.copied.all(), ["npm add react@1.5.0"]);
}

#[test]
fn keeps_the_position_in_the_list_while_other_screens_are_open() {
    let app = app(&Fake { outdated: Some(Ok(vec![package("a"), package("b")])), ..Fake::default() }.into());
    press(&app, &[DOWN, DOWN, "s"]);
    assert_shows(&app, "-- settings");
    assert_hides(&app, "navigate packages");
    press(&app, &[ESCAPE]);
    assert!(lines(&app).iter().any(|line| line.contains("❯ ") && line.contains(" b ")));
}

#[test]
fn offers_to_update_ripen_first() {
    let fake = Shared::new(Fake { cached_version: Some("9.0.0".to_owned()), ..Fake::default() });
    let updated = app(&fake);
    assert_shows(&updated, "A new version is available!  1.0.0 → 9.0.0");
    press(&updated, &["\r"]);
    assert_eq!(updated.wait_for_result().unwrap(), Some(Outcome::Copied));
    assert_eq!(fake.copied.all(), ["npm add -g ripencli@9.0.0"]);
    let skipped = app(&fake);
    press(&skipped, &[DOWN, "\r"]);
    assert_shows(&skipped, "Checking for outdated packages…");
}

// ── Package list ─────────────────────────────────────────────────────

fn list(packages: Vec<OutdatedPackage>, config: RipenConfig, calls: &Calls<String>, is_active: bool) -> Element {
    let log = |name: &'static str| {
        let calls = calls.clone();
        move |argument: usize| calls.add(format!("{name} {argument}"))
    };
    let many = calls.clone();
    jsx! {
        <PackageList
            packages={Shared::new(packages)}
            config={config}
            frequency={Shared::new(Frequency::new())}
            isActive={is_active}
            onToggle={log("toggle")}
            onToggleMany={move |indices: Vec<usize>| many.add(format!("toggle {indices:?}"))}
            onSelectVersion={log("version")}
            onViewChangelog={log("changelog")}
            onConfirm={|| {}}
        />
    }
}

fn show_list(rows: usize, packages: Vec<OutdatedPackage>) -> TestInstance {
    show_on(rows, list(packages, RipenConfig::default(), &Calls::new(), true))
}

fn many(prefix: &str, count: usize) -> Vec<OutdatedPackage> {
    (0..count).map(|index| package(&format!("{prefix}-{index}"))).collect()
}

fn two_groups(dependencies: usize, dev_dependencies: usize) -> Vec<OutdatedPackage> {
    let dev =
        many("dev", dev_dependencies).into_iter().map(|package| OutdatedPackage { kind: DevDependencies, ..package });
    many("dep", dependencies).into_iter().chain(dev).collect()
}

#[test]
fn shows_which_package_manager_owns_each_global_package() {
    let global = |name, manager| OutdatedPackage { manager: Some(manager), ..package_of(Global, name) };
    let app = show_list(
        24,
        vec![
            global("typescript", PackageManager::Npm),
            global("typescript", PackageManager::Pnpm),
            global("serve", PackageManager::Yarn),
        ],
    );
    let lines = lines(&app);
    assert!(lines.iter().any(|line| line.contains("current") && line.contains("manager")));
    let managers: Vec<_> = lines
        .iter()
        .filter(|line| line.contains("typescript") || line.contains("serve"))
        .filter_map(|line| line.split_whitespace().nth(3))
        .collect();
    assert_eq!(managers, ["yarn", "npm", "pnpm"]);
}

#[test]
fn has_no_manager_column_for_project_dependencies() {
    assert_hides(&show_list(24, vec![package("react")]), "manager");
}

#[test]
fn shows_names_group_and_count() {
    let app = show_list(24, vec![package("react"), package("zod")]);
    for expected in ["react", "zod", "Dependencies (2)", "2 outdated"] {
        assert_shows(&app, expected);
    }
}

#[test]
fn keeps_header_and_footer_in_place_whatever_is_in_the_list() {
    for rows in [24, 30] {
        for packages in [many("a", 2), many("a", 20), two_groups(1, 1), two_groups(4, 8), two_groups(6, 8)] {
            let app = show_list(rows, packages);
            let lines = lines(&app);
            assert_eq!(lines.len(), rows - 2);
            assert!(lines[0].contains("ripen"));
            assert_eq!(lines[1].trim(), "");
            assert!(lines[2].contains("navigate"));
            assert!(lines.last().unwrap().contains("selected"));
        }
    }
    let app = show_list(24, two_groups(4, 8));
    assert_shows(&app, "Dependencies (4)");
    assert_shows(&app, "Dev Dependencies (8)");
}

#[test]
fn shows_more_rows_as_the_terminal_grows() {
    let shown = |rows| text(&show_list(rows, many("p", 20))).matches('○').count();
    assert!(shown(40) > shown(20));
}

#[test]
fn scrolls_with_the_focused_row() {
    let app = show_list(20, many("p", 20));
    assert_shows(&app, "↓ 13 below");
    press(&app, &[PAGE_DOWN, PAGE_DOWN]);
    assert_shows(&app, "↑ 7 above   ↓ 6 below");
    assert_shows(&app, "14/20");
}

#[test]
fn flags_a_major_version_bump_but_not_a_minor_one() {
    let app = show_list(
        24,
        vec![OutdatedPackage::new("react", "18.0.0", "19.0.0"), OutdatedPackage::new("zod", "3.20.0", "3.22.0")],
    );
    assert_eq!(text(&app).matches("⚠ major").count(), 1);
}

#[test]
fn acts_on_the_focused_row() {
    let calls = Calls::new();
    let app = show(list(vec![package("react"), package("zod")], RipenConfig::default(), &calls, true));
    press(&app, &[" ", DOWN, " ", "v", DOWN, "c"]);
    assert_eq!(calls.all(), ["toggle [0, 1]", "toggle 0", "version 0", "changelog 1"]);
}

/// Rows are skipped unless their own package changed.
#[test]
fn updates_only_the_row_of_the_package_that_changed() {
    let app =
        app(&Fake { outdated: Some(Ok(vec![package("a"), package("b"), package("c")])), ..Fake::default() }.into());
    let marks = || -> Vec<char> { text(&app).chars().filter(|mark| "◉○".contains(*mark)).collect() };
    press(&app, &[DOWN, DOWN, " "]);
    assert_eq!(marks(), ['○', '◉', '○']);
    press(&app, &[DOWN, " ", UP, " "]);
    assert_eq!(marks(), ['○', '○', '◉']);
}

#[test]
fn ignores_input_while_it_is_not_active() {
    let calls = Calls::new();
    let app = show(list(vec![package("react")], RipenConfig::default(), &calls, false));
    press(&app, &[" "]);
    assert!(calls.all().is_empty());
}

#[test]
fn collapses_and_expands_scopes() {
    let config =
        RipenConfig { group_by_scope: true, group_scopes: vec!["@heroui".to_owned()], ..RipenConfig::default() };
    let packages = vec![package("@heroui/react"), package("@heroui/theme"), package("zod")];
    let app = show(list(packages, config, &Calls::new(), true));
    assert_shows(&app, "▶");
    assert_hides(&app, "@heroui/react");
    press(&app, &[DOWN, RIGHT]);
    assert_shows(&app, "▼");
    assert_shows(&app, "@heroui/react");
    press(&app, &["\x1b[D"]);
    assert_hides(&app, "@heroui/react");
}

#[test]
fn tab_goes_from_group_to_group() {
    let app = show_list(30, two_groups(3, 3));
    let focused_header =
        |app: &TestInstance| lines(app).iter().find(|line| line.starts_with('❯')).map(|line| line.contains("Dev"));
    assert_eq!(focused_header(&app), Some(false));
    press(&app, &[DOWN, "\t"]);
    assert_eq!(focused_header(&app), Some(true));
    press(&app, &["\t"]);
    assert_eq!(focused_header(&app), Some(false));
}

// ── Loading ──────────────────────────────────────────────────────────

#[test]
fn the_loading_screen_is_as_high_as_the_terminal() {
    let show = |command: &str, output: &[&str]| {
        let output: Vec<String> = output.iter().map(|line| (*line).to_owned()).collect();
        show_on(
            30,
            jsx! {
                <TerminalOutputBox message="Checking…" command={command} outputLines={output} maxLines={6} />
            },
        )
    };
    let app = show("Checking npm registry…", &["Checking tsdown...", "Checking typescript..."]);
    for expected in ["Checking…", "$ Checking npm registry…", "Checking tsdown...", "Checking typescript..."] {
        assert_shows(&app, expected);
    }
    assert_eq!(lines(&app).len(), 30);
    assert!(lines(&app)[1].contains("ripen - interactive dependency updater"));
    assert_eq!(lines(&show("", &[])).len(), 30);
}

// ── Settings ─────────────────────────────────────────────────────────

/// Settings that apply what is changed.
#[component]
fn LiveSettings(initial: RipenConfig, changes: Shared<Calls<RipenConfig>>, closed: Shared<Calls<()>>) -> Element {
    let (config, set_config) = use_state(|| initial);
    let on_change = move |config: RipenConfig| {
        changes.add(config.clone());
        set_config.set(config);
    };
    jsx! { <Settings config={config} onConfigChange={on_change} onClose={move || closed.add(())} /> }
}

struct SettingsTest {
    app: TestInstance,
    changes: Calls<RipenConfig>,
    closed: Calls<()>,
}

fn settings_on(rows: usize, config: RipenConfig) -> SettingsTest {
    let (changes, closed) = (Calls::new(), Calls::new());
    let element = jsx! {
        <LiveSettings initial={config} changes={Shared::new(changes.clone())} closed={Shared::new(closed.clone())} />
    };
    SettingsTest { app: show_on(rows, element), changes, closed }
}

fn settings(config: RipenConfig) -> SettingsTest {
    settings_on(24, config)
}

fn with_scopes(scopes: &[&str]) -> RipenConfig {
    let group_scopes = scopes.iter().map(|scope| (*scope).to_owned()).collect();
    RipenConfig { group_by_scope: true, group_scopes, ..RipenConfig::default() }
}

#[test]
fn the_settings_have_a_stable_height() {
    for config in [RipenConfig::default(), with_scopes(&["@a", "@b", "@c"])] {
        let lines = lines(&settings(config).app);
        assert_eq!(lines.len(), 22);
        assert!(lines[21].contains("esc back"));
    }
}

#[test]
fn toggles_settings() {
    let test = settings(RipenConfig::default());
    for label in ["Sort by update frequency", "Separate dev dependencies", "Enable scope grouping", "SFW firewall"] {
        assert_shows(&test.app, label);
    }
    press(&test.app, &[" ", DOWN, " "]);
    let changes = test.changes.all();
    assert!(changes[0].frequency_sort && changes[0].separate_dev_deps);
    assert!(changes[1].frequency_sort && !changes[1].separate_dev_deps);
    press(&test.app, &[ESCAPE]);
    assert_eq!(test.closed.all().len(), 1);
}

const TO_MANAGERS: [&str; 5] = [DOWN; 5];

#[test]
fn excludes_and_includes_package_managers() {
    let test = settings(RipenConfig::default());
    for manager in ["[x] npm", "[x] pnpm", "[x] yarn"] {
        assert_shows(&test.app, manager);
    }
    press(&test.app, &TO_MANAGERS);
    press(&test.app, &[RIGHT, " "]);
    assert_shows(&test.app, "[ ] pnpm");
    press(&test.app, &[" "]);
    let excluded: Vec<_> = test.changes.all().into_iter().map(|config| config.excluded_global_managers).collect();
    assert_eq!(excluded, [vec![PackageManager::Pnpm], vec![]]);
}

#[test]
fn refuses_to_exclude_the_last_package_manager() {
    let excluded_global_managers = vec![PackageManager::Pnpm, PackageManager::Yarn];
    let test = settings(RipenConfig { excluded_global_managers, ..RipenConfig::default() });
    press(&test.app, &TO_MANAGERS);
    press(&test.app, &[" "]);
    assert!(test.changes.all().is_empty());
}

#[test]
fn adds_and_removes_scopes() {
    let test = settings(with_scopes(&["@a"]));
    press(&test.app, &TO_MANAGERS);
    press(&test.app, &[DOWN, "a", "her", "oui", "x", "\x7f", "\r"]);
    assert_eq!(test.changes.all().last().unwrap().group_scopes, ["@a", "@heroui"]);
    press(&test.app, &[DOWN, DOWN]);
    assert_shows(&test.app, "@heroui  d to remove");
    press(&test.app, &["d"]);
    assert_eq!(test.changes.all().last().unwrap().group_scopes, ["@a"]);
    assert_shows(&test.app, "@a  d to remove");
}

#[test]
fn scrolls_the_settings_on_a_short_terminal() {
    let test = settings_on(14, with_scopes(&["@a", "@b", "@c"]));
    let check = |visible: &str, hidden: &str| {
        let lines = lines(&test.app);
        assert_eq!(lines.len(), 12);
        assert!(lines[0].contains("ripen -- settings"));
        assert!(lines[11].contains("esc back"));
        assert_shows(&test.app, visible);
        assert_hides(&test.app, hidden);
    };
    check("Sort by update frequency", "@c");
    press(&test.app, &[DOWN; 9]);
    check("@c  d to remove", "Sort by update frequency");
    press(&test.app, &[UP; 9]);
    check("Sort by update frequency", "@c");
}

// ── Version picker ───────────────────────────────────────────────────

/// A date in the form that npm uses.
fn hours_ago(hours: u64) -> String {
    let time = SystemTime::now() - Duration::from_secs(hours * 60 * 60);
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let (mut year, mut days) = (1970, seconds / 86_400);
    let length = |year: u64| if year.is_multiple_of(4) { 366 } else { 365 };
    while days >= length(year) {
        days -= length(year);
        year += 1;
    }
    let mut month = 0;
    let months = [31, length(year) - 337, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    format!("{year}-{:02}-{:02}T{hour:02}:{minute:02}:{second:02}.000Z", month + 1, days + 1)
}

fn version_of(version: &str, hours: u64) -> RegistryVersion {
    RegistryVersion { version: version.to_owned(), date: hours_ago(hours), tag: None }
}

fn picker(versions: Option<Vec<RegistryVersion>>) -> TestInstance {
    let fake = Fake { versions, ..Fake::default() };
    let package = OutdatedPackage::new("ripencli", "1.0.0", "1.1.3");
    with_services(&fake.into(), jsx! { <VersionPicker package={package} onSelect={|_, _| {}} onCancel={|| {}} /> })
}

#[test]
fn shows_different_ages_for_versions_of_the_same_day() {
    let app = picker(Some(vec![version_of("1.1.3", 1), version_of("1.1.2", 5), version_of("1.1.1", 20)]));
    for age in [" 1h", " 5h", " 20h"] {
        assert_shows(&app, age);
    }
}

#[test]
fn long_versions_do_not_make_the_picker_higher() {
    let short: Vec<_> = (0..10).map(|index| version_of(&format!("19.2.{}", 10 - index), index)).collect();
    let mut long = short.clone();
    long[0].version = "19.3.0-canary-d5736f09-20260500".to_owned();
    long[1].version = "19.3.0-canary-d5736f09-20260501".to_owned();
    let height = |versions| {
        let app = picker(Some(versions));
        assert_shows(&app, "Pick version");
        lines(&app).len()
    };
    assert_eq!(height(short), height(long));
}

#[test]
fn says_when_versions_are_loading_or_missing() {
    assert_shows(&picker(None), "fetching versions…");
    let app = picker(Some(vec![]));
    assert_shows(&app, "Could not fetch versions.");
    assert_shows(&app, "current: 1.0.0");
}

// ── Changelog ────────────────────────────────────────────────────────

const REPO: &str = "https://github.com/o/r";

fn entry(version: &str, body: &str) -> ChangelogEntry {
    ChangelogEntry { version: version.to_owned(), body: body.to_owned(), url: String::new() }
}

fn notes(entries: Vec<ChangelogEntry>) -> Shared<Fake> {
    let changelog = Some(ChangelogResult { entries, ..ChangelogResult::default() });
    Shared::new(Fake { changelog, repo_url: REPO.to_owned(), ..Fake::default() })
}

fn panel_of(package: OutdatedPackage, fake: &Shared<Fake>) -> TestInstance {
    with_services(fake, jsx! { <ChangelogPanel package={package} onClose={|| {}} /> })
}

fn panel(fake: &Shared<Fake>) -> TestInstance {
    panel_of(OutdatedPackage::new("ripencli", "1.0.0", "1.1.0"), fake)
}

fn long_body(prefix: &str) -> String {
    (0..60).map(|index| format!("{prefix} {index} end")).collect::<Vec<_>>().join("\n")
}

#[test]
fn says_what_is_loading() {
    assert_shows(&panel(&Fake::default().into()), "fetching release notes");
    assert_shows(&panel(&Fake { tries_file: true, ..Fake::default() }.into()), "trying CHANGELOG.md");
}

#[test]
fn renders_release_notes() {
    let app = panel(&notes(vec![entry("v1.1.0", "## Features\n- shiny **new** thing")]));
    for expected in ["Changelog — ripencli", "1.0.0 → 1.1.0", "Features", "• shiny new thing"] {
        assert_shows(&app, expected);
    }
}

#[test]
fn suggests_what_to_do_without_notes() {
    let app = panel(&notes(vec![]));
    assert_shows(&app, "No GitHub release notes found");
    assert_shows(&app, "releases page");
    let changelog = Some(ChangelogResult { is_rate_limited: true, ..ChangelogResult::default() });
    let app = panel(&Fake { changelog, repo_url: REPO.to_owned(), ..Fake::default() }.into());
    assert_shows(&app, "rate limit");
    assert_shows(&app, "gh auth login");
}

/// The chosen version doesn't matter, not even when it is older than the current one.
#[test]
fn always_shows_the_changes_from_current_to_latest() {
    for target in ["1.5.0", "0.5.0"] {
        let fake = notes(vec![entry("v2.0.0", "notes")]);
        let package = OutdatedPackage { target_version: Some(target.to_owned()), ..package("ripencli") };
        let app = panel_of(package, &fake);
        assert_eq!(fake.changelog_requests.all(), [["ripencli", "1.0.0", "2.0.0"]]);
        assert_shows(&app, "1.0.0 → 2.0.0");
        assert_hides(&app, target);
    }
}

#[test]
fn switches_between_releases_without_moving_anything() {
    let app = panel(&notes(vec![entry("v1.0.5", "one short line"), entry("v1.1.0", &long_body("b"))]));
    assert_shows(&app, "v1.0.5 (1/2)");
    let height = lines(&app).len();
    press(&app, &[RIGHT]);
    assert_shows(&app, "v1.1.0 (2/2)");
    assert_eq!(lines(&app).len(), height);
}

#[test]
fn has_the_same_height_while_loading() {
    let loaded = panel(&notes(vec![entry("v1.1.0", "short note")]));
    assert_eq!(lines(&panel(&Fake::default().into())).len(), lines(&loaded).len());
}

#[test]
fn scrolls_the_notes() {
    let app = panel(&notes(vec![entry("v1.0.5", &long_body("a")), entry("v1.1.0", &long_body("b"))]));
    assert_shows(&app, "a 0 end");
    assert_hides(&app, "a 59 end");
    press(&app, &[DOWN]);
    assert_hides(&app, "a 0 end");
    assert_shows(&app, "a 1 end");
    press(&app, &[UP]);
    assert_shows(&app, "a 0 end");

    press(&app, &[PAGE_DOWN; 10]);
    assert_shows(&app, "a 59 end");
    // It didn't go past the end, so one step back is visible at once.
    press(&app, &[UP]);
    assert_hides(&app, "a 59 end");
    assert_shows(&app, "a 58 end");

    press(&app, &[RIGHT]);
    assert_shows(&app, "b 0 end");
}

#[test]
fn opens_pages_in_the_browser() {
    let url = "https://github.com/o/r/releases/tag/v1.1.0".to_owned();
    let fake = notes(vec![ChangelogEntry { url: url.clone(), ..entry("v1.1.0", "notes") }]);
    let app = panel(&fake);
    assert_shows(&app, "o open release");
    press(&app, &["o"]);
    assert_shows(&app, "opened in browser");
    advance(Duration::from_secs(2));
    assert_hides(&app, "opened in browser");
    press(&app, &["r"]);
    assert_eq!(fake.opened.all(), [url, format!("{REPO}/releases")]);
}

#[test]
fn closes_on_escape() {
    let closed = Calls::new();
    let log = closed.clone();
    let element = jsx! { <ChangelogPanel package={package("a")} onClose={move || log.add(())} /> };
    let app = with_services(&notes(vec![]), element);
    press(&app, &[ESCAPE]);
    assert_eq!(closed.all().len(), 1);
}

const FILE_URL: &str = "https://github.com/o/r/blob/HEAD/CHANGELOG.md";

fn from_file(entries: Vec<ChangelogEntry>, is_structured: bool) -> Shared<Fake> {
    let file = ChangelogFile { name: "CHANGELOG.md".to_owned(), url: FILE_URL.to_owned(), is_structured };
    let changelog = Some(ChangelogResult { entries, is_rate_limited: false, file: Some(file) });
    Shared::new(Fake { changelog, repo_url: REPO.to_owned(), ..Fake::default() })
}

#[test]
fn navigates_the_sections_of_a_changelog_file_like_releases() {
    let section = |version| ChangelogEntry { url: format!("{FILE_URL}#x"), ..entry(version, "notes") };
    let fake = from_file(vec![section("1.0.5"), section("1.1.0")], true);
    let app = panel(&fake);
    for expected in ["(1/2)", "from CHANGELOG.md", "open section", "full changelog"] {
        assert_shows(&app, expected);
    }
    press(&app, &["r"]);
    assert_eq!(fake.opened.all(), [FILE_URL]);
}

#[test]
fn shows_an_unstructured_changelog_file_as_a_single_page() {
    let app = panel(&from_file(vec![entry("CHANGELOG.md", &long_body("line"))], false));
    assert_shows(&app, "line 0 end");
    assert_shows(&app, "Showing full CHANGELOG.md");
    assert_hides(&app, "releases");
    press(&app, &[DOWN]);
    assert_shows(&app, "line 1 end");
    assert_hides(&app, "line 0 end");
}
