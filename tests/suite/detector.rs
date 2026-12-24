use std::env;

use std::path::Path;

use ripen::detector::{
    detect_installation, detect_package_manager_below, find_program, get_project_info, has_package_json,
};
use ripen::types::Installation;
use ripen::types::PackageManager::{self, Bun, Npm, Pnpm, Yarn};
use serde_json::json;

use crate::support::TempDir;

/// Lockfiles above the temporary directory don't matter to these tests.
fn detect(directory: &TempDir, cwd: &str) -> PackageManager {
    detect_package_manager_below(&directory.path().join(cwd), directory.path())
}

#[test]
fn defaults_to_npm_when_no_lockfile_is_present() {
    assert_eq!(detect(&TempDir::new(), ""), Npm);
}

#[test]
fn detects_the_package_manager_from_its_lockfile() {
    for (file, manager) in [
        ("bun.lock", Bun),
        ("bun.lockb", Bun),
        ("pnpm-lock.yaml", Pnpm),
        ("pnpm-workspace.yaml", Pnpm),
        ("yarn.lock", Yarn),
        ("package-lock.json", Npm),
    ] {
        let directory = TempDir::new();
        directory.write(file, "");
        assert_eq!(detect(&directory, ""), manager, "{file}");
    }
}

#[test]
fn prefers_bun_over_pnpm_when_both_lockfiles_exist() {
    let directory = TempDir::new();
    directory.write("bun.lock", "");
    directory.write("pnpm-lock.yaml", "");
    assert_eq!(detect(&directory, ""), Bun);
}

#[test]
fn finds_a_lockfile_in_an_ancestor_directory() {
    let directory = TempDir::new();
    directory.write("pnpm-workspace.yaml", "");
    directory.write("docs/package.json", "{}");
    assert_eq!(detect(&directory, "docs"), Pnpm);
}

#[test]
fn prefers_a_lockfile_in_the_nearest_directory_over_an_ancestor() {
    let directory = TempDir::new();
    directory.write("pnpm-workspace.yaml", "");
    directory.write("docs/yarn.lock", "");
    assert_eq!(detect(&directory, "docs"), Yarn);
}

#[test]
fn knows_which_package_manager_installed_ripen() {
    // Where the current versions of all of them really put it.
    for (path, manager) in [
        ("C:/Users/me/AppData/Roaming/npm/node_modules/ripencli/node_modules/ripencli-win32-x64/ripen.exe", Npm),
        ("/usr/local/lib/node_modules/ripencli/node_modules/ripencli-darwin-arm64/ripen", Npm),
        ("/home/me/.nvm/versions/node/v24.4.1/lib/node_modules/ripencli-linux-x64/ripen", Npm),
        (
            "C:/Users/me/AppData/Local/pnpm/store/v11/links/@/ripencli/2.0.0-win32-x64/b9e8/node_modules/ripencli/ripen.exe",
            Pnpm,
        ),
        ("D:/.pnpm-store/v11/links/@/ripencli/2.0.0-win32-x64/b9e8/node_modules/ripencli/ripen.exe", Pnpm),
        ("/opt/tools/store/v11/links/@/ripencli/2.0.0-linux-x64/b9e8/node_modules/ripencli/ripen", Pnpm),
        ("/home/me/.local/share/pnpm/global/5/.pnpm/ripencli@2.0.0-linux-x64/node_modules/ripencli/ripen", Pnpm),
        ("C:/Users/me/AppData/Local/Yarn/Data/global/node_modules/ripencli-win32-x64/ripen.exe", Yarn),
        ("/home/me/.config/yarn/global/node_modules/ripencli-linux-x64/ripen", Yarn),
        ("/home/me/.bun/install/global/node_modules/ripencli-linux-x64/ripen", Bun),
    ] {
        assert_eq!(detect_installation(Path::new(path), None), Installation::PackageManager(manager), "{path}");
    }
}

