//! Versions and release notes from the npm registry and GitHub.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::changelog_file::{github_slug, parse_changelog_file};
use crate::http::{Http, Request, Response, encode_name};
use crate::packument::Packument;
use crate::run::Shell;
use crate::schemas::{CrateVersion, GitHubRelease, NpmVersionManifest};
use crate::types::{ChangelogEntry, ChangelogFile, ChangelogResult, Installation, RegistryVersion};
use crate::versions::{compare_full_versions, compare_versions, is_major_pinned, major, prerelease_channel};

const CHANGELOG_FILES: [&str; 4] = ["CHANGELOG.md", "changelog.md", "CHANGES.md", "HISTORY.md"];
/// The name of ripen on npm and crates.io.
pub const PACKAGE: &str = "ripencli";
/// All versions on crates.io, one in each line.
const CRATE_INDEX: &str = "https://index.crates.io/ri/pe/ripencli";
/// Redirects to the newest release.
const LATEST_RELEASE: &str = "https://github.com/yusifaliyevpro/ripen/releases/latest";
const NO_NOTES: &str = "No release notes.";

pub struct Registry<H, S> {
    http: H,
    shell: S,
    github_token: OnceLock<Option<String>>,
    manifests: Shared<NpmVersionManifest>,
    packuments: Shared<Packument>,
}

/// What was fetched for each package, for as long as the program runs. Whoever asks for the same
/// package in the meantime waits for the first answer.
struct Shared<T>(Mutex<HashMap<String, Slot<T>>>);

type Slot<T> = Arc<Mutex<Option<Arc<T>>>>;

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> Shared<T> {
    /// Failures aren't kept, so the next one tries again.
    fn get(&self, package: &str, fetch: impl FnOnce() -> Option<T>) -> Option<Arc<T>> {
        let slot = {
            let mut slots = self.0.lock().unwrap_or_else(|error| error.into_inner());
            Arc::clone(slots.entry(package.to_owned()).or_default())
        };
        let mut slot = slot.lock().unwrap_or_else(|error| error.into_inner());
        if slot.is_none() {
            *slot = fetch().map(Arc::new);
        }
        slot.clone()
    }
}

impl<H: Http, S: Shell> Registry<H, S> {
    pub fn new(http: H, shell: S) -> Self {
        Self { http, shell, github_token: OnceLock::new(), manifests: Shared::default(), packuments: Shared::default() }
    }

    /// The token of the GitHub CLI, which allows many more requests. Asked for only once.
    pub fn github_token(&self) -> Option<&str> {
        let ask = || {
            let result = self.shell.run("gh", &["auth", "token"], None, &|_| {}).ok()?;
            let token = result.stdout.trim();
            (result.exit_code == Some(0) && !token.is_empty()).then(|| token.to_owned())
        };
        self.github_token.get_or_init(ask).as_deref()
    }

    /// `None` when the server doesn't have it.
    fn get_json<T: DeserializeOwned>(&self, request: &Request<'_>) -> io::Result<Option<T>> {
        let response = self.http.get(request)?;
        if response.is_ok() { response.json().map(Some) } else { Ok(None) }
    }

    fn packument(&self, package: &str) -> Option<Packument> {
        let url = format!("https://registry.npmjs.org/{}", encode_name(package));
        let response = self.http.get(&Request::new(&url)).ok()?;
        Packument::read(Some(response).filter(Response::is_ok)?).ok()
    }

    /// Don't ask for the abbreviated metadata here. The registry answers with 406 then.
    fn manifest(&self, package: &str, timeout: Option<Duration>) -> Option<NpmVersionManifest> {
        let url = format!("https://registry.npmjs.org/{}/latest", encode_name(package));
        let request = Request::new(&url);
        self.get_json(&Request { timeout: timeout.unwrap_or(request.timeout), ..request }).ok()?
    }

