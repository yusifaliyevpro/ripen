use std::time::SystemTime;

use ink_tui::prelude::*;

use crate::services::SERVICES;
use crate::types::{OutdatedPackage, RegistryVersion};
use crate::utils::{format_age, is_from_today};

/// Lines that aren't versions: padding (2), title (1), current version (1), margin (1), line (1),
/// margin (1), count (1), margin (1), line (1) and hints (1).
const CHROME_LINES: usize = 11;

/// What to choose from, and which one is focused.
#[derive(Clone, PartialEq, Default)]
struct List {
    versions: Shared<Vec<RegistryVersion>>,
    cursor: usize,
    scroll: usize,
}

#[component]
fn VersionRow(version: RegistryVersion, current: String, is_focused: bool, now: SystemTime) -> Element {
    let is_current = version.version == current;
    let color = match (is_focused, is_current) {
        (true, _) => "whiteBright",
        (false, true) => "red",
        (false, false) => "white",
    };
    jsx! {
        <Box gap={2}>
            <Text color="cyanBright">{if is_focused { "❯" } else { " " }}</Text>
            <Box width={16}>
                <Text wrap="truncate-end" bold={is_focused} color={color}>{version.version}</Text>
            </Box>
            <Box width={6}>
                <Text color={if is_from_today(&version.date, now) { "yellow" } else { "gray" }}>
                    {format_age(&version.date, now)}
                </Text>
            </Box>
            if version.tag.as_deref() == Some("latest") { <Text color="greenBright">"latest"</Text> }
            if is_current { <Text color="red">"current"</Text> }
        </Box>
    }
}

#[component]
pub fn VersionPicker(
    package: OutdatedPackage,
    on_select: Callback<fn(String, String)>,
    on_cancel: Callback,
) -> Element {
    let services = use_context(&SERVICES);
    // Nothing while the versions are loading.
    let (list, set_list) = use_state(|| None::<List>);
    let (now, _) = use_state(SystemTime::now);
    let page = use_window_size().rows.saturating_sub(CHROME_LINES).max(1);

    let (name, current, target) = (package.name.clone(), package.current.clone(), package.target().to_owned());
    use_effect(
        move || {
            spawn(async move {
                let versions = services.versions(&name, &current).await;
                let cursor = versions.iter().position(|version| version.version == target).unwrap_or(0);
                let scroll = cursor.saturating_sub(page / 2);
                set_list.set(Some(List { versions: Shared::new(versions), cursor, scroll }));
            });
        },
        package.name.clone(),
    );

    let shown = list.clone();
    use_input(move |input, key| {
        if key.escape || input == "q" {
            return on_cancel.call();
        }
        let Some(mut list) = shown.clone() else { return };
        if key.up_arrow {
            list.cursor = list.cursor.saturating_sub(1);
            list.scroll = list.scroll.min(list.cursor);
        }
        if key.down_arrow {
            list.cursor = (list.cursor + 1).min(list.versions.len().saturating_sub(1));
            list.scroll = list.scroll.max((list.cursor + 1).saturating_sub(page));
        }
        if key.return_
            && let Some(version) = list.versions.get(list.cursor)
        {
            on_select.call(version.version.clone(), version.date.clone());
        }
        set_list.set(Some(list));
    });

    let message = match &list {
        None => Some(("gray", " fetching versions…")),
        Some(list) if list.versions.is_empty() => Some(("red", " Could not fetch versions.")),
        Some(_) => None,
    };
    let List { versions, cursor, scroll } = list.unwrap_or_default();
    let count = versions.len();

    jsx! {
        <Box flexDirection="column">
            <Box marginBottom={1} flexDirection="column">
                <Text bold color="cyanBright">" Pick version — " <Text color="whiteBright">{&package.name}</Text></Text>
                <Text color="gray">" current: " <Text color="red">{&package.current}</Text></Text>
                <Box marginTop={1}>
                    <Text color="gray">"────────────────────────────────"</Text>
                </Box>
            </Box>

            // Always the same number of lines, so that nothing moves.
            for line in 0..page {
                match (message.filter(|_| line == 0), versions.get(scroll + line)) {
                    (Some((color, text)), _) => <Text key={line} color={color}>{text}</Text>,
                    (None, Some(version)) => {
                        <VersionRow
                            key={&version.version}
                            version={version.clone()}
                            current={&package.current}
                            isFocused={scroll + line == cursor}
                            now={now}
                        />
                    }
                    (None, None) => <Text key={line} color={message.map(|_| "gray")}>" "</Text>,
                }
            }

            <Text color="gray">
                {if count > page {
                    format!("  showing {}–{} of {count}", scroll + 1, (scroll + page).min(count))
                } else {
                    " ".to_owned()
                }}
            </Text>

            <Box marginTop={1}>
                <Text color="gray">"────────────────────────────────"</Text>
            </Box>
            <Text color="gray">
                <Text color="white">"↑↓"</Text> " navigate  "
                <Text color="white">"enter"</Text> " select  "
                <Text color="white">"esc"</Text> " cancel"
            </Text>
        </Box>
    }
}
