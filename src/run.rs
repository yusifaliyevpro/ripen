//! Runs other programs.

use std::env;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

use crate::detector::find_program;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct RunResult {
    /// Without the line break at the end.
    pub stdout: String,
    pub stderr: String,
    /// `None` when the program was stopped by a signal.
    pub exit_code: Option<i32>,
}

/// Runs a program until it ends. `on_data` gets everything it prints right away.
pub trait Shell: Send + Sync {
    fn run(
        &self,
        program: &str,
        arguments: &[&str],
        cwd: Option<&Path>,
        on_data: &(dyn Fn(&str) + Sync),
    ) -> io::Result<RunResult>;
}

/// Starts real programs.
pub struct Processes;

impl Shell for Processes {
    fn run(
        &self,
        program: &str,
        arguments: &[&str],
        cwd: Option<&Path>,
        on_data: &(dyn Fn(&str) + Sync),
    ) -> io::Result<RunResult> {
        // Windows only finds `.exe` files by itself, and npm is a `.cmd` file.
        let path = find_program(program, &env::var("PATH").unwrap_or_default());
        let mut command = Command::new(path.as_deref().unwrap_or(Path::new(program)));
        command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        let mut child = command.spawn()?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let (stdout, stderr) = thread::scope(|scope| {
            let stderr = scope.spawn(|| read(stderr, on_data));
            (read(stdout, on_data), stderr.join().unwrap_or_default())
        });
        Ok(RunResult { stdout, stderr, exit_code: child.wait()?.code() })
    }
}

fn read(output: Option<impl Read>, on_data: &dyn Fn(&str)) -> String {
    let Some(mut output) = output else { return String::new() };
    let (mut all, mut chunk) = (Vec::new(), [0; 8192]);
    while let Ok(length @ 1..) = output.read(&mut chunk) {
        on_data(&String::from_utf8_lossy(&chunk[..length]));
        all.extend_from_slice(&chunk[..length]);
    }
    let text = String::from_utf8_lossy(&all);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    text.strip_suffix('\r').unwrap_or(text).to_owned()
}
