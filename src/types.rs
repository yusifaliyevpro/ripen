use std::fmt;
use std::path::PathBuf;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── Package manager & project ────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManager {
    Pnpm,
    Npm,
    Yarn,
    Bun,
}

impl PackageManager {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Npm => "npm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }
}

/// How ripen itself got here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Installation {
    PackageManager(PackageManager),
    Cargo {
        /// `cargo binstall` downloads ripen instead of building it.
        has_binstall: bool,
    },
    /// `pnpm add -g ripen@gh-release:…`, which downloads it from the GitHub release.
    PnpmRelease,
    /// `pnpm add -g crate:ripencli`, which builds it.
    PnpmCrate,
    /// With the install script, or by hand.
    Download,
}

impl From<PackageManager> for Installation {
    fn from(manager: PackageManager) -> Self {
        Self::PackageManager(manager)
    }
}

impl fmt::Display for PackageManager {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// The fields of `package.json` that ripen reads. Ranges can be anything in a broken file.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PackageJson {
    pub name: Value,
    pub dependencies: Value,
    pub dev_dependencies: Value,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ProjectInfo {
    pub manager: PackageManager,
    pub cwd: PathBuf,
    pub name: String,
    /// `None` when the file is missing or broken. The fetcher then reads it again to report why.
    pub package_json: Option<PackageJson>,
}

// ── Outdated packages ────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DependencyType {
    Dependencies,
    DevDependencies,
    Global,
}

#[derive(Clone, PartialEq, Debug)]
pub struct OutdatedPackage {
    pub name: String,
    pub current: String,
    pub wanted: String,
    pub latest: String,
    pub dependent: String,
    pub kind: DependencyType,
    /// Which package manager installed it, for global packages.
    pub manager: Option<PackageManager>,
    pub selected: bool,
    pub target_version: Option<String>,
    /// How the range in `package.json` starts, such as `^`.
    pub range_prefix: String,
    /// When `latest` was published, as an ISO date.
    pub latest_published_at: Option<String>,
    /// When the version chosen in the version picker was published.
    pub target_published_at: Option<String>,
}

impl OutdatedPackage {
    /// An update to `latest`.
    pub fn new(name: impl Into<String>, current: impl Into<String>, latest: impl Into<String>) -> Self {
        let latest = latest.into();
        Self {
            name: name.into(),
            current: current.into(),
            wanted: latest.clone(),
            latest,
            dependent: String::new(),
            kind: DependencyType::Dependencies,
            manager: None,
            selected: false,
            target_version: None,
            range_prefix: String::new(),
            latest_published_at: None,
            target_published_at: None,
        }
    }

    /// The version that would be installed.
    pub fn target(&self) -> &str {
        self.target_version.as_deref().unwrap_or(&self.latest)
    }
}

/// The packages, or what went wrong.
pub type FetchResult = Result<Vec<OutdatedPackage>, String>;

// ── Config ───────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RipenConfig {
    pub group_by_scope: bool,
    /// Scopes that get a group of their own, such as `@heroui`.
    pub group_scopes: Vec<String>,
    /// Show these groups above all other packages.
    pub groups_on_top: bool,
    /// Show the packages first that are updated most.
    pub frequency_sort: bool,
    /// Show `dependencies` and `devDependencies` separately.
    pub separate_dev_deps: bool,
    /// Put `sfw` in front of every install command.
    pub sfw_firewall: bool,
    /// Package managers that `ripen -g` skips.
    pub excluded_global_managers: Vec<PackageManager>,
    /// Settings of other versions, which are kept when saving.
    #[serde(flatten)]
    pub other: IndexMap<String, Value>,
}

impl Default for RipenConfig {
    fn default() -> Self {
        Self {
            group_by_scope: false,
            group_scopes: Vec::new(),
            groups_on_top: false,
            frequency_sort: false,
            separate_dev_deps: true,
            sfw_firewall: false,
            excluded_global_managers: Vec::new(),
            other: IndexMap::new(),
        }
    }
}

/// How often each package was updated.
pub type Frequency = IndexMap<String, u64>;

// ── Registry ─────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Debug, Default)]
pub struct RegistryVersion {
    pub version: String,
    /// The full timestamp, so that versions of the same day have different ages.
    pub date: String,
    pub tag: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ChangelogEntry {
    pub version: String,
    pub body: String,
    pub url: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ChangelogFile {
    /// Path in the repository, such as `packages/foo/CHANGELOG.md`.
    pub name: String,
    pub url: String,
    /// False when the file couldn't be split by version. The only entry is the whole file then.
    pub is_structured: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ChangelogResult {
    pub entries: Vec<ChangelogEntry>,
    /// GitHub refused the request because of too many without a login.
    pub is_rate_limited: bool,
    /// Where the notes came from, if not from GitHub Releases.
    pub file: Option<ChangelogFile>,
}

// ── Screens ──────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    SelfUpdate,
    Loading,
    List,
    VersionPicker,
    Changelog,
    Empty,
    Error,
    Settings,
}
