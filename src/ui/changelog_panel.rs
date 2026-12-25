use std::time::Duration;

use ink_tui::prelude::*;

use super::MarkdownLine;
use crate::services::SERVICES;
use crate::types::{ChangelogResult, OutdatedPackage};

const LINE: &str = "────────────────────────────────────────────────────";

/// A key and what it does.
#[component]
fn Hint(keys: String, action: String) -> Element {
    jsx! { <Text color="gray"><Text color="white">{keys}</Text> " " {action}</Text> }
}

/// What the panel shows.
#[derive(Default)]
struct Notes {
    changelog: ChangelogResult,
    /// The repository's page on GitHub.
    repo_url: String,
}

/// The lines of an entry. There can be thousands of them, and scrolling doesn't change any.
#[component(memo)]
fn EntryBody(notes: Shared<Notes>, active: usize) -> Element {
    let body = notes.changelog.entries.get(active).map_or("", |entry| entry.body.as_str());
    jsx! {
        for (index, line) in body.split('\n').enumerate() {
            <MarkdownLine key={index} line={line} repoUrl={&notes.repo_url} />
        }
    }
}

#[component]
pub fn ChangelogPanel(package: OutdatedPackage, on_close: Callback) -> Element {
    let services = use_context(&SERVICES);
    // Nothing while they are loading.
    let (notes, set_notes) = use_state(|| None::<Shared<Notes>>);
    let (is_trying_file, set_trying_file) = use_state(|| false);
    let (is_opened, set_opened) = use_state(|| false);
    let (active, set_active) = use_state(|| 0);
    let (requested_scroll, set_requested_scroll) = use_state(|| 0);
    let content = use_ref(None);
    let metrics = use_box_metrics(content);
    let rows = i32::try_from(use_window_size().rows).unwrap_or(i32::MAX);

    let is_up_to_date = package.current == package.latest;
    let (name, latest) = (package.name.clone(), package.latest.clone());
    // An empty version asks for the history.
    let from = if is_up_to_date { String::new() } else { package.current.clone() };
    let source = services.clone();
    use_effect(
        move || {
            let changelog = source.changelog(&name, &from, &latest, Box::new(move || set_trying_file.set(true)));
            let repo_url = source.repo_url(&name);
            spawn(async move {
                let notes = Notes { changelog: changelog.await, repo_url: repo_url.await };
                // Start with the newest version for the history, and with the oldest for an update.
                let last = notes.changelog.entries.len().saturating_sub(1);
                set_active.set(if is_up_to_date { last } else { 0 });
                set_notes.set(Some(Shared::new(notes)));
            });
        },
        package.name.clone(),
    );

    let is_loading = notes.is_none();
    let notes = notes.unwrap_or_default();
    let Notes { changelog: ChangelogResult { entries, is_rate_limited, file }, repo_url } = &*notes;
    let entry = entries.get(active);
    let count = entries.len();
    let has_whole_file = file.as_ref().is_some_and(|file| !file.is_structured);
    // A changelog file takes the place of the releases, which are empty then.
    let releases_url = match file {
        Some(file) => file.url.clone(),
        None if repo_url.is_empty() => String::new(),
        None => format!("{repo_url}/releases"),
    };

    let shows_navigator = count > 1 || file.is_some();
    // Header (5), navigator (2), footer (3) and one line to spare. The rest is for the notes, however
    // long they are, so that nothing moves.
    let body_height = (rows - 9 - if shows_navigator { 2 } else { 0 }).max(3);
    let max_scroll = (metrics.height - body_height).max(0);
    let scroll = requested_scroll.min(max_scroll);

    let (entry_url, all_url) = (entry.map(|entry| entry.url.clone()), releases_url.clone());
    use_input(move |input, key| {
        if key.escape || input == "q" || input == "c" {
            return on_close.call();
        }
        if (key.left_arrow || key.right_arrow) && count > 1 {
            set_requested_scroll.set(0);
            set_active.update(
                move |active: usize| {
                    if key.left_arrow { active.saturating_sub(1) } else { (active + 1).min(count - 1) }
                },
            );
            return;
        }

        let distance = match () {
            () if key.up_arrow => -1,
            () if key.down_arrow => 1,
            () if key.page_up => -body_height,
            () if key.page_down => body_height,
            () => 0,
        };
        // The size is known a moment after the notes appear. Keys pressed before that count too.
        let limit = if metrics.has_measured { max_scroll } else { i32::MAX };
        set_requested_scroll.update(move |scroll: i32| (scroll.min(max_scroll) + distance).clamp(0, limit));

        let url = match input {
            "r" => all_url.as_str(),
            "o" => entry_url.as_deref().unwrap_or_default(),
            _ => "",
        };
        if !url.is_empty() {
            services.open_in_browser(url);
            set_opened.set(true);
            set_timeout(move || set_opened.set(false), Duration::from_secs(2));
        }
    });

    let arrow = |symbol: &'static str, is_possible: bool| {
        jsx! { <Text color={is_possible.then_some("white")}>{symbol}</Text> }
    };

    jsx! {
        <Box flexDirection="column">
            <Box flexDirection="column" marginTop={1} marginBottom={1}>
                <Text bold color="magentaBright">" Changelog — " <Text color="whiteBright">{&package.name}</Text></Text>
                <Text color="gray">
                    "  "
                    <Text color="red">{&package.current}</Text>
                    <Text color="gray">" → "</Text>
                    <Text color="greenBright">{&package.latest}</Text>
                </Text>
                <Text color="gray">{LINE}</Text>
            </Box>

            if shows_navigator {
                <Box marginBottom={1} gap={1}>
                    if let Some(file) = file.as_ref().filter(|_| has_whole_file) {
                        <Text color="gray">
                            "  Showing full " <Text color="cyanBright">{&file.name}</Text>
                            ". Scroll to find your version."
                        </Text>
                    } else {
                        <Text color="gray">
                            "  "
                            if count > 1 { {arrow("←", active > 0)} " " }
                            <Text color="cyanBright" bold>{entry.map(|entry| &entry.version)}</Text>
                            " "
                            if count > 1 {
                                <Text>"(" {active + 1} "/" {count} ")"</Text>
                                " "
                                {arrow("→", active < count - 1)}
                                " "
                            }
                            if let Some(file) = file { <Text>"from " {&file.name}</Text> }
                        </Text>
                    }
                </Box>
            }

            <Box height={body_height} flexDirection="column" overflow="hidden" contentOffsetY={scroll}>
                if is_loading {
                    <Text color="gray">
                        {if is_trying_file {
                            " no GitHub release notes, trying CHANGELOG.md…"
                        } else {
                            " fetching release notes…"
                        }}
                    </Text>
                } else if *is_rate_limited {
                    <Box flexDirection="column">
                        <Text color="yellow">" GitHub rate limit reached (60 requests/hour for unauthenticated use)."</Text>
                        <Text color="gray">" Install the GitHub CLI and log in to raise the limit to 5,000/hour:"</Text>
                        <Text color="gray">"   " <Text color="white">"gh auth login"</Text> " — https://cli.github.com"</Text>
                        if !releases_url.is_empty() {
                            <Text color="gray">
                                " Or press " <Text color="white">"r"</Text> " to open the releases page in browser."
                            </Text>
                        }
                    </Box>
                } else if entry.is_some() {
                    // Without flexShrink={0} the notes would be squeezed instead of being scrolled.
                    <Box ref={content} flexDirection="column" flexShrink={0}>
                        <EntryBody notes={notes} active={active} />
                    </Box>
                } else {
                    <Box flexDirection="column">
                        <Text color="gray">" No GitHub release notes found between these versions."</Text>
                        if releases_url.is_empty() {
                            <Text color="gray">" Check the package repository manually."</Text>
                        } else {
                            <Text color="gray">
                                " Press " <Text color="white">"r"</Text> " to open releases page in browser."
                            </Text>
                        }
                    </Box>
                }
            </Box>

            <Box flexDirection="column" marginTop={1}>
                <Text color="gray">{LINE}</Text>
                <Box gap={3}>
                    <Hint keys="↑↓" action="scroll" />
                    if count > 1 {
                        <Hint keys="←→" action={if file.is_some() { "versions" } else { "releases" }} />
                    }
                    <Hint keys="PgUp/Dn" action="fast" />
                    if entry.is_some_and(|entry| !entry.url.is_empty()) {
                        <Hint
                            keys="o"
                            action={match file {
                                None => "open release",
                                Some(_) if has_whole_file => "open file",
                                Some(_) => "open section",
                            }}
                        />
                    }
                    if !releases_url.is_empty() && !has_whole_file {
                        <Hint keys="r" action={if file.is_some() { "full changelog" } else { "all releases" }} />
                    }
                    <Hint keys="esc" action="close" />
                </Box>
                if is_opened { <Text color="greenBright">" ✓ opened in browser"</Text> }
            </Box>
        </Box>
    }
}
