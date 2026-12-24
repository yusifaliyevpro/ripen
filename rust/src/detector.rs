use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::types::{PackageJson, PackageManager, ProjectInfo};

/// Which file tells which package manager is used. The first match wins.
const LOCKFILES: [(&str, PackageManager); 6] = [
    ("bun.lock", PackageManager::Bun),
    ("bun.lockb", PackageManager::Bun),
    ("pnpm-lock.yaml", PackageManager::Pnpm),
    ("pnpm-workspace.yaml", PackageManager::Pnpm),
    ("yarn.lock", PackageManager::Yarn),
    ("package-lock.json", PackageManager::Npm),
];

/// The closest lockfile counts, starting in `cwd` and going up. That covers monorepos.
pub fn detect_package_manager(cwd: &Path) -> PackageManager {
    detect_package_manager_below(cwd, Path::new(""))
}

/// Like [`detect_package_manager`], but ignores everything outside of `root`.
pub fn detect_package_manager_below(cwd: &Path, root: &Path) -> PackageManager {
    cwd.ancestors()
        .take_while(|directory| directory.starts_with(root))
        .flat_map(|directory| LOCKFILES.map(|(file, manager)| (directory.join(file), manager)))
        .find_map(|(path, manager)| path.exists().then_some(manager))
        .unwrap_or(PackageManager::Npm)
}

/// Which package manager installed ripen, judging by where it is.
pub fn detect_global_install_manager() -> PackageManager {
    let path = env::current_exe().unwrap_or_default().to_string_lossy().replace('\\', "/").to_lowercase();
    let is_in = |directories: &[&str]| directories.iter().any(|directory| path.contains(directory));
    if is_in(&["/pnpm/", "/pnpm-global/"]) {
        PackageManager::Pnpm
    } else if is_in(&["/yarn/"]) {
        PackageManager::Yarn
    } else if is_in(&["/.bun/", "/bun/"]) {
        PackageManager::Bun
    } else {
        PackageManager::Npm
    }
}

pub fn has_package_json(cwd: &Path) -> bool {
    cwd.join("package.json").exists()
}

/// Find a program without starting it. On Windows that includes `.cmd` files, which most package
/// managers are.
pub fn find_program(name: &str, path: &str) -> Option<PathBuf> {
    let extensions = if cfg!(windows) {
        env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
    } else {
        String::new()
    };
    let has_extension = !cfg!(windows) || Path::new(name).extension().is_some();
    env::split_paths(path).filter(|directory| !directory.as_os_str().is_empty()).find_map(|directory| {
        let names = extensions.split(';').filter(|extension| has_extension == extension.is_empty());
        names.map(|extension| directory.join(format!("{name}{extension}"))).find(|path| path.is_file())
    })
}

pub fn is_manager_installed(manager: PackageManager) -> bool {
    find_program(manager.name(), &env::var("PATH").unwrap_or_default()).is_some()
}

pub fn get_project_info(cwd: &Path) -> ProjectInfo {
    let package_json: Option<PackageJson> =
        fs::read(cwd.join("package.json")).ok().and_then(|text| serde_json::from_slice(&text).ok());
    let name = package_json.as_ref().and_then(|package| package.name.as_str()).filter(|name| !name.is_empty());
    let directory = || cwd.file_name().map_or("project".into(), |name| name.to_string_lossy());
    ProjectInfo {
        manager: detect_package_manager(cwd),
        cwd: cwd.to_owned(),
        name: name.map_or_else(|| directory().into_owned(), str::to_owned),
        package_json,
    }
}
