//! Checks the project in the current directory without a UI, for `bench/scan.mjs`.
//! Waits for the end of its input before it exits, so that its memory can be measured.

use std::io::{Read, stdin};
use std::time::Instant;

use ripen::config::Store;
use ripen::detector::{get_project_info, is_manager_installed};
use ripen::fetcher::Fetcher;
use ripen::http::Internet;
use ripen::run::Processes;

fn main() {
    let project = get_project_info(&std::env::current_dir().unwrap());
    let store = Store::default();
    let answers = store.load_answers();
    let fetcher = Fetcher {
        answers: &answers,
        http: &Internet,
        shell: &Processes,
        is_installed: &is_manager_installed,
        on_progress: &|_| {},
    };
    let start = Instant::now();
    let packages = fetcher.outdated(&project, true).unwrap();
    store.save_answers(&answers);
    println!("{}", start.elapsed().as_secs_f64() * 1000.0);
    for package in packages {
        println!("{} {} {}", package.name, package.latest, package.latest_published_at.unwrap_or_default());
    }
    println!("done");
    let _ = stdin().read(&mut [0]);
}
