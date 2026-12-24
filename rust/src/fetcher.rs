//! Finds out which packages have a newer version.

use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::answers::{Answer, Answers};
use crate::http::{Http, Request, Response, encode_name};
use crate::packument::{Found, Shortcut, Target, find};
use crate::run::Shell;
use crate::schemas::{GlobalListOutput, NpmUpload, OutdatedInfo, OutdatedInfoRecord, YarnListLine, YarnOutdatedLine};
use crate::types::{DependencyType, FetchResult, OutdatedPackage, PackageJson, PackageManager, ProjectInfo};
use crate::utils::iso_date;
use crate::versions::{is_major_pinned, is_newer_version, major, parse_base_version};

/// Connections at once. More of them only get in each other's way.
const CONCURRENCY: usize = 8;
const ATTEMPTS: usize = 3;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The package managers that `ripen -g` can ask for global packages.
pub const GLOBAL_MANAGERS: [PackageManager; 3] = [PackageManager::Npm, PackageManager::Pnpm, PackageManager::Yarn];

/// What happens during a scan.
#[derive(Clone, PartialEq, Debug)]
pub enum Progress {
    /// A line for the output box.
    Line(String),
    /// How many of all packages were checked.
    Checked(usize, usize),
}

pub type OnProgress<'a> = &'a (dyn Fn(Progress) + Sync);

pub struct Fetcher<'a> {
    pub http: &'a dyn Http,
    pub shell: &'a dyn Shell,
    pub answers: &'a Answers,
    pub is_installed: &'a (dyn Fn(PackageManager) -> bool + Sync),
    pub on_progress: OnProgress<'a>,
}

struct Dependency {
    name: String,
    current: String,
    prefix: String,
    kind: DependencyType,
}

/// The dependencies that have a version. Reads the file only if that wasn't done before.
fn read_dependencies(project: &ProjectInfo) -> io::Result<Vec<Dependency>> {
    let from_disk: PackageJson;
    let package_json = match &project.package_json {
        Some(package_json) => package_json,
        None => {
            from_disk = serde_json::from_slice(&fs::read(project.cwd.join("package.json"))?)?;
            &from_disk
        }
    };
    let section = |section: &Value, kind| -> Vec<Dependency> {
        let entries = section.as_object().into_iter().flatten();
        let parse = |(name, range): (&String, &Value)| {
            let base = parse_base_version(range.as_str()?)?;
            Some(Dependency {
                name: name.clone(),
                current: base.version.to_owned(),
                prefix: base.prefix.to_owned(),
                kind,
            })
        };
        entries.filter_map(parse).collect()
    };
    let mut dependencies = section(&package_json.dependencies, DependencyType::Dependencies);
    dependencies.extend(section(&package_json.dev_dependencies, DependencyType::DevDependencies));
    Ok(dependencies)
}

#[derive(Clone)]
struct RegistryInfo {
    version: String,
    published_at: Option<String>,
}

impl RegistryInfo {
    fn published_date(&self) -> Option<String> {
        self.published_at.clone().filter(|date| !date.is_empty())
    }
}

/// Whether the date of a version is worth looking for.
type NeedsDate<'a> = &'a (dyn Fn(&str) -> bool + Sync);

/// Finds the date of a version in the entry of that version alone.
struct SingleVersion<'a> {
    http: &'a dyn Http,
    /// Of the package.
    url: &'a str,
    response: Option<Receiver<io::Result<Response>>>,
}

impl Shortcut for SingleVersion<'_> {
    fn start(&mut self, version: &str) {
        let url = format!("{}/{}", self.url, encode_name(version));
        self.response = Some(self.http.get_later(&url, TIMEOUT));
    }

    fn date(&mut self) -> Option<String> {
        let response = self.response.as_ref()?.try_recv().ok()?;
        let upload: NpmUpload = response.ok().filter(Response::is_ok)?.json().ok()?;
        upload.time().map(iso_date)
    }
}

