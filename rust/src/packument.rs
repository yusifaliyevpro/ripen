//! Everything the registry knows about a package. That can be 40 MB, so it is read piece by piece
//! and only as far as necessary.

use std::collections::HashMap;
use std::io::{self, ErrorKind, Read};
use std::ops::ControlFlow::{Break, Continue};

use indexmap::IndexMap;

use crate::http::Response;
use crate::json::JsonReader;
use crate::versions::{compare_full_versions, major, prerelease_channel};

/// Reading this much more is quicker than opening another connection.
const REST: usize = 256 * 1024;
/// Asking for a single version takes about as long as reading this much.
pub const FAR: usize = 1024 * 1024;

/// For the version picker.
pub struct Packument {
    pub dist_tags: IndexMap<String, String>,
    pub versions: Vec<String>,
    pub time: HashMap<String, String>,
}

impl Packument {
    pub fn read(response: Response) -> io::Result<Self> {
        let mut reader = JsonReader::new(response.body);
        let (mut dist_tags, mut versions, mut time) = (None, None, None);
        reader.entries(|reader, key| {
            match key.as_str() {
                "dist-tags" => dist_tags = Some(strings(reader)?),
                "versions" => versions = Some(keys(reader)?),
                "time" => time = Some(strings(reader)?),
                _ => reader.skip()?,
            }
            Ok(())
        })?;
        reader.drain(REST);
        let missing = || io::Error::from(ErrorKind::InvalidData);
        Ok(Self {
            dist_tags: dist_tags.ok_or_else(missing)?,
            versions: versions.ok_or_else(missing)?,
            time: time.ok_or_else(missing)?,
        })
    }
}

fn strings<C: FromIterator<(String, String)>>(reader: &mut JsonReader<impl Read>) -> io::Result<C> {
    let mut entries = Vec::new();
    reader.entries(|reader, key| {
        entries.push((key, reader.string()?));
        Ok(())
    })?;
    Ok(entries.into_iter().collect())
}

fn keys(reader: &mut JsonReader<impl Read>) -> io::Result<Vec<String>> {
    let mut keys = Vec::new();
    reader.entries(|reader, key| {
        keys.push(key);
        reader.skip()
    })?;
    Ok(keys)
}

/// A package to look up.
pub struct Target {
    pub name: String,
    /// Follow this pre-release channel instead of `latest`. Otherwise a pre-release would be compared
    /// with an older stable version and never be outdated.
    pub channel: Option<String>,
    /// Only consider this major version.
    pub pinned_major: Option<u64>,
}

impl Target {
    pub fn new(name: &str, current: &str) -> Self {
        Self { name: name.to_owned(), channel: prerelease_channel(current).map(str::to_owned), pinned_major: None }
    }

    /// Different for targets that can have different answers.
    pub fn key(&self) -> String {
        match (self.pinned_major, &self.channel) {
            (Some(major), _) => format!("{}@{major}", self.name),
            (None, Some(channel)) => format!("{}@{channel}", self.name),
            (None, None) => self.name.clone(),
        }
    }

    fn pick_tag(&self, tags: &IndexMap<String, String>) -> Option<String> {
        let in_channel = self.channel.as_ref().and_then(|channel| tags.get(channel));
        in_channel.or_else(|| tags.get("latest")).filter(|_| self.pinned_major.is_none()).cloned()
    }

    /// Without a tag, the version that was published last.
    fn pick_version(&self, versions: Vec<String>) -> Option<String> {
        let Some(pinned) = self.pinned_major else { return versions.into_iter().next_back() };
        let is_candidate = |version: &String| !version.contains('-') && major(version) == Some(pinned);
        versions.into_iter().filter(is_candidate).max_by(|a, b| compare_full_versions(a, b))
    }
}

#[derive(PartialEq, Debug)]
pub enum Found {
    /// No version fits.
    Nothing,
    /// The date is empty when the registry doesn't know it, and `None` when it wasn't needed.
    Version { version: String, published_at: Option<String> },
}

/// Another way to the date of a version, for when it is megabytes away.
pub trait Shortcut {
    fn start(&mut self, version: &str);
    /// The date, once it is there.
    fn date(&mut self) -> Option<String>;
}

/// Finds the version a target should have. After a while, `shortcut` gets to look for its date too, and
/// whoever finds it first wins.
pub fn find(
    response: Response,
    target: &Target,
    needs_date: &dyn Fn(&str) -> bool,
    shortcut: &mut dyn Shortcut,
) -> io::Result<Found> {
    let mut reader = JsonReader::new(response.body);
    let (mut version, mut has_tags) = (None, false);
    let (mut versions, mut times): (_, Option<HashMap<String, String>>) = (None, None);
    let stop = |version: &Option<String>| match version {
        Some(version) if !needs_date(version) => Break(Found::Version { version: version.clone(), published_at: None }),
        _ => Continue(()),
    };

    let end = reader.object(|reader, key| match (key.as_str(), &version) {
        ("dist-tags", _) => {
            has_tags = true;
            // Pinned versions have no tag, and may be known already.
            version = target.pick_tag(&strings(reader)?).or(version.take());
            Ok(stop(&version))
        }
        ("versions", Some(version)) => {
            versions = Some(Vec::new());
            let mut has_started = false;
            reader.object(|reader, _| {
                reader.skip()?;
                if reader.consumed() < FAR {
                    return Ok(Continue(()));
                }
                if !has_started {
                    has_started = true;
                    shortcut.start(version);
                }
                Ok(shortcut.date().map_or(Continue(()), |date| {
                    Break(Found::Version { version: version.clone(), published_at: Some(date) })
                }))
            })
        }
        ("versions", None) => {
            let all = keys(reader)?;
            if target.pinned_major.is_some() {
                version = target.pick_version(all);
                versions = Some(Vec::new());
                return Ok(if version.is_none() { Break(Found::Nothing) } else { stop(&version) });
            }
            versions = Some(all);
            Ok(Continue(()))
        }
        ("time", Some(version)) if versions.is_some() => {
            let date = find_string(reader, version)?;
            Ok(Break(Found::Version { version: version.clone(), published_at: Some(date.unwrap_or_default()) }))
        }
        ("time", _) => {
            times = Some(strings(reader)?);
            Ok(Continue(()))
        }
        _ => reader.skip().map(Continue),
    })?;

    let found = match end {
        Break(found) => found,
        // The parts came in an unusual order, or some are missing.
        Continue(()) => {
            let (true, Some(versions), Some(mut times)) = (has_tags, versions, times) else {
                return Err(ErrorKind::InvalidData.into());
            };
            match version.or_else(|| target.pick_version(versions)) {
                Some(version) => {
                    let published_at = Some(times.remove(&version).unwrap_or_default());
                    Found::Version { version, published_at }
                }
                None => Found::Nothing,
            }
        }
    };
    reader.drain(REST);
    Ok(found)
}

/// The value of one key. Leaves the rest of the object when it was found.
fn find_string(reader: &mut JsonReader<impl Read>, wanted: &str) -> io::Result<Option<String>> {
    let end = reader.object(|reader, key| {
        let value = reader.string()?;
        Ok(if key == wanted { Break(value) } else { Continue(()) })
    })?;
    Ok(match end {
        Break(value) => Some(value),
        Continue(()) => None,
    })
}