#[test]
fn knows_the_other_ways_of_pnpm() {
    for (path, installation) in [
        // pnpm add -g ripen@gh-release:yusifaliyevpro/ripen
        (
            "C:/Users/me/AppData/Local/pnpm/global/v11/6e30/node_modules/.pnpm-tools/ripen/ripen.exe",
            Installation::PnpmRelease,
        ),
        ("D:/tools/global/v11/6e30/node_modules/.pnpm-tools/ripen/ripen.exe", Installation::PnpmRelease),
        (
            "/home/me/.local/share/pnpm/store/v11/links/@/ripen/2.0.0/f3dc/node_modules/ripen/ripen",
            Installation::PnpmRelease,
        ),
        // pnpm add -g crate:ripencli
        ("C:/Users/me/AppData/Local/pnpm/global/v11/crate-ripencli/bin/ripen.exe", Installation::PnpmCrate),
        ("/opt/tools/global/v11/828c-18f435250e1343e8-0/bin/ripen", Installation::PnpmCrate),
    ] {
        assert_eq!(detect_installation(Path::new(path), None), installation, "{path}");
    }
}

#[test]
fn knows_that_cargo_installed_ripen() {
    let home = TempDir::new();
    let program = home.path().join("bin").join("ripen");
    assert_eq!(detect_installation(&program, Some(home.path())), Installation::Cargo { has_binstall: false });
    assert_eq!(
        detect_installation(Path::new("/home/me/.cargo/bin/ripen"), None),
        Installation::Cargo { has_binstall: false }
    );
    home.write(&format!("bin/cargo-binstall{}", env::consts::EXE_SUFFIX), "");
    assert_eq!(detect_installation(&program, Some(home.path())), Installation::Cargo { has_binstall: true });
}

#[test]
fn everything_else_was_downloaded() {
    for path in [
        "C:/Users/me/AppData/Local/Programs/ripen/ripen.exe",
        "/home/me/.local/bin/ripen",
        "/home/yarn/bin/ripen",
        "/home/me/pnpm/ripen",
        "/srv/global/vault/bin/ripen",
    ] {
        assert_eq!(detect_installation(Path::new(path), None), Installation::Download, "{path}");
    }
}

/// Under every name that a system might look for.
fn add_program(directory: &TempDir, name: &str) {
    for file in [name.to_owned(), format!("{name}.cmd"), format!("{name}.exe")] {
        directory.write(&file, "");
    }
}

#[test]
fn finds_programs_in_every_directory_of_the_path() {
    let (first, second) = (TempDir::new(), TempDir::new());
    add_program(&second, "pnpm");
    let path = env::join_paths([first.path(), second.path()]).unwrap().into_string().unwrap();
    assert!(find_program("pnpm", &path).unwrap().starts_with(second.path()));
    assert_eq!(find_program("yarn", &path), None);
    assert_eq!(find_program("pnpm", ""), None);
}

#[test]
fn knows_whether_there_is_a_package_json() {
    let directory = TempDir::new();
    assert!(!has_package_json(directory.path()));
    directory.write("package.json", "{}");
    assert!(has_package_json(directory.path()));
}

#[test]
fn reads_the_name_from_package_json() {
    let directory = TempDir::new();
    directory.write("package.json", r#"{"name": "my-app"}"#);
    directory.write("pnpm-lock.yaml", "");
    let info = get_project_info(directory.path());
    assert_eq!((info.name.as_str(), info.manager, info.cwd.as_path()), ("my-app", Pnpm, directory.path()));
}

#[test]
fn has_no_package_json_when_the_file_is_missing_or_malformed() {
    let directory = TempDir::new();
    assert_eq!(get_project_info(directory.path()).package_json, None);
    directory.write("package.json", "{ not json");
    let info = get_project_info(directory.path());
    assert_eq!(info.package_json, None);
    assert_eq!(info.name, directory.path().file_name().unwrap().to_str().unwrap());
}

#[test]
fn exposes_the_parsed_package_json_for_reuse_by_the_fetcher() {
    let directory = TempDir::new();
    let text = json!({ "dependencies": { "react": "^18.0.0" }, "devDependencies": { "vitest": "^1.0.0" } });
    directory.write("package.json", text.to_string());
    let package_json = get_project_info(directory.path()).package_json.unwrap();
    assert_eq!(package_json.dependencies, text["dependencies"]);
    assert_eq!(package_json.dev_dependencies, text["devDependencies"]);
}