    /// The versions to choose from, newest first. Pre-releases only appear when they have a tag or
    /// belong to the channel of `current`.
    pub fn fetch_versions(&self, package: &str, current: &str) -> Vec<RegistryVersion> {
        let Some(packument) = self.packuments.get(package, || self.packument(package)) else { return Vec::new() };
        let Packument { dist_tags, versions, time } = &*packument;
        let channel = prerelease_channel(current);
        // The last tag wins when a version has several.
        let tag_of = |version: &str| dist_tags.iter().rfind(|(_, tagged)| *tagged == version).map(|(tag, _)| tag);
        let mut versions: Vec<RegistryVersion> = versions
            .iter()
            .filter(|version| {
                !version.contains('-')
                    || tag_of(version).is_some()
                    || (channel.is_some() && prerelease_channel(version) == channel)
            })
            .map(|version| RegistryVersion {
                date: time.get(version).cloned().unwrap_or_default(),
                tag: tag_of(version).cloned(),
                version: version.clone(),
            })
            .collect();
        versions.sort_by(|a, b| compare_full_versions(&b.version, &a.version));

        if is_major_pinned(package) && !current.is_empty() {
            let current = major(current);
            let mut other_majors = HashSet::new();
            versions.retain(|entry| {
                let major = major(&entry.version);
                major == current || other_majors.insert(major)
            });
        }
        versions
    }

    /// Release notes of the versions after `from` up to `to`, oldest first. An empty `from` gives the
    /// history of the major version. `on_file` is called when a changelog file is tried instead.
    pub fn fetch_changelog(&self, package: &str, from: &str, to: &str, on_file: &dyn Fn()) -> ChangelogResult {
        self.try_fetch_changelog(package, from, to, on_file).ok().flatten().unwrap_or_default()
    }

    fn try_fetch_changelog(
        &self,
        package: &str,
        from: &str,
        to: &str,
        on_file: &dyn Fn(),
    ) -> io::Result<Option<ChangelogResult>> {
        let Some(manifest) = self.manifests.get(package, || self.manifest(package, None)) else { return Ok(None) };
        let Some(repository) = &manifest.repository else { return Ok(None) };
        let Some(repo) = github_repo(repository.url()) else { return Ok(None) };

        let is_in_range = |version: &str| {
            let is_after =
                if from.is_empty() { major(version) == major(to) } else { compare_versions(version, from).is_gt() };
            is_after && compare_versions(version, to).is_le()
        };
        let from_file = |allows_whole_file| {
            on_file();
            self.fetch_changelog_file(repo, repository.directory(), &is_in_range, allows_whole_file)
        };

        let token = self.github_token();
        let authorization = token.map(|token| format!("Bearer {token}"));
        let mut headers = vec![("accept", "application/vnd.github+json")];
        headers.extend(authorization.as_deref().map(|value| ("authorization", value)));
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
        let response = self.http.get(&Request { headers: &headers, ..Request::new(&url) })?;
        if !response.is_ok() {
            // Files are served from elsewhere, so they may work even without any requests left.
            let is_rate_limited = matches!(response.status, 403 | 429) && token.is_none();
            let limited = ChangelogResult { is_rate_limited, ..ChangelogResult::default() };
            return Ok(Some(from_file(true).unwrap_or(limited)));
        }

        let mut releases: Vec<GitHubRelease> = response.json()?;
        let is_shown =
            |release: &GitHubRelease| !release.draft && !release.prerelease && is_in_range(&release.tag_name);
        if !releases.iter().any(is_shown) {
            // The whole file is only better than an unrelated release when there are no releases.
            if let Some(result) = from_file(releases.is_empty()) {
                return Ok(Some(result));
            }
            releases.truncate(1);
        } else {
            releases.retain(is_shown);
        }
        let mut entries: Vec<ChangelogEntry> = releases
            .into_iter()
            .map(|release| ChangelogEntry {
                version: release.tag_name,
                body: release.body.map_or_else(|| NO_NOTES.to_owned(), |body| body.trim().to_owned()),
                url: release.html_url,
            })
            .collect();
        entries.sort_by(|a, b| compare_versions(&a.version, &b.version));
        Ok(Some(ChangelogResult { entries, ..ChangelogResult::default() }))
    }

