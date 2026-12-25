//! Everything the UI needs from the outside world. Tests put something else in its place.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use ink_tui::{Context, Shared, channel, create_context, spawn_blocking};

use crate::config::Store;
use crate::detector::is_manager_installed;
use crate::fetcher::{Fetcher, Progress};
use crate::http::Internet;
use crate::registry::Registry;
use crate::run::Processes;
use crate::types::{
    ChangelogResult, FetchResult, Frequency, Installation, PackageManager, ProjectInfo, RegistryVersion, RipenConfig,
};
use crate::utils;

pub type Task<T> = Pin<Box<dyn Future<Output = T>>>;

/// Which packages to look for.
#[derive(Clone, PartialEq, Debug)]
pub struct Scan {
    pub project: ProjectInfo,
    pub is_global: bool,
    pub show_all: bool,
    pub excluded_managers: Vec<PackageManager>,
}

pub trait Services {
    fn outdated(&self, scan: Scan, on_progress: Box<dyn Fn(Progress)>) -> Task<FetchResult>;
    fn versions(&self, package: &str, current: &str) -> Task<Vec<RegistryVersion>>;
    /// `on_file` is called when a changelog file is tried because GitHub has no release notes.
    fn changelog(&self, package: &str, from: &str, to: &str, on_file: Box<dyn Fn()>) -> Task<ChangelogResult>;
    fn repo_url(&self, package: &str) -> Task<String>;
    /// The newest version of ripen where it was installed from.
    fn latest_version(&self, installation: Installation) -> Task<Option<String>>;
    /// Get the GitHub token ready, which takes a moment.
    fn prepare_github_token(&self);

    fn load_config(&self) -> RipenConfig;
    fn save_config(&self, config: &RipenConfig);
    fn load_frequency(&self) -> Frequency;
    fn increment_frequency(&self, packages: &[&str]);
    fn load_cached_latest_version(&self) -> Option<String>;
    fn save_cached_latest_version(&self, version: &str);

    fn open_in_browser(&self, url: &str);
    /// Returns whether that worked.
    fn copy_to_clipboard(&self, text: &str) -> bool;
}

pub static SERVICES: Context<Shared<dyn Services>> = create_context(|| Shared::from(Rc::new(Live::default()) as Rc<_>));

/// The real thing. Slow work happens on other threads.
pub struct Live {
    registry: Arc<Registry<Internet, Processes>>,
    store: Store,
}

impl Default for Live {
    fn default() -> Self {
        Self { registry: Arc::new(Registry::new(Internet, Processes)), store: Store::default() }
    }
}

impl Live {
    fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&Registry<Internet, Processes>) -> T + Send + 'static,
    ) -> Task<T> {
        let registry = Arc::clone(&self.registry);
        Box::pin(spawn_blocking(move || question(&registry)))
    }
}

impl Services for Live {
    fn outdated(&self, scan: Scan, on_progress: Box<dyn Fn(Progress)>) -> Task<FetchResult> {
        let progress = channel(on_progress);
        let store = self.store.clone();
        Box::pin(spawn_blocking(move || {
            let answers = store.load_answers();
            let fetcher = Fetcher {
                answers: &answers,
                http: &Internet,
                shell: &Processes,
                is_installed: &is_manager_installed,
                on_progress: &|event| progress.send(event),
            };
            let packages = if scan.is_global {
                fetcher.global_outdated(&scan.project.cwd, scan.show_all, &scan.excluded_managers)
            } else {
                fetcher.outdated(&scan.project, scan.show_all)
            };
            store.save_answers(&answers);
            packages
        }))
    }

    fn versions(&self, package: &str, current: &str) -> Task<Vec<RegistryVersion>> {
        let (package, current) = (package.to_owned(), current.to_owned());
        self.ask(move |registry| registry.fetch_versions(&package, &current))
    }

    fn changelog(&self, package: &str, from: &str, to: &str, on_file: Box<dyn Fn()>) -> Task<ChangelogResult> {
        let (package, from, to) = (package.to_owned(), from.to_owned(), to.to_owned());
        let on_file = channel(move |()| on_file());
        self.ask(move |registry| registry.fetch_changelog(&package, &from, &to, &|| on_file.send(())))
    }

    fn repo_url(&self, package: &str) -> Task<String> {
        let package = package.to_owned();
        self.ask(move |registry| registry.fetch_repo_url(&package))
    }

    fn latest_version(&self, installation: Installation) -> Task<Option<String>> {
        self.ask(move |registry| registry.fetch_latest_version(installation))
    }

    fn prepare_github_token(&self) {
        let registry = Arc::clone(&self.registry);
        std::thread::spawn(move || registry.github_token().is_some());
    }

    fn load_config(&self) -> RipenConfig {
        self.store.load_config()
    }

    fn save_config(&self, config: &RipenConfig) {
        self.store.save_config(config);
    }

    fn load_frequency(&self) -> Frequency {
        self.store.load_frequency()
    }

    fn increment_frequency(&self, packages: &[&str]) {
        self.store.increment_frequency(packages.iter().copied());
    }

    fn load_cached_latest_version(&self) -> Option<String> {
        self.store.load_cached_latest_version()
    }

    fn save_cached_latest_version(&self, version: &str) {
        self.store.save_cached_latest_version(version);
    }

    fn open_in_browser(&self, url: &str) {
        utils::open_in_browser(url);
    }

    fn copy_to_clipboard(&self, text: &str) -> bool {
        utils::copy_to_clipboard(text)
    }
}
