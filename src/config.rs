//! Settings and other data in `~/.config/ripen`, shared with the TypeScript version.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use indexmap::IndexMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::answers::Answers;
use crate::types::{Frequency, RipenConfig};

#[derive(Clone)]
pub struct Store {
    directory: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateCheck {
    latest_version: String,
}

impl Default for Store {
    fn default() -> Self {
        Self::new(env::home_dir().unwrap_or_default().join(".config").join("ripen"))
    }
}

impl Store {
    pub fn new(directory: impl AsRef<Path>) -> Self {
        Self { directory: directory.as_ref().to_owned() }
    }

    /// `None` when the file is missing or broken.
    fn read<T: DeserializeOwned>(&self, file: &str) -> Option<T> {
        serde_json::from_slice(&fs::read(self.directory.join(file)).ok()?).ok()
    }

    /// Nothing in here is important enough to bother the user when it can't be saved.
    fn write(&self, file: &str, value: &impl Serialize) {
        let write = || -> io::Result<()> {
            fs::create_dir_all(&self.directory)?;
            fs::write(self.directory.join(file), serde_json::to_string_pretty(value)? + "\n")
        };
        let _ = write();
    }

    pub fn load_config(&self) -> RipenConfig {
        self.read("config.json").unwrap_or_default()
    }

    pub fn save_config(&self, config: &RipenConfig) {
        self.write("config.json", config);
    }

    pub fn load_frequency(&self) -> Frequency {
        self.read("frequency.json").unwrap_or_default()
    }

    pub fn increment_frequency<'a>(&self, packages: impl IntoIterator<Item = &'a str>) {
        let mut frequency = self.load_frequency();
        for package in packages {
            *frequency.entry(package.to_owned()).or_default() += 1;
        }
        self.write("frequency.json", &frequency);
    }

    /// The newest version of ripen on npm that an earlier run saw. That way the start never waits
    /// for the network.
    pub fn load_cached_latest_version(&self) -> Option<String> {
        self.read("update-check.json").map(|check: UpdateCheck| check.latest_version)
    }

    pub fn load_answers(&self) -> Answers {
        Answers::from(self.read::<IndexMap<_, _>>("registry.json").unwrap_or_default())
    }

    pub fn save_answers(&self, answers: &Answers) {
        if answers.has_changed() {
            self.write("registry.json", &*answers.lock());
        }
    }

    pub fn save_cached_latest_version(&self, version: &str) {
        self.write("update-check.json", &UpdateCheck { latest_version: version.to_owned() });
    }
}
