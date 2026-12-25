use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::time::SystemTime;

use ink_tui::prelude::*;

use crate::build_rows::{
    Group, Row, RowOptions, ScopeKey, build_groups, build_rows, filter_collapsed, group_checkbox, max_per_group,
};
use crate::types::{DependencyType, Frequency, OutdatedPackage, PackageManager, RipenConfig};
use crate::utils::{format_age, is_from_today};
use crate::versions::major;

type SharedPackages = Shared<Vec<OutdatedPackage>>;

/// One of the packages. Rows only change with their own package, and not with the others.
#[derive(Clone)]
struct InList {
    packages: SharedPackages,
    index: usize,
}

impl Deref for InList {
    type Target = OutdatedPackage;

    fn deref(&self) -> &OutdatedPackage {
        &self.packages[self.index]
    }
}

impl PartialEq for InList {
    fn eq(&self, other: &Self) -> bool {
        (self.index == other.index && self.packages == other.packages) || **self == **other
    }
}

/// What is shown, apart from the scrolling. Only changes with the packages, settings and collapsed
/// scopes, and not while moving through the list.
struct Sections {
    collapsed: HashSet<ScopeKey>,
    visible: Vec<Row>,
    groups: Vec<Group>,
}

impl Sections {
    /// Scopes start collapsed. Until something is expanded or collapsed, that is all there is to know.
    fn new(rows: Vec<Row>, collapsed: Option<&HashSet<ScopeKey>>) -> Self {
        let collapsed = collapsed.cloned().unwrap_or_else(|| {
            let scope = |row: &Row| if let Row::Scope { key, .. } = row { Some(key.clone()) } else { None };
            rows.iter().filter_map(scope).collect()
        });
        let visible = filter_collapsed(rows, &collapsed);
        let groups = build_groups(&visible);
        Self { collapsed, visible, groups }
    }
}

fn type_color(kind: DependencyType) -> &'static str {
    match kind {
        DependencyType::Dependencies => "cyan",
        DependencyType::DevDependencies => "magenta",
        DependencyType::Global => "yellow",
    }
}

fn manager_color(manager: PackageManager) -> &'static str {
    match manager {
        PackageManager::Npm => "red",
        PackageManager::Pnpm => "yellow",
        PackageManager::Yarn => "blue",
        PackageManager::Bun => "white",
    }
}

