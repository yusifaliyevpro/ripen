use std::io::{self, Read};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ripen::answers::{Answer, Answers};
use ripen::config::Store;
use ripen::fetcher::Fetcher;
use ripen::http::{Http, Request, Response};
use ripen::packument::{FAR, Found, Packument, Shortcut, Target, find};
use ripen::types::{PackageJson, PackageManager, ProjectInfo};
use ripen::utils::iso_date;
use serde_json::{Value, json};

use crate::support::{FakeShell, TempDir, answer, answer_json, offline};

/// Arrives in small pieces, and counts how much of it was read.
struct Trickle {
    bytes: Vec<u8>,
    position: usize,
    size: usize,
    read: Arc<AtomicUsize>,
}

impl Read for Trickle {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = self.size.min(buffer.len()).min(self.bytes.len() - self.position);
        buffer[..length].copy_from_slice(&self.bytes[self.position..self.position + length]);
        self.position += length;
        self.read.fetch_add(length, Ordering::Relaxed);
        Ok(length)
    }
}

fn trickle(text: &str, size: usize) -> (Response, Arc<AtomicUsize>) {
    let read = Arc::new(AtomicUsize::new(0));
    let body = Trickle { bytes: text.as_bytes().to_vec(), position: 0, size, read: Arc::clone(&read) };
    (Response { status: 200, url: String::new(), etag: None, body: Box::new(body) }, read)
}

const DOCUMENT: &str = r#" { "_id" : "pkg", "nothing": null, "yes": true, "number": -1.5e3, "list": [1, "]", {"a": "}"}],
    "tricky \" \\ key": "a \\\" } ] , \\", "empty": {}, "none": [],
    "dist-tags": { "latest": "2.0.0", "next": "3.0.0-rc.1", "caf\u00e9": "1.0.0" },
    "versions": { "1.0.0": { "scripts": { "x": "echo \"}\" \\" } }, "2.0.0": {}, "3.0.0-rc.1": { "a": [[[]]] } },
    "time": { "created": "2020-01-01T00:00:00.000Z", "1.0.0": "2021-01-01T00:00:00.000Z",
        "2.0.0": "2022-01-01T00:00:00.000Z" }, "readme": "日本語 \ud83d\ude00 { " } "#;

#[test]
fn reads_a_document_in_pieces_of_any_size() {
    for size in [1, 2, 3, 7, 64, 100_000] {
        let packument = Packument::read(trickle(DOCUMENT, size).0).unwrap();
        assert_eq!(packument.versions, ["1.0.0", "2.0.0", "3.0.0-rc.1"]);
        assert_eq!(packument.dist_tags["café"], "1.0.0");
        assert_eq!(packument.time.len(), 3);

        let found = find(trickle(DOCUMENT, size).0, &Target::new("pkg", "1.0.0"), &|_| true, &mut NoShortcut).unwrap();
        assert_eq!(found, version("2.0.0", Some("2022-01-01T00:00:00.000Z")));
    }
}

#[test]
fn fails_on_documents_that_end_early_or_are_broken() {
    let error = |text: &str| Packument::read(trickle(text, 5).0).err().map(|error| error.kind());
    for end in (0..DOCUMENT.trim_end().len() - 1).filter(|end| DOCUMENT.is_char_boundary(*end)) {
        assert_eq!(error(&DOCUMENT[..end]), Some(io::ErrorKind::UnexpectedEof), "{end}");
    }
    for text in ["[]", "null", "{,}", r#"{"versions":{}}"#, r#"{"versions":[]}"#, r#"{"dist-tags":{"latest":1}}"#] {
        assert_eq!(error(text), Some(io::ErrorKind::InvalidData), "{text}");
    }
}

fn version(version: &str, published_at: Option<&str>) -> Found {
    Found::Version { version: version.to_owned(), published_at: published_at.map(str::to_owned) }
}

/// Dates come first in some registries.
#[test]
fn finds_the_version_in_any_order() {
    let tags = r#""dist-tags":{"latest":"2.0.0"}"#;
    let versions = r#""versions":{"1.0.0":{},"2.0.0":{},"1.5.0":{}}"#;
    let time = r#""time":{"1.5.0":"b","2.0.0":"a"}"#;
    let pinned = Target { pinned_major: Some(1), ..Target::new("pkg", "1.0.0") };
    for [a, b, c] in [
        [tags, versions, time],
        [tags, time, versions],
        [versions, tags, time],
        [versions, time, tags],
        [time, tags, versions],
        [time, versions, tags],
    ] {
        let text = format!("{{{a},{b},{c}}}");
        let find = |target: &Target| find(trickle(&text, 9).0, target, &|_| true, &mut NoShortcut).unwrap();
        assert_eq!(find(&Target::new("pkg", "1.0.0")), version("2.0.0", Some("a")), "{text}");
        assert_eq!(find(&pinned), version("1.5.0", Some("b")), "{text}");
    }
    let untagged = r#"{"dist-tags":{},"versions":{"1.0.0":{},"2.0.0":{}},"time":{}}"#;
    let find = |target: &Target| find(trickle(untagged, 9).0, target, &|_| true, &mut NoShortcut).unwrap();
    assert_eq!(find(&Target::new("pkg", "1.0.0")), version("2.0.0", Some("")));
    assert_eq!(find(&Target { pinned_major: Some(7), ..Target::new("pkg", "7.0.0") }), Found::Nothing);
}

