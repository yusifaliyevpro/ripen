//! Remembers what the registry said about packages. When nothing has changed since, it answers a
//! request in a few milliseconds and without sending the package again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// The oldest ones are forgotten first.
const MOST: usize = 2000;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Answer {
    pub etag: String,
    pub version: String,
    /// `None` when nobody needed to know it.
    pub published_at: Option<String>,
}

#[derive(Default)]
pub struct Answers {
    answers: Mutex<IndexMap<String, Answer>>,
    has_changed: AtomicBool,
}

impl From<IndexMap<String, Answer>> for Answers {
    fn from(answers: IndexMap<String, Answer>) -> Self {
        Self { answers: Mutex::new(answers), has_changed: AtomicBool::new(false) }
    }
}

impl Answers {
    pub fn get(&self, key: &str) -> Option<Answer> {
        self.lock().get(key).cloned()
    }

    pub fn insert(&self, key: String, answer: Answer) {
        self.has_changed.store(true, Ordering::Relaxed);
        let mut answers = self.lock();
        answers.shift_remove(&key);
        answers.insert(key, answer);
        if answers.len() > MOST {
            answers.shift_remove_index(0);
        }
    }

    pub fn has_changed(&self) -> bool {
        self.has_changed.load(Ordering::Relaxed)
    }

    pub fn lock(&self) -> MutexGuard<'_, IndexMap<String, Answer>> {
        self.answers.lock().unwrap_or_else(|error| error.into_inner())
    }
}
