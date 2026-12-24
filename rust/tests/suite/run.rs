//! These start Node.js, which ripen's users have anyway.

use std::env::current_dir;
use std::sync::Mutex;

use ripen::run::{Processes, RunResult, Shell};

fn node(code: &str, arguments: &[&str]) -> RunResult {
    let arguments = [&["-e", code], arguments].concat();
    Processes.run("node", &arguments, None, &|_| {}).unwrap()
}

#[test]
fn captures_output_and_exit_code() {
    let result = node("process.stdout.write('out'); process.stderr.write('warn')", &[]);
    assert_eq!(result, RunResult { stdout: "out".to_owned(), stderr: "warn".to_owned(), exit_code: Some(0) });
}

/// Like `npm outdated`, which exits with 1 and still prints what is needed.
#[test]
fn a_non_zero_exit_code_is_a_normal_result() {
    let result = node("process.stdout.write('partial'); process.exit(1)", &[]);
    assert_eq!((result.stdout.as_str(), result.exit_code), ("partial", Some(1)));
}

#[test]
fn strips_one_line_break_at_the_end() {
    assert_eq!(node("process.stdout.write('value\\n')", &[]).stdout, "value");
    assert_eq!(node("process.stdout.write('x\\r\\n')", &[]).stdout, "x");
    assert_eq!(node("process.stdout.write('no-newline')", &[]).stdout, "no-newline");
}

#[test]
fn forwards_all_output_while_still_buffering_it() {
    let chunks = Mutex::new(String::new());
    let code = "process.stderr.write('a warning'); process.stdout.write('{}')";
    let result = Processes.run("node", &["-e", code], None, &|chunk| *chunks.lock().unwrap() += chunk).unwrap();
    let chunks = chunks.into_inner().unwrap();
    assert!(chunks.contains("a warning") && chunks.contains("{}"));
    assert_eq!((result.stdout.as_str(), result.stderr.as_str()), ("{}", "a warning"));
}

#[test]
fn runs_in_the_given_directory() {
    let directory = current_dir().unwrap().join("tests");
    let result = Processes.run("node", &["-e", "process.stdout.write(process.cwd())"], Some(&directory), &|_| {});
    assert_eq!(result.unwrap().stdout, directory.to_str().unwrap());
}

#[test]
fn fails_for_a_missing_program() {
    assert!(Processes.run("ripen-no-such-program", &[], None, &|_| {}).is_err());
}

#[test]
fn passes_arguments_through_verbatim() {
    let tricky = "a b & c (d) %PATH% \"e\"";
    assert_eq!(node("process.stdout.write(process.argv.at(-1))", &[tricky]).stdout, tricky);
    assert_eq!(node("process.stdout.write(String(process.argv.length))", &["one two", "three"]).stdout, "3");
}

#[test]
fn buffers_large_output_in_full() {
    assert_eq!(node("process.stdout.write('a'.repeat(200000))", &[]).stdout.len(), 200_000);
}

/// npm is a `.cmd` file on Windows, which isn't found without help.
#[test]
fn starts_package_managers() {
    let result = Processes.run("npm", &["--version"], None, &|_| {}).unwrap();
    assert!(result.stdout.starts_with(|character: char| character.is_ascii_digit()), "{result:?}");
}