impl Fetcher<'_> {
    fn report(&self, line: impl Into<String>) {
        (self.on_progress)(Progress::Line(line.into()));
    }

    fn fetch_registry_info(&self, target: &Target, needs_date: NeedsDate<'_>) -> Option<RegistryInfo> {
        // Only broken connections are worth another try. An answer stays the same.
        for _ in 0..ATTEMPTS {
            match self.ask(target, needs_date) {
                Ok(found) => return found,
                Err(error) if error.kind() == ErrorKind::InvalidData => return None,
                Err(_) => {}
            }
        }
        None
    }

    fn ask(&self, target: &Target, needs_date: NeedsDate<'_>) -> io::Result<Option<RegistryInfo>> {
        let url = format!("https://registry.npmjs.org/{}", encode_name(&target.name));
        let request = Request { timeout: TIMEOUT, ..Request::new(&url) };
        let known = self.answers.get(&target.key());
        let known = known.filter(|known| known.published_at.is_some() || !needs_date(&known.version));
        let header = known.as_ref().map(|known| ("if-none-match", known.etag.as_str()));

        let response = self.http.get(&Request { headers: header.as_slice(), ..request })?;
        if let Some(known) = known.filter(|_| response.status == 304) {
            return Ok(Some(RegistryInfo { version: known.version, published_at: known.published_at }));
        }
        if !response.is_ok() {
            return Ok(None);
        }
        let etag = response.etag.clone();
        let mut shortcut = SingleVersion { http: self.http, url: &url, response: None };
        let found = find(response, target, needs_date, &mut shortcut)?;
        let Found::Version { version, published_at } = found else { return Ok(None) };
        if let Some(etag) = etag {
            let answer = Answer { etag, version: version.clone(), published_at: published_at.clone() };
            self.answers.insert(target.key(), answer);
        }
        Ok(Some(RegistryInfo { version, published_at }))
    }

    /// Look up several packages at once. `is_silent` leaves out the reports about it.
    fn fetch_all(
        &self,
        targets: &[Target],
        needs_date: &(dyn Fn(usize, &str) -> bool + Sync),
        is_silent: bool,
    ) -> HashMap<String, RegistryInfo> {
        let report = |progress| {
            if !is_silent {
                (self.on_progress)(progress);
            }
        };
        let (next, checked) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let results = Mutex::new(HashMap::with_capacity(targets.len()));
        report(Progress::Checked(0, targets.len()));
        thread::scope(|scope| {
            for _ in 0..CONCURRENCY.min(targets.len()) {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(target) = targets.get(index) else { break };
                        report(Progress::Line(format!("Checking {}...", target.name)));
                        let info = self.fetch_registry_info(target, &|version| needs_date(index, version));
                        let mut results = results.lock().unwrap_or_else(|error| error.into_inner());
                        if let Some(info) = info {
                            let entry = results.entry(target.name.clone()).or_insert_with(|| info.clone());
                            // A package can be there twice, and only one of them may need the date.
                            if info.published_at.is_some() {
                                *entry = info;
                            }
                        }
                        // Still locked, so that the numbers arrive in order.
                        report(Progress::Checked(checked.fetch_add(1, Ordering::Relaxed) + 1, targets.len()));
                    }
                });
            }
        });
        results.into_inner().unwrap_or_else(|error| error.into_inner())
    }

    /// Check the dependencies of a project against the npm registry.
    pub fn outdated(&self, project: &ProjectInfo, show_all: bool) -> FetchResult {
        let dependencies = read_dependencies(project).map_err(|_| "Could not read package.json")?;
        if dependencies.is_empty() {
            return Ok(Vec::new());
        }
        let targets: Vec<Target> = dependencies
            .iter()
            .map(|dependency| Target {
                pinned_major: if is_major_pinned(&dependency.name) { major(&dependency.current) } else { None },
                ..Target::new(&dependency.name, &dependency.current)
            })
            .collect();
        let needs_date =
            |index: usize, latest: &str| show_all || is_newer_version(&dependencies[index].current, latest);
        let registry = self.fetch_all(&targets, &needs_date, false);
        if registry.is_empty() {
            return Err("Could not reach the npm registry. Check your internet connection.".to_owned());
        }

        let packages = dependencies.into_iter().filter_map(|dependency| {
            let info = registry.get(&dependency.name)?.clone();
            (show_all || is_newer_version(&dependency.current, &info.version)).then(|| OutdatedPackage {
                kind: dependency.kind,
                target_version: Some(info.version.clone()),
                range_prefix: dependency.prefix,
                latest_published_at: info.published_date(),
                ..OutdatedPackage::new(dependency.name, dependency.current, info.version)
            })
        });
        Ok(packages.collect())
    }

    /// Check the global packages of every package manager that is installed, all at once.
    pub fn global_outdated(&self, cwd: &Path, show_all: bool, excluded: &[PackageManager]) -> FetchResult {
        let packages = thread::scope(|scope| {
            let managers = GLOBAL_MANAGERS
                .into_iter()
                .filter(|manager| !excluded.contains(manager) && (self.is_installed)(*manager));
            let checks: Vec<_> = managers
                .map(|manager| {
                    let check = move || {
                        if show_all { self.all_global(manager, cwd) } else { self.outdated_global(manager, cwd) }
                    };
                    (manager, scope.spawn(check))
                })
                .collect();
            let finish = |(manager, check): (_, thread::ScopedJoinHandle<'_, FetchResult>)| {
                // One package manager that fails doesn't hide the others.
                let packages = check.join().ok().and_then(Result::ok).unwrap_or_default();
                packages.into_iter().map(move |package| OutdatedPackage { manager: Some(manager), ..package })
            };
            checks.into_iter().flat_map(finish).collect()
        });
        Ok(packages)
    }

    /// Every global package of a package manager, with its version.
    fn list_global(&self, manager: PackageManager, cwd: &Path) -> Vec<(String, String)> {
        let arguments: &[&str] = match manager {
            PackageManager::Npm => &["list", "-g", "--depth=0", "--json"],
            PackageManager::Pnpm => &["list", "-g", "--json"],
            PackageManager::Yarn => &["global", "list", "--depth=0", "--json"],
            PackageManager::Bun => return Vec::new(),
        };
        self.report(format!("$ {manager} {}", arguments.join(" ")));
        let Ok(result) = self.shell.run(manager.name(), arguments, Some(cwd), &|_| {}) else { return Vec::new() };
        if manager == PackageManager::Yarn {
            return parse_yarn_list(&result.stdout);
        }
        let list = match serde_json::from_str(&result.stdout) {
            Ok(GlobalListOutput::Array(lists)) => lists.into_iter().next().unwrap_or_default(),
            Ok(GlobalListOutput::Object(list)) => list,
            Err(_) => return Vec::new(),
        };
        let version = |version: Option<String>| version.unwrap_or_else(|| "N/A".to_owned());
        list.dependencies.into_iter().map(|(name, package)| (name, version(package.version))).collect()
    }

    fn all_global(&self, manager: PackageManager, cwd: &Path) -> FetchResult {
        let installed = self.list_global(manager, cwd);
        let targets: Vec<Target> = installed.iter().map(|(name, current)| Target::new(name, current)).collect();
        let registry = self.fetch_all(&targets, &|_, _| true, false);
        let packages = installed.into_iter().filter_map(|(name, current)| {
            let info = registry.get(&name)?.clone();
            Some(OutdatedPackage {
                kind: DependencyType::Global,
                target_version: Some(info.version.clone()),
                latest_published_at: info.published_date(),
                ..OutdatedPackage::new(name, current, info.version)
            })
        });
        Ok(packages.collect())
    }

    /// Ask a package manager which of its global packages are outdated.
    pub fn outdated_global(&self, manager: PackageManager, cwd: &Path) -> FetchResult {
        let arguments = ["outdated", "--global", "--json"];
        self.report(format!("$ {manager} {}", arguments.join(" ")));
        let report_warnings = |text: &str| {
            text.lines().map(str::trim).filter(|line| is_warning(line)).for_each(|line| self.report(line));
        };
        let result = self
            .shell
            .run(manager.name(), &arguments, Some(cwd), &report_warnings)
            .map_err(|error| format!("Could not run {manager}: {error}"))?;

        // 1 means that something is outdated.
        let stderr = result.stderr.trim();
        if !matches!(result.exit_code, Some(0 | 1)) {
            let code = result.exit_code.map_or_else(|| "a signal".to_owned(), |code| format!("code {code}"));
            let message = format!("{manager} outdated exited with {code}");
            return Err(if stderr.is_empty() { message } else { stderr.to_owned() });
        }
        let stdout = result.stdout.trim();
        if stdout.is_empty() {
            return Ok(Vec::new());
        }

        let mut packages = if manager == PackageManager::Yarn {
            parse_yarn_outdated(stdout)
        } else {
            let Some(json) = extract_json(stdout) else {
                return Err(if stderr.is_empty() { stdout.chars().take(120).collect() } else { stderr.to_owned() });
            };
            let record = serde_json::from_str(json).map_err(|_| "Failed to parse outdated output. Try again.")?;
            parse_outdated(record)
        };
        self.add_publish_dates(&mut packages);
        Ok(packages)
    }

    fn add_publish_dates(&self, packages: &mut [OutdatedPackage]) {
        let targets: Vec<Target> =
            packages.iter().map(|package| Target::new(&package.name, &package.current)).collect();
        let registry = self.fetch_all(&targets, &|_, _| true, true);
        for package in packages {
            package.latest_published_at = registry.get(&package.name).and_then(RegistryInfo::published_date);
        }
    }
}