#[component]
pub fn PackageList(
    packages: SharedPackages,
    config: RipenConfig,
    frequency: Shared<Frequency>,
    show_all: bool,
    #[prop(default = true)] is_active: bool,
    on_toggle: Callback<fn(usize)>,
    on_toggle_many: Callback<fn(Vec<usize>)>,
    on_select_version: Callback<fn(usize)>,
    on_view_changelog: Callback<fn(usize)>,
    on_confirm: Callback,
    on_open_settings: Option<Callback>,
) -> Element {
    let (focused, set_focused) = use_state(|| 0);
    let (changed_scopes, set_changed_scopes) = use_state(|| None::<Shared<HashSet<ScopeKey>>>);
    let (offsets, set_offsets) = use_state(HashMap::<DependencyType, usize>::new);

    let (source, options) = (packages.clone(), config.clone());
    let frequencies = frequency.clone();
    let changes = changed_scopes.clone();
    let sections = use_memo(
        move || {
            let options = RowOptions {
                group_by_scope: options.group_by_scope,
                group_scopes: &options.group_scopes,
                groups_on_top: options.groups_on_top,
                frequency_sort: options.frequency_sort,
                frequency: &frequencies,
                separate_dev_deps: options.separate_dev_deps,
            };
            Shared::new(Sections::new(build_rows(&source, &options), changes.as_deref()))
        },
        (packages.clone(), config, frequency, changed_scopes),
    );
    let Sections { visible, groups, .. } = &*sections;
    let terminal_rows = use_window_size().rows;
    let max_visible = max_per_group(terminal_rows, groups.len());

    // Scroll only when the focused row would be out of view.
    let mut next_offsets = offsets.clone();
    for group in groups {
        if let Some(position) = group.position(focused) {
            let offset = next_offsets.entry(group.kind).or_default();
            *offset = (*offset).min(position).max((position + 1).saturating_sub(max_visible));
        }
    }
    if next_offsets != offsets {
        set_offsets.set(next_offsets.clone());
    }
    // Fewer rows are left after collapsing something.
    let last_row = visible.len().saturating_sub(1);
    if focused > last_row {
        set_focused.set(last_row);
    }

    let headers: Vec<usize> = groups.iter().map(|group| group.start).collect();
    let current = sections.clone();
    use_input_with(
        move |input, key| {
            if key.up_arrow {
                set_focused.set(focused.saturating_sub(1));
            }
            if key.down_arrow {
                set_focused.set((focused + 1).min(last_row));
            }
            if key.page_up {
                set_focused.set(focused.saturating_sub(max_visible));
            }
            if key.page_down {
                set_focused.set((focused + max_visible).min(last_row));
            }
            if key.tab {
                let next = headers.iter().find(|header| **header > focused).or(headers.first());
                return set_focused.set(next.copied().unwrap_or(0));
            }

            let Some(row) = current.visible.get(focused) else { return };
            if let Row::Scope { key: scope, .. } = row
                && (if current.collapsed.contains(scope) { key.right_arrow } else { key.left_arrow })
            {
                let mut collapsed = current.collapsed.clone();
                if !collapsed.remove(scope) {
                    collapsed.insert(scope.clone());
                }
                return set_changed_scopes.set(Some(Shared::new(collapsed)));
            }

            match (input, row) {
                (" ", Row::Header { packages, .. } | Row::Scope { packages, .. }) => {
                    on_toggle_many.call(packages.clone())
                }
                (" ", Row::Package { package, .. }) => on_toggle.call(*package),
                ("v", Row::Package { package, .. }) if !key.ctrl => on_select_version.call(*package),
                ("c", Row::Package { package, .. }) if !key.ctrl => on_view_changelog.call(*package),
                ("s", _) if !key.ctrl => {
                    if let Some(on_open_settings) = on_open_settings {
                        on_open_settings.call();
                    }
                }
                _ => {}
            }
            if key.return_ {
                on_confirm.call();
            }
        },
        InputOptions { is_active },
    );

    let selected_count = packages.iter().filter(|package| package.selected).count();
    let outdated_count = packages.iter().filter(|package| package.current != package.latest).count();

    jsx! {
        // As high as the terminal without the app's padding, so that the footer stays at the bottom.
        <Box flexDirection="column" minHeight={terminal_rows.saturating_sub(2).max(1)}>
            <Box marginBottom={1} flexDirection="column">
                <Text bold color="greenBright">" ripen " <Text color="gray">"- interactive dependency updater"</Text></Text>
                <Box marginTop={1}>
                    <Text color="gray">
                        <Text color="white">"↑↓/PgDn/PgUp"</Text> " navigate  "
                        <Text color="white">"space"</Text> " select  "
                        <Text color="white">"tab"</Text> " groups  "
                        <Text color="white">"←→"</Text> " collapse  "
                        <Text color="white">"v"</Text> " version  "
                        <Text color="white">"c"</Text> " changelog  "
                        <Text color="white">"s"</Text> " settings  "
                        <Text color="white">"enter"</Text> " copy & exit"
                    </Text>
                </Box>
            </Box>

            for (index, group) in groups.iter().enumerate() {
                <PackageGroup
                    key={group.label}
                    scrollOffset={next_offsets.get(&group.kind).copied().unwrap_or(0)}
                    sections={sections}
                    index={index}
                    packages={packages}
                    focused={focused}
                    maxVisible={max_visible}
                />
            }

            <Box flexGrow={1} />

            <Box flexDirection="column">
                <Box gap={2}>
                    <Text>
                        <Text color="greenBright" bold>{selected_count}</Text>
                        <Text color="gray">" selected"</Text>
                        "  "
                        if show_all {
                            <Text color="gray">
                                {packages.len()} " packages  "
                                <Text color={if outdated_count > 0 { "yellow" } else { "green" }}>
                                    {outdated_count} " outdated"
                                </Text>
                            </Text>
                        } else {
                            <Text color="gray">{packages.len()} " outdated"</Text>
                        }
                    </Text>
                    if selected_count > 0 { <Text color="greenBright">" Press enter to copy command →"</Text> }
                </Box>
            </Box>
        </Box>
    }
}

