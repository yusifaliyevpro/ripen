//! JSON of the npm registry, GitHub and the package managers. Only what ripen reads.

use indexmap::IndexMap;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum NpmRepository {
    Url(String),
    Object { url: Option<String>, directory: Option<String> },
}

impl NpmRepository {
    pub fn url(&self) -> &str {
        match self {
            Self::Url(url) => url,
            Self::Object { url, .. } => url.as_deref().unwrap_or_default(),
        }
    }

    pub fn directory(&self) -> Option<&str> {
        match self {
            Self::Url(_) => None,
            Self::Object { directory, .. } => directory.as_deref(),
        }
    }
}

/// One version of a package, from `/:package/latest`.
#[derive(Deserialize, Debug)]
pub struct NpmVersionManifest {
    pub version: String,
    pub repository: Option<NpmRepository>,
}

/// The upload of one version, from `/:package/:version`. The registry's own notes are the only place
/// that has the time without the rest of the package.
#[derive(Deserialize, Debug)]
pub struct NpmUpload {
    #[serde(rename = "_npmOperationalInternal")]
    pub internal: NpmInternal,
}

#[derive(Deserialize, Debug)]
pub struct NpmInternal {
    /// Such as `tmp/react_19.0.0_1733418125283_0.5123`.
    pub tmp: String,
}

impl NpmUpload {
    /// In milliseconds since 1970.
    pub fn time(&self) -> Option<u64> {
        let time = self.internal.tmp.rsplit('_').nth(1)?.parse().ok()?;
        // npm started in 2010.
        (time > 1_262_304_000_000).then_some(time)
    }
}

#[derive(Deserialize, Debug)]
pub struct GitHubRelease {
    pub tag_name: String,
    /// `null` for releases without notes.
    pub body: Option<String>,
    pub html_url: String,
    pub draft: bool,
    pub prerelease: bool,
}

#[derive(Deserialize, Debug, Default)]
pub struct InstalledPackage {
    pub version: Option<String>,
}

/// `npm ls -g --json` and `pnpm ls -g --json`.
#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct GlobalList {
    pub dependencies: IndexMap<String, InstalledPackage>,
}

/// pnpm puts the list into an array.
#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum GlobalListOutput {
    Array(Vec<GlobalList>),
    Object(GlobalList),
}

/// A line of `yarn global list --json`.
#[derive(Deserialize, Debug)]
pub struct YarnListLine {
    pub r#type: String,
    pub data: Option<YarnTrees>,
}

#[derive(Deserialize, Debug)]
pub struct YarnTrees {
    pub trees: Vec<YarnTree>,
}

#[derive(Deserialize, Debug)]
pub struct YarnTree {
    pub name: Option<String>,
}

/// A package in `npm outdated --json` and `pnpm outdated --json`.
#[derive(Deserialize, Debug)]
pub struct OutdatedInfo {
    pub current: Option<String>,
    pub wanted: Option<String>,
    pub latest: String,
    pub dependent: Option<String>,
}

pub type OutdatedInfoRecord = IndexMap<String, OutdatedInfo>;

/// A line of `yarn outdated --json`.
#[derive(Deserialize, Debug)]
pub struct YarnOutdatedLine {
    pub r#type: String,
    pub data: Option<YarnTable>,
}

#[derive(Deserialize, Debug)]
pub struct YarnTable {
    pub body: Vec<Vec<String>>,
}

/// A line of the index of crates.io.
#[derive(Deserialize)]
pub struct CrateVersion {
    pub vers: String,
    pub yanked: bool,
}
