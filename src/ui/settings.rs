use ink_tui::prelude::*;

use super::SettingsToggle;
use crate::fetcher::GLOBAL_MANAGERS;
use crate::types::{PackageManager, RipenConfig};

/// A setting that is on or off.
struct Toggle {
    label: &'static str,
    description: &'static str,
    value: fn(&mut RipenConfig) -> &mut bool,
}

const TOGGLES: [Toggle; 5] = [
    Toggle {
        label: "Sort by update frequency",
        description: "Packages you update often appear at the top",
        value: |config| &mut config.frequency_sort,
    },
    Toggle {
        label: "Separate dev dependencies",
        description: "Show dependencies and devDependencies in separate groups",
        value: |config| &mut config.separate_dev_deps,
    },
    Toggle {
        label: "Enable scope grouping",
        description: "Group scoped packages listed below under their scope prefix",
        value: |config| &mut config.group_by_scope,
    },
    Toggle {
        label: "Show grouped scopes on top",
        description: "Grouped scope packages appear before ungrouped ones",
        value: |config| &mut config.groups_on_top,
    },
    Toggle {
        label: "SFW firewall",
        description: "Prepend \"sfw\" before every generated install command",
        value: |config| &mut config.sfw_firewall,
    },
];
const GROUPS_ON_TOP: usize = 3;

/// The rows that can be focused, by position: toggles, managers, the header of the scopes, scopes.
const MANAGERS: usize = TOGGLES.len();
const SCOPES_HEADER: usize = MANAGERS + 1;
const FIRST_SCOPE: usize = SCOPES_HEADER + 1;

/// Title and hints, with a margin each.
const CHROME_LINES: i32 = 4;

fn toggle_manager(config: &mut RipenConfig, manager: PackageManager) {
    let excluded = &mut config.excluded_global_managers;
    if excluded.contains(&manager) {
        excluded.retain(|other| *other != manager);
    } else if GLOBAL_MANAGERS.iter().any(|other| *other != manager && !excluded.contains(other)) {
        // The last one stays. Without any, everything would seem to be up to date.
        excluded.push(manager);
    }
}

fn add_scope(config: &mut RipenConfig, scope: &str) {
    let scope = if scope.starts_with('@') { scope.to_owned() } else { format!("@{scope}") };
    if !config.group_scopes.contains(&scope) {
        config.group_scopes.push(scope);
    }
}