    /// Look for a changelog file on the default branch, first in the package's own directory.
    fn fetch_changelog_file(
        &self,
        repo: &str,
        directory: Option<&str>,
        is_in_range: &dyn Fn(&str) -> bool,
        allows_whole_file: bool,
    ) -> Option<ChangelogResult> {
        let directory = directory.unwrap_or_default().trim_start_matches("./").trim_matches('/');
        let in_directory = CHANGELOG_FILES.iter().map(|file| format!("{directory}/{file}"));
        let paths: Vec<String> = in_directory
            .filter(|_| !directory.is_empty())
            .chain(CHANGELOG_FILES.iter().map(|file| (*file).to_owned()))
            .collect();

        // Ask for all of them at once, and use the first one that exists.
        let fetch = |path: &str| {
            let url = format!("https://raw.githubusercontent.com/{repo}/HEAD/{path}");
            let response = self.http.get(&Request::new(&url)).ok().filter(Response::is_ok)?;
            Some(String::from_utf8_lossy(&response.bytes().ok()?).into_owned())
        };
        let (path, text) = thread::scope(|scope| {
            let requests: Vec<_> = paths.iter().map(|path| (path, scope.spawn(|| fetch(path)))).collect();
            requests.into_iter().find_map(|(path, request)| Some((path.clone(), request.join().ok()??)))
        })?;

        let url = format!("https://github.com/{repo}/blob/HEAD/{path}");
        let mut entries: Vec<ChangelogEntry> = parse_changelog_file(&text)
            .into_iter()
            .filter(|section| is_in_range(&section.version))
            .map(|section| ChangelogEntry {
                url: format!("{url}#{}", github_slug(&section.heading)),
                body: if section.body.is_empty() { NO_NOTES.to_owned() } else { section.body },
                version: section.version,
            })
            .collect();
        entries.sort_by(|a, b| compare_versions(&a.version, &b.version));

        let is_structured = !entries.is_empty();
        if !is_structured {
            if !allows_whole_file {
                return None;
            }
            entries = vec![ChangelogEntry { version: path.clone(), body: text.trim().to_owned(), url: url.clone() }];
        }
        let file = Some(ChangelogFile { name: path, url, is_structured });
        Some(ChangelogResult { entries, is_rate_limited: false, file })
    }

    /// The newest version of ripen itself. Each place gets a new version at a different time, so only
    /// the one that ripen came from knows what can be installed.
    pub fn fetch_latest_version(&self, installation: Installation) -> Option<String> {
        let timeout = Duration::from_secs(3);
        let ask = |url| self.http.get(&Request { timeout, ..Request::new(url) }).ok().filter(Response::is_ok);
        match installation {
            Installation::PackageManager(_) => self.manifest(PACKAGE, Some(timeout)).map(|manifest| manifest.version),
            Installation::Cargo | Installation::PnpmCrate => {
                let index = ask(CRATE_INDEX)?.bytes().ok()?;
                let versions = index.split(|&byte| byte == b'\n').filter_map(|line| serde_json::from_slice(line).ok());
                versions
                    .filter(|version: &CrateVersion| !version.yanked && !version.vers.contains('-'))
                    .map(|version| version.vers)
                    .max_by(|a, b| compare_versions(a, b))
            }
            // Not the API, which allows only a few requests without a token.
            Installation::Download | Installation::PnpmRelease => {
                let release = ask(LATEST_RELEASE)?.url;
                release.rsplit_once("/releases/tag/v").map(|(_, version)| version.to_owned())
            }
        }
    }

    /// The package's page on GitHub, or an empty string.
    pub fn fetch_repo_url(&self, package: &str) -> String {
        let manifest = self.manifests.get(package, || self.manifest(package, None));
        let repository = manifest.as_ref().and_then(|manifest| manifest.repository.as_ref());
        let repo = repository.and_then(|repository| github_repo(repository.url()));
        repo.map(|repo| format!("https://github.com/{repo}")).unwrap_or_default()
    }
}

/// The `owner/repo` in the URL of a repository, which can be anything a package's author typed.
fn github_repo(url: &str) -> Option<&str> {
    let allowed = |text: &str| {
        text.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))).unwrap_or(text.len())
    };
    url.match_indices("github.com").find_map(|(start, host)| {
        let path = url[start + host.len()..].strip_prefix(['/', ':'])?;
        let owner = allowed(path);
        let repo = allowed(path[owner..].strip_prefix('/')?);
        let name = &path[..owner + 1 + repo];
        (owner > 0 && repo > 0).then(|| name.strip_suffix(".git").unwrap_or(name))
    })
}
