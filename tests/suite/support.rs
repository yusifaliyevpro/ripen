use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ripen::http::{Http, Request, Response};
use ripen::run::{RunResult, Shell};
use ripen::types::{DependencyType, OutdatedPackage};
use serde_json::{Value, json};

pub const UP: &str = "\x1b[A";
pub const DOWN: &str = "\x1b[B";
pub const RIGHT: &str = "\x1b[C";
pub const PAGE_DOWN: &str = "\x1b[6~";
pub const ESCAPE: &str = "\x1b";

/// An update from 1.0.0 to 2.0.0.
pub fn package(name: &str) -> OutdatedPackage {
    OutdatedPackage::new(name, "1.0.0", "2.0.0")
}

pub fn package_of(kind: DependencyType, name: &str) -> OutdatedPackage {
    OutdatedPackage { kind, ..package(name) }
}

pub fn names(packages: &[OutdatedPackage]) -> Vec<&str> {
    packages.iter().map(|package| package.name.as_str()).collect()
}

/// A directory of its own, which is removed at the end of the test.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("ripen-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, file: &str, text: impl AsRef<[u8]>) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn answer(status: u16, body: impl Into<Vec<u8>>) -> io::Result<Response> {
    Ok(Response { status, url: String::new(), etag: None, body: Box::new(io::Cursor::new(body.into())) })
}

pub fn answer_json(body: Value) -> io::Result<Response> {
    answer(200, body.to_string())
}

pub fn offline() -> io::Result<Response> {
    Err(io::ErrorKind::ConnectionRefused.into())
}

/// A registry with some packages, which writes down what it was asked.
#[derive(Default)]
pub struct FakeRegistry {
    packuments: HashMap<String, Value>,
    pub requests: Mutex<Vec<String>>,
}

impl FakeRegistry {
    pub fn new(packages: &[(&str, Value)]) -> Self {
        let packuments = packages.iter().map(|(name, packument)| ((*name).replace('/', "%2F"), packument.clone()));
        Self { packuments: packuments.collect(), requests: Mutex::default() }
    }
}

impl Http for FakeRegistry {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        self.requests.lock().unwrap().push(request.url.to_owned());
        let name = request.url.strip_prefix("https://registry.npmjs.org/").unwrap().replace("%40", "@");
        self.packuments.get(&name).cloned().map_or_else(|| answer(404, "not found"), answer_json)
    }
}

/// A package with only one version.
pub fn packument(latest: &str) -> Value {
    json!({ "dist-tags": { "latest": latest }, "versions": { latest: {} }, "time": {} })
}

/// Answers every command with the same result.
pub struct FakeShell(pub io::Result<RunResult>);

impl FakeShell {
    pub fn printing(stdout: impl Into<String>, exit_code: i32) -> Self {
        Self(Ok(RunResult { stdout: stdout.into(), stderr: String::new(), exit_code: Some(exit_code) }))
    }
}

impl Shell for FakeShell {
    fn run(&self, _: &str, _: &[&str], _: Option<&Path>, on_data: &(dyn Fn(&str) + Sync)) -> io::Result<RunResult> {
        match &self.0 {
            Ok(result) => {
                on_data(&result.stderr);
                Ok(result.clone())
            }
            Err(error) => Err(error.kind().into()),
        }
    }
}

/// Collects calls of a callback.
pub struct Calls<T>(std::rc::Rc<RefCell<Vec<T>>>);

impl<T> Clone for Calls<T> {
    fn clone(&self) -> Self {
        Self(std::rc::Rc::clone(&self.0))
    }
}

impl<T: Clone> Calls<T> {
    pub fn new() -> Self {
        Self(std::rc::Rc::default())
    }

    pub fn add(&self, call: T) {
        self.0.borrow_mut().push(call);
    }

    pub fn all(&self) -> Vec<T> {
        self.0.borrow().clone()
    }
}
