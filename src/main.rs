use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use ink_tui::prelude::*;
use ripen::colors;
use ripen::detector::{detect_installation, get_project_info, has_package_json};
use ripen::ui::{App, Outcome};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "
  ripen — interactive dependency updater

  Usage:
    ripen           check current project
    ripen -g        check global packages
    ripen -a        show all packages, not just outdated ones
    ripen -h       show this help
    ripen -v        show version

  Controls (inside TUI):
    ↑ ↓       navigate packages
    space     toggle select
    v         pick specific version
    c         view changelog / release notes
    enter     copy update command to clipboard & exit
    esc       cancel / go back
";

fn main() -> Result<ExitCode> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let has = |long: &str, short: &str| arguments.iter().any(|argument| argument == long || argument == short);

    if has("--version", "-v") {
        println!("{VERSION}");
        return Ok(ExitCode::SUCCESS);
    }
    if has("--help", "-h") {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }

    let is_global = has("--global", "-g");
    let cwd = env::current_dir()?;
    if !is_global && !has_package_json(&cwd) {
        println!("\n  No package.json found in this directory.\n");
        println!("  Run ripen inside a Node.js project, or use ripen -g for global packages.\n");
        return Ok(ExitCode::FAILURE);
    }

    let project = get_project_info(&cwd);
    let cargo_home = env::var_os("CARGO_HOME").map(PathBuf::from);
    let installation = detect_installation(&env::current_exe().unwrap_or_default(), cargo_home.as_deref());
    let label = if is_global { "global".to_owned() } else { project.name.clone() };
    let element = jsx! {
        <App
            project={project}
            global={is_global}
            showAll={has("--all", "-a")}
            version={VERSION}
            installation={installation}
        />
    };
    let options = RenderOptions {
        exit_on_ctrl_c: false,
        alternate_screen: true,
        incremental_rendering: true,
        ..RenderOptions::default()
    };
    // Printed after the alternate screen is gone, so that it stays visible.
    match render_with(element, options).wait_for_result()? {
        Some(Outcome::Copied) => println!("  {}", colors::green("Copied to clipboard.")),
        Some(Outcome::NotCopied(commands)) => {
            println!("  {}\n\n{commands}\n", colors::yellow("Could not copy to the clipboard. This is the command:"));
            if cfg!(target_os = "linux") {
                println!("  {}", colors::dim("Install xclip, xsel or wl-clipboard to have it copied next time."));
            }
        }
        Some(Outcome::Empty) => {
            println!("  {}", colors::green(&format!("✓ All packages are up to date in {label}.")));
        }
        Some(Outcome::Cancelled) => println!("  {}", colors::dim("Cancelled.")),
        None => {}
    }
    Ok(ExitCode::SUCCESS)
}
