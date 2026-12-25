//! Turns packages into the rows of the list: sorted, grouped and filtered.

use std::cmp::{Ordering, Reverse};
use std::collections::HashSet;

use crate::types::{DependencyType, Frequency, OutdatedPackage};

/// Lines around the list: title (1), margin (1), hints (2, because they wrap in narrow terminals),
/// margin (1) and footer (1).
pub const CHROME_LINES: usize = 6;
/// Lines around each group: header (1), border (2), column names (1) and scroll position (1).
pub const GROUP_CHROME: usize = 5;

/// A line of the list. Packages are positions in the list of packages.
#[derive(Clone, PartialEq, Debug)]
pub enum Row {
    Header { label: &'static str, kind: DependencyType, packages: Vec<usize> },
    Scope { scope: String, key: ScopeKey, packages: Vec<usize> },
    Package { package: usize, scope: Option<ScopeKey> },
}

/// Identifies a group of a scope. The same scope can be in several sections.
pub type ScopeKey = (DependencyType, String);

pub struct RowOptions<'a> {
    pub group_by_scope: bool,
    pub group_scopes: &'a [String],
    pub groups_on_top: bool,
    pub frequency_sort: bool,
    pub frequency: &'a Frequency,
    pub separate_dev_deps: bool,
}

pub fn get_scope(name: &str) -> Option<&str> {
    let (scope, _) = name.split_once('/')?;
    (scope.len() > 1 && scope.starts_with('@')).then_some(scope)
}

/// Without the `@`, so that `@vercel/x` is among the other names with a V.
pub fn sortable_name(name: &str) -> &str {
    name.strip_prefix('@').unwrap_or(name)
}

/// The order of JavaScript's `localeCompare`: punctuation, digits, letters. Upper and lower case only
/// matter between names that are otherwise equal.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    const PUNCTUATION: &[u8] = b"_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    /// Positions in the order, for ASCII characters.
    const RANKS: [u8; 128] = {
        let mut ranks = [0; 128];
        let mut character = 0;
        while character < 128 {
            ranks[character] = PUNCTUATION.len() as u8 + (character as u8).to_ascii_lowercase();
            character += 1;
        }
        let mut position = 0;
        while position < PUNCTUATION.len() {
            ranks[PUNCTUATION[position] as usize] = position as u8;
            position += 1;
        }
        ranks
    };
    let rank = |character: char| match RANKS.get(character as usize) {
        Some(rank) => u32::from(*rank),
        None => PUNCTUATION.len() as u32 + u32::from(character),
    };
    a.chars().map(rank).cmp(b.chars().map(rank)).then_with(|| {
        let case = |name: &str| name.chars().map(|character| character.is_ascii_uppercase()).collect::<Vec<_>>();
        case(a).cmp(&case(b))
    })
}

/// A package, or a group of packages with the same scope.
struct Entry<'a> {
    name: &'a str,
    packages: Vec<usize>,
    is_group: bool,
}

pub fn build_rows(packages: &[OutdatedPackage], options: &RowOptions<'_>) -> Vec<Row> {
    let section_of = |package: &OutdatedPackage| match package.kind {
        DependencyType::DevDependencies if !options.separate_dev_deps => DependencyType::Dependencies,
        kind => kind,
    };
    let mut rows = Vec::new();
    for (kind, label) in [
        (DependencyType::Dependencies, if options.separate_dev_deps { "Dependencies" } else { "All Dependencies" }),
        (DependencyType::DevDependencies, "Dev Dependencies"),
        (DependencyType::Global, "Global Packages"),
    ] {
        let section: Vec<usize> = (0..packages.len()).filter(|index| section_of(&packages[*index]) == kind).collect();
        if section.is_empty() {
            continue;
        }
        let entries = build_entries(packages, &section, options);
        rows.push(Row::Header { label, kind, packages: section });
        for Entry { name, packages, is_group } in entries {
            let key = is_group.then(|| (kind, name.to_owned()));
            if let Some(key) = &key {
                rows.push(Row::Scope { scope: name.to_owned(), key: key.clone(), packages: packages.clone() });
            }
            rows.extend(packages.into_iter().map(|package| Row::Package { package, scope: key.clone() }));
        }
    }
    rows
}