#[component]
pub fn Settings(config: RipenConfig, on_config_change: Callback<fn(RipenConfig)>, on_close: Callback) -> Element {
    // The name of a new scope while it is typed.
    let (input_value, set_input_value) = use_state(|| None::<String>);
    let (manager_cursor, set_manager_cursor) = use_state(|| 0_usize);
    let (cursor, set_cursor) = use_state(|| 0_usize);
    let last_row = SCOPES_HEADER + config.group_scopes.len();

    let (old_config, typed) = (config.clone(), input_value.clone());
    use_input(move |input, key| {
        let change = |change: &dyn Fn(&mut RipenConfig)| {
            let mut config = old_config.clone();
            change(&mut config);
            if config != old_config {
                on_config_change.call(config);
            }
        };

        if let Some(mut value) = typed.clone() {
            if key.escape {
                return set_input_value.set(None);
            }
            if key.return_ {
                let scope = value.trim();
                if !scope.is_empty() {
                    change(&|config| add_scope(config, scope));
                }
                return set_input_value.set(None);
            }
            if key.backspace || key.delete {
                value.pop();
            } else if !key.ctrl && !key.meta {
                value += input;
            }
            return set_input_value.set(Some(value));
        }

        if key.up_arrow {
            set_cursor.set(cursor.saturating_sub(1));
        }
        if key.down_arrow {
            set_cursor.set((cursor + 1).min(last_row));
        }
        if cursor == MANAGERS {
            if key.left_arrow {
                set_manager_cursor.set(manager_cursor.saturating_sub(1));
            }
            if key.right_arrow {
                set_manager_cursor.set((manager_cursor + 1).min(GLOBAL_MANAGERS.len() - 1));
            }
        }

        if input == " " || key.return_ {
            match cursor {
                MANAGERS => change(&|config| toggle_manager(config, GLOBAL_MANAGERS[manager_cursor])),
                SCOPES_HEADER => set_input_value.set(Some(String::new())),
                _ => {
                    if let Some(toggle) = TOGGLES.get(cursor) {
                        change(&|config| *(toggle.value)(config) ^= true);
                    }
                }
            }
        }
        if input == "a" && !key.ctrl && cursor == SCOPES_HEADER {
            set_input_value.set(Some(String::new()));
        }
        if (key.backspace || key.delete || (input == "d" && !key.ctrl)) && cursor >= FIRST_SCOPE {
            change(&|config| drop(config.group_scopes.remove(cursor - FIRST_SCOPE)));
            if cursor == last_row {
                set_cursor.set(cursor - 1);
            }
        }
        if key.escape || input == "s" {
            on_close.call();
        }
    });

    // The title and hints stay where they are. What is between them scrolls with the focused row.
    let height = i32::try_from(use_window_size().rows).unwrap_or(i32::MAX).saturating_sub(2).max(1);
    let body_height = (height - CHROME_LINES).max(3);
    let content_ref = use_ref(None);
    let focus_ref = use_ref(None);
    let content = use_box_metrics(content_ref);
    let focus = use_box_metrics(focus_ref);
    let (scroll, set_scroll) = use_state(|| 0);
    let mut next_scroll = scroll;
    if focus.has_measured {
        next_scroll = next_scroll.max(focus.top + focus.height - body_height).min(focus.top);
    }
    if content.has_measured {
        next_scroll = next_scroll.min(content.height - body_height);
    }
    let next_scroll = next_scroll.max(0);
    if next_scroll != scroll {
        set_scroll.set(next_scroll);
    }
    let ref_if = |is_focused: bool| is_focused.then_some(focus_ref);

    let is_grouping = config.group_by_scope;
    let color_if = |is_focused: bool| match (is_grouping, is_focused) {
        (false, _) => "gray",
        (true, true) => "whiteBright",
        (true, false) => "white",
    };

    jsx! {
        <Box flexDirection="column" height={height}>
            <Box marginBottom={1} flexDirection="column" flexShrink={0}>
                <Text bold color="greenBright">" ripen " <Text color="gray">"-- settings"</Text></Text>
            </Box>

            <Box height={body_height} flexDirection="column" overflow="hidden" contentOffsetY={next_scroll}>
                // Rows are measured relative to this box, so they are its direct children.
                <Box ref={content_ref} flexDirection="column" flexShrink={0} paddingBottom={1}>
                    for (index, toggle) in TOGGLES.iter().enumerate() {
                        let checked = *(toggle.value)(&mut config.clone());
                        <Box key={toggle.label} ref={ref_if(index == cursor)}>
                            <SettingsToggle
                                label={toggle.label}
                                description={toggle.description}
                                checked={checked}
                                focused={index == cursor}
                                disabled={index == GROUPS_ON_TOP && !is_grouping}
                            />
                        </Box>
                    }

                    <Box ref={ref_if(cursor == MANAGERS)} flexDirection="column">
                        <Box gap={1}>
                            <Text color="greenBright">{if cursor == MANAGERS { ">" } else { " " }}</Text>
                            <Text
                                bold={cursor == MANAGERS}
                                color={if cursor == MANAGERS { "whiteBright" } else { "white" }}
                            >
                                "Global scan"
                            </Text>
                            for (index, manager) in GLOBAL_MANAGERS.into_iter().enumerate() {
                                let is_scanned = !config.excluded_global_managers.contains(&manager);
                                <Text
                                    key={manager}
                                    inverse={cursor == MANAGERS && index == manager_cursor}
                                    color={if is_scanned { "greenBright" } else { "gray" }}
                                >
                                    "[" {if is_scanned { "x" } else { " " }} "] " {manager.name()}
                                </Text>
                            }
                        </Box>
                        <Box marginLeft={4}>
                            <Text color="gray">
                                "Package managers checked by ripen -g"
                                if cursor == MANAGERS { " (←→ pick, space toggle)" }
                            </Text>
                        </Box>
                    </Box>

                    <Box ref={ref_if(cursor == SCOPES_HEADER && input_value.is_none())} flexDirection="column">
                        <Box gap={1}>
                            <Text dimColor={!is_grouping} color="greenBright">
                                {if cursor == SCOPES_HEADER { ">" } else { " " }}
                            </Text>
                            <Text
                                dimColor={!is_grouping}
                                bold={cursor == SCOPES_HEADER}
                                color={color_if(cursor == SCOPES_HEADER)}
                            >
                                "Grouped scopes"
                            </Text>
                        </Box>
                        <Box marginLeft={4}>
                            <Text dimColor={!is_grouping} color="gray">
                                "Scoped packages (@scope/*) listed here will be sub-grouped together"
                            </Text>
                        </Box>
                    </Box>

                    for (index, scope) in config.group_scopes.iter().enumerate() {
                        let is_focused = cursor == FIRST_SCOPE + index;
                        <Box key={scope} ref={ref_if(is_focused)} marginLeft={4} gap={1}>
                            <Text dimColor={!is_grouping} color="greenBright">{if is_focused { ">" } else { " " }}</Text>
                            <Text dimColor={!is_grouping} color={color_if(is_focused)}>{scope}</Text>
                            if is_focused { <Text dimColor={!is_grouping} color="gray">" d to remove"</Text> }
                        </Box>
                    }

                    if let Some(value) = &input_value {
                        <Box ref={focus_ref} marginLeft={4} gap={1}>
                            <Text color="greenBright">"+"</Text>
                            <Text color="cyan">{value} <Text color="gray">"|"</Text></Text>
                        </Box>
                    } else if cursor == SCOPES_HEADER {
                        <Box marginLeft={4}>
                            <Text color="gray">"press enter or a to add"</Text>
                        </Box>
                    }
                </Box>
            </Box>

            <Box marginTop={1} flexShrink={0}>
                <Text color="gray">
                    <Text color="white">"↑↓"</Text> " navigate  "
                    <Text color="white">"space"</Text> " toggle  "
                    <Text color="white">"a"</Text> " add  "
                    <Text color="white">"d"</Text> " remove  "
                    <Text color="white">"esc"</Text> " back"
                </Text>
            </Box>
        </Box>
    }
}