struct NoShortcut;

impl Shortcut for NoShortcut {
    fn start(&mut self, _: &str) {}

    fn date(&mut self) -> Option<String> {
        None
    }
}

/// Finds the date after a while.
struct Slow {
    version: String,
    polls: usize,
}

impl Shortcut for Slow {
    fn start(&mut self, version: &str) {
        self.version += version;
    }

    fn date(&mut self) -> Option<String> {
        self.polls += 1;
        (self.polls == 100).then(|| "shortcut".to_owned())
    }
}

/// A package with a lot of versions, about 3 MB.
fn large() -> String {
    let versions: Vec<String> = (0..30_000)
        .map(|n| format!(r#""1.0.{n}":{{"dist":{{"tarball":"https://example.com/{n}.tgz","size":{n}}}}}"#))
        .collect();
    let versions = versions.join(",");
    format!(
        r#"{{"name":"big","dist-tags":{{"latest":"1.0.9"}},"versions":{{{versions}}},"time":{{"1.0.9":"2024-05-06T00:00:00.000Z"}}}}"#
    )
}

#[test]
fn stops_reading_as_soon_as_possible() {
    let target = Target::new("big", "1.0.0");
    let (response, read) = trickle(&large(), 4096);
    assert_eq!(find(response, &target, &|_| false, &mut NoShortcut).unwrap(), version("1.0.9", None));
    assert!(read.load(Ordering::Relaxed) < 400_000, "{read:?}");

    // The shortcut takes some time, in which reading goes on.
    let (response, read) = trickle(&large(), 4096);
    let mut shortcut = Slow { version: String::new(), polls: 0 };
    assert_eq!(find(response, &target, &|_| true, &mut shortcut).unwrap(), version("1.0.9", Some("shortcut")));
    assert_eq!((shortcut.version.as_str(), shortcut.polls), ("1.0.9", 100));
    assert!((FAR..FAR + 400_000).contains(&read.load(Ordering::Relaxed)), "{read:?}");
}

// ── Scans ────────────────────────────────────────────────────────────

/// What was asked, with the ETag that was sent along.
type Log = Mutex<Vec<(String, Option<String>)>>;

fn scan(http: &dyn Http, answers: &Answers, range: &str, show_all: bool) -> Vec<(String, Option<String>)> {
    let package_json = json!({ "dependencies": { "big": range } });
    let project = ProjectInfo {
        manager: PackageManager::Pnpm,
        cwd: ".".into(),
        name: "test".to_owned(),
        package_json: Some(serde_json::from_value::<PackageJson>(package_json).unwrap()),
    };
    let shell = FakeShell::printing("", 0);
    let fetcher = Fetcher { http, shell: &shell, answers, is_installed: &|_| true, on_progress: &|_| {} };
    let packages = fetcher.outdated(&project, show_all).unwrap();
    packages.into_iter().map(|package| (package.latest, package.latest_published_at)).collect()
}

fn log(log: &Log, request: &Request<'_>) {
    let etag = request.headers.iter().find(|(name, _)| *name == "if-none-match").map(|(_, etag)| (*etag).to_owned());
    log.lock().unwrap().push((request.url.replace("https://registry.npmjs.org/", ""), etag));
}

fn take(log: &Log) -> Vec<(String, Option<String>)> {
    std::mem::take(&mut log.lock().unwrap())
}

#[test]
fn asks_for_a_single_version_when_the_date_is_far_away() {
    let requests = Log::default();
    let registry = |upload: Value| {
        let requests = &requests;
        move |request: &Request<'_>| {
            log(requests, request);
            if request.url.ends_with("/big/1.0.9") { answer_json(upload.clone()) } else { answer(200, large()) }
        }
    };
    let date = |text: &str| vec![("1.0.9".to_owned(), Some(text.to_owned()))];
    let urls = |requests: Vec<(String, _)>| requests.into_iter().map(|(url, _)| url).collect::<Vec<_>>();

    let upload = json!({ "_npmOperationalInternal": { "tmp": "tmp/big_1.0.9_1733418125283_0.5123" } });
    assert_eq!(scan(&registry(upload), &Answers::default(), "^1.0.0", false), date("2024-12-05T17:02:05.283Z"));
    assert_eq!(urls(take(&requests)), ["big", "big/1.0.9"]);

    // Without that note, the end of the document still has the date.
    for upload in [json!({}), json!({ "_npmOperationalInternal": { "tmp": "something else" } })] {
        assert_eq!(scan(&registry(upload), &Answers::default(), "^1.0.0", false), date("2024-05-06T00:00:00.000Z"));
        assert_eq!(urls(take(&requests)), ["big", "big/1.0.9"]);
    }

    // Nobody needs the date of a version that is installed already.
    assert_eq!(scan(&registry(json!({})), &Answers::default(), "^1.0.9", false), []);
    assert_eq!(urls(take(&requests)), ["big"]);
}

#[test]
fn reuses_answers_that_are_still_right() {
    let requests = Log::default();
    let etag = Mutex::new("one");
    let registry = |request: &Request<'_>| {
        log(&requests, request);
        let etag = *etag.lock().unwrap();
        if request.headers.contains(&("if-none-match", etag)) {
            return answer(304, "");
        }
        let latest = if etag == "one" { "2.0.0" } else { "3.0.0" };
        let packument = json!({ "dist-tags": { "latest": latest }, "versions": {}, "time": { latest: format!("date of {latest}") } });
        Ok(Response { etag: Some(etag.to_owned()), ..answer_json(packument)? })
    };
    let expected = |version: &str| vec![(version.to_owned(), Some(format!("date of {version}")))];
    let sent = || take(&requests).into_iter().map(|(_, etag)| etag).collect::<Vec<_>>();
    let one = Some("one".to_owned());
    let answers = Answers::default();

    // Up to date, so there is no date to remember, and it is asked for in full once it is needed.
    assert_eq!(scan(&registry, &answers, "2.0.0", false), []);
    assert_eq!(scan(&registry, &answers, "2.0.0", false), []);
    assert_eq!(sent(), [None, one.clone()]);
    assert_eq!(scan(&registry, &answers, "1.0.0", false), expected("2.0.0"));
    assert_eq!(scan(&registry, &answers, "1.0.0", false), expected("2.0.0"));
    assert_eq!(sent(), [None, one.clone()]);

    *etag.lock().unwrap() = "two";
    assert_eq!(scan(&registry, &answers, "1.0.0", false), expected("3.0.0"));
    assert_eq!(sent(), [one]);
    // Channels and pinned versions have answers of their own.
    assert_eq!(scan(&registry, &answers, "1.0.0-beta.1", false), expected("3.0.0"));
    assert_eq!(sent(), [None]);
}