/// What a section consists of, in order.
fn build_entries<'a>(packages: &'a [OutdatedPackage], section: &[usize], options: &RowOptions<'_>) -> Vec<Entry<'a>> {
    let mut entries: Vec<Entry<'a>> = Vec::new();
    for &index in section {
        let name = packages[index].name.as_str();
        let scope = get_scope(name)
            .filter(|scope| options.group_by_scope && options.group_scopes.iter().any(|grouped| grouped == scope));
        let group = scope.and_then(|scope| entries.iter_mut().find(|entry| entry.is_group && entry.name == scope));
        match (group, scope) {
            (Some(group), _) => group.packages.push(index),
            (None, scope) => {
                entries.push(Entry { name: scope.unwrap_or(name), packages: vec![index], is_group: scope.is_some() })
            }
        }
    }

    // Packages that are updated more come first, if that is wanted.
    let frequency = |index: usize| match options.frequency_sort {
        true => options.frequency.get(&packages[index].name).copied().unwrap_or(0),
        false => 0,
    };
    let compare = |a: (u64, &str), b: (u64, &str)| {
        b.0.cmp(&a.0).then_with(|| compare_names(sortable_name(a.1), sortable_name(b.1)))
    };
    for entry in &mut entries {
        // One package isn't a group.
        if let [index] = entry.packages[..] {
            entry.name = &packages[index].name;
            entry.is_group = false;
        } else if options.frequency_sort || !options.groups_on_top {
            entry
                .packages
                .sort_by(|a, b| compare((frequency(*a), &packages[*a].name), (frequency(*b), &packages[*b].name)));
        }
    }
    let highest = |entry: &Entry<'_>| entry.packages.iter().map(|index| frequency(*index)).max().unwrap_or(0);
    entries.sort_by(|a, b| {
        let groups_first =
            Reverse(a.is_group && options.groups_on_top).cmp(&Reverse(b.is_group && options.groups_on_top));
        groups_first.then_with(|| compare((highest(a), a.name), (highest(b), b.name)))
    });
    entries
}

/// Leave out the packages of collapsed scopes.
pub fn filter_collapsed(rows: Vec<Row>, collapsed: &HashSet<ScopeKey>) -> Vec<Row> {
    let is_visible = |row: &Row| !matches!(row, Row::Package { scope: Some(key), .. } if collapsed.contains(key));
    rows.into_iter().filter(is_visible).collect()
}

/// A section of the list with its own box.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub label: &'static str,
    pub kind: DependencyType,
    pub packages: Vec<usize>,
    /// Position of the header among all visible rows. The items follow it.
    pub start: usize,
    pub items: Vec<Row>,
}

impl Group {
    /// The position of a visible row among the items.
    pub fn position(&self, row: usize) -> Option<usize> {
        row.checked_sub(self.start + 1).filter(|position| *position < self.items.len())
    }
}

pub fn build_groups(rows: &[Row]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        match (row, groups.last_mut()) {
            (Row::Header { label, kind, packages }, _) => {
                groups.push(Group { label, kind: *kind, packages: packages.clone(), start: index, items: Vec::new() })
            }
            (row, Some(group)) => group.items.push(row.clone()),
            (_, None) => {}
        }
    }
    groups
}

/// The checkbox of several packages, and its color.
pub fn group_checkbox<'a>(packages: impl IntoIterator<Item = &'a OutdatedPackage>) -> (&'static str, &'static str) {
    let (mut all, mut any) = (true, false);
    for package in packages {
        all &= package.selected;
        any |= package.selected;
    }
    match (any, all) {
        (false, _) => ("□", "gray"),
        (true, true) => ("■", "greenBright"),
        (true, false) => ("◧", "yellow"),
    }
}

/// How many items of each group fit on the screen. The app has a padding of one line on both ends.
pub fn max_per_group(terminal_rows: usize, groups: usize) -> usize {
    let available = terminal_rows.saturating_sub(2 + CHROME_LINES + groups * GROUP_CHROME);
    available.checked_div(groups).map_or(3, |rows| rows.max(1))
}
