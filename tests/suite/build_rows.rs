use std::collections::HashSet;

use ripen::build_rows::{
    CHROME_LINES, GROUP_CHROME, Row, RowOptions, build_groups, build_rows, compare_names, filter_collapsed, get_scope,
    group_checkbox, max_per_group, sortable_name,
};
use ripen::types::DependencyType::{Dependencies, DevDependencies, Global};
use ripen::types::{Frequency, OutdatedPackage};

use crate::support::{package, package_of};

/// Rows as text: `# header`, `@scope`, and packages indented by their level.
fn describe(packages: &[OutdatedPackage], rows: &[Row]) -> Vec<String> {
    let describe = |row: &Row| match row {
        Row::Header { label, .. } => format!("# {label}"),
        Row::Scope { scope, .. } => scope.clone(),
        Row::Package { package, scope } => {
            format!("{}{}", if scope.is_some() { "  " } else { "" }, packages[*package].name)
        }
    };
    rows.iter().map(describe).collect()
}

fn rows(packages: &[OutdatedPackage], change: impl FnOnce(&mut RowOptions<'_>)) -> Vec<String> {
    let scopes = ["@heroui".to_owned(), "@b".to_owned()];
    let frequency =
        Frequency::from([("common".to_owned(), 10), ("rare".to_owned(), 1), ("@heroui/theme".to_owned(), 5)]);
    let mut options = RowOptions {
        group_by_scope: false,
        group_scopes: &scopes,
        groups_on_top: false,
        frequency_sort: false,
        frequency: &frequency,
        separate_dev_deps: true,
    };
    change(&mut options);
    describe(packages, &build_rows(packages, &options))
}

#[test]
fn extracts_the_scope_from_a_scoped_name() {
    assert_eq!(get_scope("@heroui/react"), Some("@heroui"));
    assert_eq!(get_scope("react"), None);
}

#[test]
fn strips_a_leading_at_so_scoped_names_sort_by_the_scope_letter() {
    assert_eq!(sortable_name("@vercel/og"), "vercel/og");
    assert_eq!(sortable_name("react"), "react");
}

#[test]
fn emits_a_header_per_type_followed_by_its_packages_alphabetically() {
    let packages = [package("zod"), package("axios"), package_of(DevDependencies, "vitest")];
    assert_eq!(rows(&packages, |_| {}), ["# Dependencies", "axios", "zod", "# Dev Dependencies", "vitest"]);
}

#[test]
fn orders_sections_dependencies_dev_dependencies_global() {
    let packages = [package_of(Global, "g"), package_of(DevDependencies, "d"), package_of(Dependencies, "a")];
    let expected = ["# Dependencies", "a", "# Dev Dependencies", "d", "# Global Packages", "g"];
    assert_eq!(rows(&packages, |_| {}), expected);
}

#[test]
fn merges_dev_dependencies_into_all_dependencies_when_they_are_not_separated() {
    let packages = [package("react"), package_of(DevDependencies, "vitest")];
    let rows = rows(&packages, |options| options.separate_dev_deps = false);
    assert_eq!(rows, ["# All Dependencies", "react", "vitest"]);
}

#[test]
fn groups_a_scope_with_two_or_more_members_under_a_scope_header() {
    let packages = [package("@heroui/theme"), package("@heroui/react"), package("axios"), package("zod")];
    let rows = rows(&packages, |options| options.group_by_scope = true);
    assert_eq!(rows, ["# Dependencies", "axios", "@heroui", "  @heroui/react", "  @heroui/theme", "zod"]);
}

#[test]
fn does_not_group_a_scope_with_a_single_member() {
    let packages = [package("@heroui/react"), package("axios")];
    let rows = rows(&packages, |options| options.group_by_scope = true);
    assert_eq!(rows, ["# Dependencies", "axios", "@heroui/react"]);
}

#[test]
fn shows_groups_on_top() {
    let packages = ["axios", "@heroui/a", "@b/a", "@heroui/b", "@b/b"].map(package);
    let rows = rows(&packages, |options| {
        options.group_by_scope = true;
        options.groups_on_top = true;
    });
    let expected = ["# Dependencies", "@b", "  @b/a", "  @b/b", "@heroui", "  @heroui/a", "  @heroui/b", "axios"];
    assert_eq!(rows, expected);
}

#[test]
fn sorts_by_frequency_when_that_is_on() {
    let packages = [package("rare"), package("common")];
    assert_eq!(rows(&packages, |options| options.frequency_sort = true), ["# Dependencies", "common", "rare"]);
}

#[test]
fn places_a_group_by_its_most_frequent_member() {
    let packages = ["never", "rare", "@heroui/react", "@heroui/theme", "common"].map(package);
    let rows = rows(&packages, |options| {
        options.group_by_scope = true;
        options.frequency_sort = true;
    });
    let expected = ["# Dependencies", "common", "@heroui", "  @heroui/theme", "  @heroui/react", "rare", "never"];
    assert_eq!(rows, expected);
}

/// The file has the order of `names.toSorted((a, b) => a.localeCompare(b))` in Node.js.
#[test]
fn sorts_names_like_javascript() {
    let recorded: Vec<&str> = include_str!("../fixtures/sorted-names.txt").lines().collect();
    let mut names = recorded.clone();
    names.reverse();
    names.sort_by(|a, b| compare_names(a, b));
    assert_eq!(names, recorded);
}

#[test]
fn sorts_punctuation_before_digits_before_letters() {
    let order = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0129abyzé日";
    let mut characters: Vec<String> = order.chars().rev().map(String::from).collect();
    characters.sort_by(|a, b| compare_names(a, b));
    assert_eq!(characters.concat(), order);
    assert!(compare_names("a", "B").is_lt() && compare_names("B", "c").is_lt());
    assert!(compare_names("react", "React").is_lt(), "only the case is different");
}

#[test]
fn hides_package_rows_whose_scope_is_collapsed() {
    let packages = [package("@heroui/react"), package("@heroui/theme"), package("axios")];
    let scopes = ["@heroui".to_owned()];
    let options = RowOptions {
        group_by_scope: true,
        group_scopes: &scopes,
        groups_on_top: false,
        frequency_sort: false,
        frequency: &Frequency::new(),
        separate_dev_deps: true,
    };
    let rows = build_rows(&packages, &options);
    let collapsed = HashSet::from([(Dependencies, "@heroui".to_owned())]);
    let visible = filter_collapsed(rows, &collapsed);
    assert_eq!(describe(&packages, &visible), ["# Dependencies", "axios", "@heroui"]);
}

#[test]
fn collects_rows_under_their_preceding_header() {
    let packages = [package("react"), package_of(DevDependencies, "vitest")];
    let options = RowOptions {
        group_by_scope: false,
        group_scopes: &[],
        groups_on_top: false,
        frequency_sort: false,
        frequency: &Frequency::new(),
        separate_dev_deps: true,
    };
    let groups = build_groups(&build_rows(&packages, &options));
    let summary: Vec<_> = groups.iter().map(|group| (group.kind, group.start, group.items.len())).collect();
    assert_eq!(summary, [(Dependencies, 0, 1), (DevDependencies, 2, 1)]);
    assert_eq!((groups[1].position(2), groups[1].position(3), groups[1].position(4)), (None, Some(0), None));
}

#[test]
fn the_checkbox_shows_how_many_are_selected() {
    let selected = OutdatedPackage { selected: true, ..package("a") };
    let other = package("b");
    assert_eq!(group_checkbox([&other, &other]), ("□", "gray"));
    assert_eq!(group_checkbox([&selected, &selected]), ("■", "greenBright"));
    assert_eq!(group_checkbox([&selected, &other]), ("◧", "yellow"));
}

#[test]
fn always_shows_at_least_one_row_per_group_even_on_a_tiny_terminal() {
    assert_eq!(max_per_group(10, 3), 1);
}

#[test]
fn grows_with_available_terminal_height() {
    assert!(max_per_group(80, 1) > max_per_group(40, 1));
}

#[test]
fn never_provisions_more_rows_than_fit() {
    for rows in [20, 24, 30, 40] {
        for groups in [1, 2] {
            let chrome = CHROME_LINES + groups * GROUP_CHROME;
            let items = max_per_group(rows, groups);
            assert!(items >= 1);
            // With less space than one row per group, something has to give.
            assert!(rows - 2 < chrome + groups || chrome + groups * items <= rows - 2);
        }
    }
}