#[test]
fn never_shows_an_old_answer_without_asking() {
    let answers = Answers::default();
    let old = Answer { etag: "one".to_owned(), version: "2.0.0".to_owned(), published_at: Some(String::new()) };
    answers.insert("big".to_owned(), old);
    let package_json = serde_json::from_value(json!({ "dependencies": { "big": "1.0.0" } })).unwrap();
    let project = ProjectInfo {
        manager: PackageManager::Npm,
        cwd: ".".into(),
        name: String::new(),
        package_json: Some(package_json),
    };
    let shell = FakeShell::printing("", 0);
    let http = |_: &Request<'_>| offline();
    let fetcher =
        Fetcher { http: &http, shell: &shell, answers: &answers, is_installed: &|_| true, on_progress: &|_| {} };
    assert!(fetcher.outdated(&project, false).unwrap_err().contains("npm registry"));
}

#[test]
fn keeps_answers_between_runs() {
    let directory = TempDir::new();
    let store = Store::new(directory.path());
    let answers = store.load_answers();
    store.save_answers(&answers);
    assert!(!directory.path().join("registry.json").exists(), "nothing to save");

    let answer = |n: usize| Answer { etag: format!("W/\"{n}\""), version: format!("1.0.{n}"), published_at: None };
    for n in 0..2500 {
        answers.insert(format!("package-{n}"), answer(n));
        answers.insert("used-all-the-time".to_owned(), answer(n));
    }
    store.save_answers(&answers);
    let answers = store.load_answers();
    assert_eq!(answers.lock().len(), 2000, "old ones are forgotten");
    assert_eq!(answers.get("package-0"), None);
    assert_eq!(answers.get("package-2499"), Some(answer(2499)));
    assert_eq!(answers.get("used-all-the-time"), Some(answer(2499)));

    directory.write("registry.json", "{ broken");
    assert!(store.load_answers().lock().is_empty());
}

#[test]
fn turns_times_into_dates() {
    for (time, date) in [
        (0, "1970-01-01T00:00:00.000Z"),
        (951_782_399_999, "2000-02-28T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (1_735_689_599_001, "2024-12-31T23:59:59.001Z"),
        (1_733_418_125_283, "2024-12-05T17:02:05.283Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
    ] {
        assert_eq!(iso_date(time), date);
    }
}
