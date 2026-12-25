use ink_tui::prelude::*;

use super::{ChangelogPanel, PackageList, SelfUpdatePrompt, Settings, TerminalOutputBox, VersionPicker};
use crate::build_commands::build_update_commands;
use crate::fetcher::Progress;
use crate::hooks::{use_packages, use_self_update, use_terminal_output};
use crate::services::{SERVICES, Scan, Services};
use crate::types::{Installation, ProjectInfo, RipenConfig, Screen};

const OUTPUT_LINES: usize = 3;

/// Why the app ended, for the message that is printed afterwards.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The commands are in the clipboard.
    Copied,
    /// There is no clipboard, so somebody has to show the commands.
    NotCopied(String),
    /// Everything is up to date.
    Empty,
    Cancelled,
}

/// Copy the commands, and say how that went.
fn copy(services: &dyn Services, commands: String) -> Outcome {
    if services.copy_to_clipboard(&commands) { Outcome::Copied } else { Outcome::NotCopied(commands) }
}

#[component]
pub fn App(project: ProjectInfo, global: bool, show_all: bool, version: String, installation: Installation) -> Element {
    let app = use_app();
    let services = use_context(&SERVICES);
    let self_update = use_self_update(&version, installation);

    let (screen, set_screen) = use_state(|| if self_update.has_update { Screen::SelfUpdate } else { Screen::Loading });
    let (config, set_config) = use_state(|| services.load_config());
    let (frequency, _) = use_state(|| Shared::new(services.load_frequency()));
    let (active, set_active) = use_state(|| 0);
    let (error, set_error) = use_state(String::new);
    let packages = use_packages();
    let change_packages = packages.change();
    let (output, terminal) = use_terminal_output(OUTPUT_LINES);

    use_input(move |input, key| {
        if key.ctrl && input == "c" {
            app.exit_with(Outcome::Cancelled);
        }
    });

    // The message appears once the normal screen is back.
    use_effect(
        move || {
            if screen == Screen::Empty {
                app.exit_with(Outcome::Empty);
            }
        },
        screen,
    );

    let has_started = use_ref(false);
    let source = services.clone();
    let scan = Scan {
        project: project.clone(),
        is_global: global,
        show_all,
        excluded_managers: config.excluded_global_managers.clone(),
    };
    use_effect(
        move || {
            if screen != Screen::Loading || has_started.current() {
                return;
            }
            has_started.set(true);
            terminal.set_message("Checking for outdated packages…".to_owned());
            // Several package managers run in global mode. Their commands appear in the output instead.
            terminal.set_command(if global { "" } else { "Checking npm registry…" }.to_owned());
            let on_progress = move |progress| match progress {
                Progress::Line(line) => terminal.add_line(line),
                Progress::Checked(..) if global => {}
                Progress::Checked(checked, total) => {
                    terminal.set_message(format!("Checking for outdated packages… ({checked}/{total})"));
                }
            };
            spawn(async move {
                match source.outdated(scan, Box::new(on_progress)).await {
                    Err(message) => {
                        set_error.set(message);
                        set_screen.set(Screen::Error);
                    }
                    Ok(packages) if packages.is_empty() => set_screen.set(Screen::Empty),
                    Ok(packages) => {
                        change_packages.set(packages);
                        set_screen.set(Screen::List);
                        source.prepare_github_token();
                    }
                }
            });
        },
        screen,
    );

    let updater = services.clone();
    let update_command = self_update.command(config.sfw_firewall);
    let update_self = move || {
        app.exit_with(copy(&*updater, update_command.clone()));
    };
    let saver = services.clone();
    let change_config = move |config: RipenConfig| {
        saver.save_config(&config);
        set_config.set(config);
    };
    let (list, sfw_firewall) = (packages.list.clone(), config.sfw_firewall);
    let confirm = move || {
        let selected: Vec<_> = list.iter().filter(|package| package.selected).cloned().collect();
        if selected.is_empty() {
            return;
        }
        let commands = build_update_commands(project.manager, &selected, global, sfw_firewall);
        services.increment_frequency(&selected.iter().map(|package| package.name.as_str()).collect::<Vec<_>>());
        app.exit_with(copy(&*services, commands.join(" && ")));
    };
    let show_list = move || set_screen.set(Screen::List);

    match screen {
        Screen::SelfUpdate => {
            return jsx! {
                <SelfUpdatePrompt
                    currentVersion={version}
                    latestVersion={self_update.latest_version.unwrap_or_default()}
                    onUpdate={update_self}
                    onSkip={move || set_screen.set(Screen::Loading)}
                />
            };
        }
        Screen::Loading => {
            return jsx! {
                <TerminalOutputBox
                    message={output.message}
                    command={output.command}
                    outputLines={output.lines}
                    maxLines={OUTPUT_LINES}
                />
            };
        }
        Screen::Error => {
            return jsx! {
                <Box flexDirection="column" padding={1}>
                    <Text color="greenBright" bold>" ripen"</Text>
                    <Box marginTop={1} flexDirection="column" gap={1}>
                        <Text color="red">"✗ Could not fetch outdated packages"</Text>
                        <Text color="gray">{error}</Text>
                        <Box marginTop={1}>
                            <Text color="gray">
                                "This usually means a network issue. Check your connection and try again."
                            </Text>
                        </Box>
                    </Box>
                </Box>
            };
        }
        Screen::Empty => return Element::EMPTY,
        Screen::List | Screen::VersionPicker | Screen::Changelog | Screen::Settings => {}
    }

    let active_package = packages.list.get(active).cloned();
    jsx! {
        <>
            match (screen, active_package) {
                (Screen::Settings, _) => {
                    <Box padding={1}>
                        <Settings config={config} onConfigChange={change_config} onClose={show_list} />
                    </Box>
                }
                (Screen::VersionPicker, Some(package)) => {
                    <Box padding={1}>
                        <VersionPicker
                            package={package}
                            onSelect={move |version, published_at| {
                                change_packages.choose_version(active, version, published_at);
                                show_list();
                            }}
                            onCancel={show_list}
                        />
                    </Box>
                }
                (Screen::Changelog, Some(package)) => {
                    <Box padding={1}>
                        <ChangelogPanel package={package} onClose={show_list} />
                    </Box>
                }
                _ => {}
            }
            // Only hidden while something else is open, so that it keeps its state.
            <Box padding={1} display={if screen == Screen::List { "flex" } else { "none" }}>
                <PackageList
                    packages={packages.list}
                    config={config}
                    frequency={frequency}
                    showAll={show_all}
                    isActive={screen == Screen::List}
                    onToggle={move |index| change_packages.toggle_one(index)}
                    onToggleMany={move |indices| change_packages.toggle_many(indices)}
                    onSelectVersion={move |index| {
                        set_active.set(index);
                        set_screen.set(Screen::VersionPicker);
                    }}
                    onViewChangelog={move |index| {
                        set_active.set(index);
                        set_screen.set(Screen::Changelog);
                    }}
                    onConfirm={confirm}
                    onOpenSettings={move || set_screen.set(Screen::Settings)}
                />
            </Box>
        </>
    }
}
