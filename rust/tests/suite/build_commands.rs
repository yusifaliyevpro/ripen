use ripen::build_commands::build_update_commands;
use ripen::types::PackageManager::{Bun, Npm, Pnpm, Yarn};
use ripen::types::{DependencyType, OutdatedPackage, PackageManager};

use crate::support::package;

fn target(name: &str, version: &str) -> OutdatedPackage {
    OutdatedPackage { target_version: Some(version.to_owned()), ..package(name) }
}

fn global(name: &str, version: &str, manager: Option<PackageManager>) -> OutdatedPackage {
    OutdatedPackage { kind: DependencyType::Global, manager, ..target(name, version) }
}

#[test]
fn builds_a_single_add_command_for_local_packages() {
    let packages = [target("react", "19.0.0")];
    assert_eq!(build_update_commands(Pnpm, &packages, false, false), ["pnpm add react@19.0.0"]);
}

#[test]
fn falls_back_to_latest_when_target_version_is_absent() {
    let packages = [OutdatedPackage::new("left-pad", "1.0.0", "1.3.0")];
    assert_eq!(build_update_commands(Npm, &packages, false, false), ["npm add left-pad@1.3.0"]);
}

#[test]
fn groups_multiple_local_packages_into_one_command() {
    let zod = OutdatedPackage { kind: DependencyType::DevDependencies, ..target("zod", "3.0.0") };
    let packages = [target("react", "19.0.0"), zod];
    assert_eq!(build_update_commands(Bun, &packages, false, false), ["bun add react@19.0.0 zod@3.0.0"]);
}

#[test]
fn prepends_sfw_when_the_firewall_flag_is_set() {
    let packages = [target("react", "19.0.0")];
    assert_eq!(build_update_commands(Pnpm, &packages, false, true), ["sfw pnpm add react@19.0.0"]);
}

#[test]
fn uses_the_flag_of_each_package_manager_for_global_packages() {
    let packages = [global("typescript", "5.0.0", None)];
    for (manager, command) in [
        (Npm, "npm add --global typescript@5.0.0"),
        (Pnpm, "pnpm add --global typescript@5.0.0"),
        (Bun, "bun add -g typescript@5.0.0"),
        (Yarn, "yarn global add typescript@5.0.0"),
    ] {
        assert_eq!(build_update_commands(manager, &packages, true, false), [command]);
    }
}

#[test]
fn splits_global_packages_by_their_owning_manager() {
    let packages = [global("typescript", "5.0.0", Some(Npm)), global("eslint", "9.0.0", Some(Pnpm))];
    let commands = build_update_commands(Npm, &packages, true, false);
    assert_eq!(commands, ["npm add --global typescript@5.0.0", "pnpm add --global eslint@9.0.0"]);
}

#[test]
fn emits_a_local_command_plus_per_manager_global_commands() {
    let packages = [target("react", "19.0.0"), global("typescript", "5.0.0", Some(Pnpm))];
    let commands = build_update_commands(Pnpm, &packages, false, false);
    assert_eq!(commands, ["pnpm add react@19.0.0", "pnpm add --global typescript@5.0.0"]);
}

#[test]
fn returns_no_commands_for_an_empty_selection() {
    assert!(build_update_commands(Pnpm, &[], false, false).is_empty());
}
