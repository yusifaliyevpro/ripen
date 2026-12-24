use ink_tui::prelude::*;
use ink_tui::testing::{TestInstance, render, settle};
use ripen::hooks::{use_packages, use_self_update, use_terminal_output};
use ripen::types::PackageManager::{Bun, Npm, Pnpm, Yarn};
use ripen::types::{Installation, OutdatedPackage};

use crate::support::package;
use crate::ui::{Fake, with_services};

// ── use_packages ─────────────────────────────────────────────────────

/// Shows the selection as zeros and ones, and changes it by key.
#[component]
fn PackagesProbe(initial: Vec<OutdatedPackage>) -> Element {
    let packages = use_packages();
    let change = packages.change();
    use_effect(move || change.set(initial), ());
    use_input(move |input, _| match input {
        "o" => change.toggle_one(1),
        "a" => change.toggle_many(vec![0, 1, 2]),
        "p" => change.toggle_many(vec![0, 2]),
        "t" => change.toggle_many(vec![0]),
        "V" => change.choose_version(1, "3.0.0".to_owned(), "2020-01-01T00:00:00Z".to_owned()),
        _ => {}
    });
    let selected: String = packages.list.iter().map(|package| if package.selected { '1' } else { '0' }).collect();
    let targets: Vec<&str> =
        packages.list.iter().map(|package| package.target_version.as_deref().unwrap_or("-")).collect();
    jsx! { <Text>{selected} " " {targets.join(",")}</Text> }
}

fn packages(selected: [bool; 3]) -> TestInstance {
    let names = ["a", "b", "c"].into_iter().zip(selected);
    let initial: Vec<_> = names.map(|(name, selected)| OutdatedPackage { selected, ..package(name) }).collect();
    render(jsx! { <PackagesProbe initial={initial} /> })
}

#[track_caller]
fn assert_selects(app: &TestInstance, key: &str, expected: &str) {
    app.stdin.write(key);
    assert_eq!(app.last_frame().split(' ').next(), Some(expected));
}

#[test]
fn toggling_one_flips_only_that_package() {
    let app = packages([false; 3]);
    assert_selects(&app, "o", "010");
    assert_selects(&app, "o", "000");
}

#[test]
fn toggling_many_selects_all_unless_they_already_are() {
    assert_selects(&packages([false; 3]), "a", "111");
    assert_selects(&packages([true; 3]), "a", "000");
    assert_selects(&packages([false, true, false]), "a", "111");
}

#[test]
fn toggling_many_only_touches_the_given_packages() {
    assert_selects(&packages([false; 3]), "p", "101");
    assert_selects(&packages([true, false, true]), "t", "001");
}

#[test]
fn choosing_a_version_selects_the_package() {
    let app = packages([false; 3]);
    app.stdin.write("V");
    assert_eq!(app.last_frame(), "010 -,3.0.0,-");
}

// ── use_self_update ──────────────────────────────────────────────────

#[component]
fn SelfUpdateProbe(installation: Installation) -> Element {
    let update = use_self_update("1.0.0", installation);
    jsx! { <Text>{format!("{} {:?} {}", update.has_update, update.latest_version, update.command(false))}</Text> }
}

fn self_update(cached: Option<&str>, installation: impl Into<Installation>) -> String {
    let fake = Fake { cached_version: cached.map(str::to_owned), ..Fake::default() };
    with_services(&fake.into(), jsx! { <SelfUpdateProbe installation={installation.into()} /> }).last_frame()
}

#[test]
fn decides_about_the_update_from_the_cache() {
    assert!(self_update(Some("2.0.0"), Pnpm).starts_with("true Some(\"2.0.0\")"));
    assert!(self_update(Some("1.0.0"), Pnpm).starts_with("false"));
    assert!(self_update(Some("0.9.0"), Pnpm).starts_with("false"));
    assert!(self_update(None, Pnpm).starts_with("false None"));
}

#[test]
fn builds_the_update_command_of_each_manager() {
    for (manager, command) in [
        (Pnpm, "pnpm add -g ripencli@2.0.0"),
        (Npm, "npm add -g ripencli@2.0.0"),
        (Yarn, "yarn global add ripencli@2.0.0"),
        (Bun, "bun add -g ripencli@2.0.0"),
    ] {
        assert!(self_update(Some("2.0.0"), manager).ends_with(command));
    }
    assert!(self_update(None, Npm).ends_with("npm add -g ripencli@latest"));
}

#[test]
fn suggests_the_way_that_ripen_was_installed() {
    let command = |installation: Installation, sfw| installation.update_command("2.0.0", sfw);
    assert_eq!(command(Installation::Cargo, false), "cargo install ripencli@2.0.0");
    assert_eq!(command(Installation::PnpmRelease, false), "pnpm add -g ripen@gh-release:yusifaliyevpro/ripen@2.0.0");
    assert_eq!(command(Installation::PnpmCrate, true), "sfw pnpm add -g crate:ripencli@2.0.0");
    let script = command(Installation::Download, false);
    let releases = "https://github.com/yusifaliyevpro/ripen/releases/latest/download";
    if cfg!(windows) {
        // Works in the command prompt, too.
        assert_eq!(script, format!("powershell -c \"irm {releases}/install.ps1 | iex\""));
    } else {
        assert_eq!(script, format!("curl -fsSL {releases}/install.sh | sh"));
    }
    // SFW only knows package managers.
    assert_eq!(command(Pnpm.into(), true), "sfw pnpm add -g ripencli@2.0.0");
    assert_eq!(command(Installation::Cargo, true), "sfw cargo install ripencli@2.0.0");
    assert_eq!(command(Installation::Download, true), script);
}

#[test]
fn remembers_the_newest_version_for_the_next_run() {
    for (latest, saved) in [(Some("3.0.0"), vec!["3.0.0"]), (None, vec![])] {
        let fake = Shared::new(Fake { latest_version: latest.map(str::to_owned), ..Fake::default() });
        let _app = with_services(&fake, jsx! { <SelfUpdateProbe installation={Installation::from(Npm)} /> });
        settle();
        assert_eq!(fake.saved_versions.all(), saved);
    }
}

#[test]
fn asks_for_the_newest_version_where_ripen_came_from() {
    for installation in [Installation::from(Bun), Installation::Cargo, Installation::Download] {
        let fake = Shared::new(Fake::default());
        let _app = with_services(&fake, jsx! { <SelfUpdateProbe installation={installation} /> });
        settle();
        assert_eq!(fake.latest_version_requests.all(), [installation]);
    }
}

// ── use_terminal_output ──────────────────────────────────────────────

#[component]
fn OutputProbe() -> Element {
    let (output, change) = use_terminal_output(3);
    use_input(move |input, _| match input {
        "c" => {
            change.set_command("$ cmd".to_owned());
            change.set_message("loading".to_owned());
        }
        "r" => change.reset(),
        line => change.add_line(line.to_owned()),
    });
    jsx! { <Text>{format!("[{}] {} {}", output.lines.join(","), output.command, output.message)}</Text> }
}

#[test]
fn keeps_only_the_most_recent_lines() {
    let app = render(jsx! { <OutputProbe /> });
    for line in ["1", "2", "3", "4", "5"] {
        app.stdin.write(line);
    }
    assert_eq!(app.last_frame().trim(), "[3,4,5]");
    app.stdin.write("c");
    assert_eq!(app.last_frame(), "[3,4,5] $ cmd loading");
    app.stdin.write("r");
    assert_eq!(app.last_frame().trim(), "[]");
}