fn is_warning(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    ["warn", "err!", "npm warn", "npm error"].iter().any(|start| line.starts_with(start))
}

/// The first JSON object in text that may have other lines around it, such as pnpm's warnings.
pub fn extract_json(text: &str) -> Option<&str> {
    let text = &text[text.find('{')?..];
    let mut depth = 0;
    let end = text.bytes().position(|byte| {
        depth += i32::from(byte == b'{') - i32::from(byte == b'}');
        depth == 0
    })?;
    Some(&text[..=end])
}

fn global_package(name: String, info: OutdatedInfo) -> OutdatedPackage {
    OutdatedPackage {
        wanted: info.wanted.unwrap_or_else(|| info.latest.clone()),
        dependent: info.dependent.unwrap_or_default(),
        kind: DependencyType::Global,
        target_version: Some(info.latest.clone()),
        ..OutdatedPackage::new(name, info.current.unwrap_or_else(|| "N/A".to_owned()), info.latest)
    }
}

/// The output of `npm outdated --json` and `pnpm outdated --json`.
pub fn parse_outdated(record: OutdatedInfoRecord) -> Vec<OutdatedPackage> {
    record.into_iter().map(|(name, info)| global_package(name, info)).collect()
}

/// Yarn prints one JSON object per line. The packages are the rows of the first table.
pub fn parse_yarn_outdated(text: &str) -> Vec<OutdatedPackage> {
    let mut lines = text.lines().filter_map(|line| serde_json::from_str::<YarnOutdatedLine>(line.trim()).ok());
    let table = lines.find_map(|line| line.data.filter(|_| line.r#type == "table"));
    let rows = table.map(|table| table.body).unwrap_or_default();
    let parse = |row: Vec<String>| {
        let mut row = row.into_iter();
        let (name, current, wanted, latest) = (row.next()?, row.next(), row.next(), row.next()?);
        Some(global_package(name, OutdatedInfo { current, wanted, latest, dependent: row.next() }))
    };
    rows.into_iter().filter_map(parse).collect()
}

/// The names and versions in the output of `yarn global list --json`.
fn parse_yarn_list(text: &str) -> Vec<(String, String)> {
    let lines = text.lines().filter_map(|line| serde_json::from_str::<YarnListLine>(line).ok());
    let trees = lines.filter(|line| line.r#type == "tree").filter_map(|line| line.data).flat_map(|data| data.trees);
    let split = |name: String| name.rsplit_once('@').map(|(name, version)| (name.to_owned(), version.to_owned()));
    trees
        .filter_map(|tree| split(tree.name?))
        .filter(|(name, version)| !name.is_empty() && !version.is_empty())
        .collect()
}
