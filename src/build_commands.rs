use indexmap::IndexMap;

use crate::types::{DependencyType, OutdatedPackage, PackageManager};

/// One install command per package manager, and one more for global packages.
pub fn build_update_commands(
    manager: PackageManager,
    packages: &[OutdatedPackage],
    is_global: bool,
    sfw_firewall: bool,
) -> Vec<String> {
    let build = |manager: PackageManager, action: &str, packages: &[&OutdatedPackage]| {
        let packages: Vec<String> =
            packages.iter().map(|package| format!("{}@{}", package.name, package.target())).collect();
        let firewall = if sfw_firewall { "sfw " } else { "" };
        format!("{firewall}{manager} {action} {}", packages.join(" "))
    };
    let (global, local): (Vec<_>, Vec<_>) =
        packages.iter().partition(|package| is_global || package.kind == DependencyType::Global);

    let mut commands = Vec::new();
    if !local.is_empty() {
        commands.push(build(manager, "add", &local));
    }
    let mut by_manager = IndexMap::<PackageManager, Vec<&OutdatedPackage>>::new();
    for package in global {
        by_manager.entry(package.manager.unwrap_or(manager)).or_default().push(package);
    }
    for (manager, packages) in &by_manager {
        let action = match manager {
            PackageManager::Yarn if is_global => "global add",
            PackageManager::Yarn => "add",
            PackageManager::Bun => "add -g",
            PackageManager::Npm | PackageManager::Pnpm => "add --global",
        };
        commands.push(build(*manager, action, packages));
    }
    commands
}