#[component]
fn PackageGroup(
    sections: Shared<Sections>,
    index: usize,
    packages: SharedPackages,
    focused: usize,
    scroll_offset: usize,
    max_visible: usize,
) -> Element {
    let Sections { collapsed, groups, .. } = &*sections;
    let group = &groups[index];
    let own_packages = || group.packages.iter().map(|index| &packages[*index]);
    let (symbol, symbol_color) = group_checkbox(own_packages());
    let shows_manager = own_packages().any(|package| package.manager.is_some());
    let is_header_focused = focused == group.start;
    let color = type_color(group.kind);
    let count = group.items.len();
    let needs_scroll = count > max_visible;
    let end = (scroll_offset + max_visible).min(count);
    let (now, _) = use_state(SystemTime::now);

    let column = |name: &'static str, width: usize| {
        jsx! {
            <Box width={width}>
                <Text color="gray">{name}</Text>
            </Box>
        }
    };
    let mut scroll_position = Vec::new();
    if scroll_offset > 0 {
        scroll_position.push(format!("↑ {scroll_offset} above"));
    }
    if end < count {
        scroll_position.push(format!("↓ {} below", count - end));
    }

    jsx! {
        <Box flexDirection="column">
            <Box gap={1}>
                <Text color="greenBright">{if is_header_focused { "❯" } else { " " }}</Text>
                <Text color={symbol_color}>{symbol}</Text>
                <Text bold={is_header_focused} color={color}>{group.label}</Text>
                <Text color="gray">"(" {group.packages.len()} ")"</Text>
                if let Some(position) = group.position(focused).filter(|_| needs_scroll) {
                    <Text color="gray">{position + 1} "/" {count}</Text>
                }
            </Box>

            <Box
                flexDirection="column"
                borderStyle="round"
                borderColor={if is_header_focused { color } else { "gray" }}
                paddingX={1}
            >
                <Box gap={2}>
                    <Text color="gray">"  "</Text>
                    {column("package", 28)}
                    if shows_manager { {column("manager", 7)} }
                    {column("current", 14)}
                    {column("target", 14)}
                    {column("latest", 14)}
                    {column("age", 5)}
                </Box>

                for (index, row) in group.items.iter().enumerate().take(end).skip(scroll_offset) {
                    let is_focused = focused == group.start + 1 + index;
                    match row {
                        Row::Header { .. } => {}
                        Row::Scope { scope, key, packages: members } => {
                            let (symbol, symbol_color) = group_checkbox(members.iter().map(|index| &packages[*index]));
                            <Box key={scope} gap={2}>
                                <Text color="greenBright">{if is_focused { "❯" } else { " " }}</Text>
                                <Text color="gray">{if collapsed.contains(key) { "▶" } else { "▼" }}</Text>
                                <Text color={symbol_color}>{symbol}</Text>
                                <Text bold={is_focused} color={if is_focused { "whiteBright" } else { "white" }}>
                                    {scope} " (" {members.len()} ")"
                                </Text>
                            </Box>
                        }
                        Row::Package { package, scope } => {
                            <PackageRow
                                key={package}
                                package={InList { packages: packages.clone(), index: *package }}
                                isFocused={is_focused}
                                isIndented={scope.is_some()}
                                showsManager={shows_manager}
                                now={now}
                            />
                        }
                    }
                }

                // Always one line while there is more than fits, so that the height stays the same.
                if needs_scroll { <Text color="gray">"  " {scroll_position.join("   ")}</Text> }
            </Box>
        </Box>
    }
}

/// Moving through the list only changes two rows, and selecting a package one. The others are skipped.
#[component(memo)]
fn PackageRow(package: InList, is_focused: bool, is_indented: bool, shows_manager: bool, now: SystemTime) -> Element {
    let package: &OutdatedPackage = &package;
    let is_up_to_date = package.current == package.latest;
    let is_major = !is_up_to_date && major(&package.latest).unwrap_or(0) > major(&package.current).unwrap_or(0);
    let name_width = if is_indented { 24 } else { 26 };
    let name = if package.name.chars().count() > name_width {
        package.name.chars().take(name_width - 2).chain(['…']).collect()
    } else {
        package.name.clone()
    };
    // The age of what would be installed.
    let published_at =
        package.target_published_at.as_ref().or(package.latest_published_at.as_ref()).filter(|date| !date.is_empty());

    jsx! {
        <Box gap={2}>
            <Text color="greenBright">{if is_focused { "❯" } else { " " }}</Text>
            if is_indented { <Text>" "</Text> }
            <Text color={if package.selected { "greenBright" } else { "gray" }}>
                {if package.selected { "◉" } else { "○" }}
            </Text>
            <Box width={name_width}>
                <Text bold={is_focused} color={if is_focused { "whiteBright" } else { "white" }}>{name}</Text>
            </Box>
            if shows_manager {
                <Box width={7}>
                    <Text color={package.manager.map_or("gray", manager_color)}>{package.manager.map(PackageManager::name)}</Text>
                </Box>
            }
            <Box width={14}>
                <Text color={if is_up_to_date { "green" } else { "red" }}>{&package.current}</Text>
            </Box>
            <Box width={14}>
                <Text color="greenBright">{package.target()}</Text>
            </Box>
            <Box width={14}>
                <Text color="gray">{&package.latest}</Text>
            </Box>
            <Box width={5}>
                if let Some(date) = published_at {
                    <Text color={if is_from_today(date, now) { "yellow" } else { "gray" }}>{format_age(date, now)}</Text>
                } else {
                    <Text color="gray">" "</Text>
                }
            </Box>
            <Box width={9}>
                if is_major { <Text color="yellow">"⚠ major"</Text> } else { <Text>" "</Text> }
            </Box>
        </Box>
    }
}
