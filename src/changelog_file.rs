//! Splits changelog files into sections, one per version.

#[derive(PartialEq, Debug)]
pub struct ChangelogSection {
    pub version: String,
    /// The heading without its `#`s, which GitHub makes the link from.
    pub heading: String,
    pub body: String,
}

/// The level and text of a heading.
fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    let text = &line[level..];
    ((1..=6).contains(&level) && text.starts_with(char::is_whitespace)).then(|| (level, text.trim()))
}

/// The version at the start of headings such as `[1.2.3] - date`, `v1.2.3 (date)` or
/// `[1.2.3](compare-url)`.
fn leading_version(heading: &str) -> Option<&str> {
    let version = heading.strip_prefix('[').unwrap_or(heading);
    let version = version.strip_prefix('v').unwrap_or(version);
    // What comes after `text` when it starts with at least one of some characters.
    let skip = |text: &'_ str, is_part: fn(char) -> bool| -> Option<usize> {
        let rest = text.trim_start_matches(is_part).len();
        (rest < text.len()).then_some(text.len() - rest)
    };
    let mut end = skip(version, |character| character.is_ascii_digit())?;
    for _ in 0..2 {
        let part = version[end..].strip_prefix('.')?;
        end += 1 + skip(part, |character| character.is_ascii_digit())?;
    }
    if let Some(suffix) = version[end..].strip_prefix('-') {
        let is_part = |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '.');
        end += skip(suffix, is_part).map_or(0, |length| 1 + length);
    }
    Some(&version[..end])
}

/// `[1.2.3]: https://...`, which shows nothing by itself.
fn is_link_definition(line: &str) -> bool {
    line.strip_prefix('[').and_then(|line| line.split_once("]:")).is_some_and(|(name, url)| {
        !name.is_empty() && !name.contains(']') && url.starts_with(char::is_whitespace) && !url.trim().is_empty()
    })
}

/// Split a file in one of the common formats, such as Keep a Changelog, changesets or
/// conventional-changelog.
pub fn parse_changelog_file(text: &str) -> Vec<ChangelogSection> {
    let mut sections = Vec::new();
    let mut current: Option<(usize, ChangelogSection)> = None;
    for line in text.lines() {
        let heading = parse_heading(line);
        let version = heading.filter(|(level, _)| *level <= 3).and_then(|(_, text)| leading_version(text));
        // Other headings of the same level, such as "Unreleased", end the section too.
        let ends_section =
            heading.is_some_and(|(level, _)| current.as_ref().is_some_and(|(current, _)| level <= *current));
        if version.is_some() || ends_section {
            sections.extend(current.take().map(|(_, section)| section));
        }
        if let (Some(version), Some((level, heading))) = (version, heading) {
            let section =
                ChangelogSection { version: version.to_owned(), heading: heading.to_owned(), body: String::new() };
            current = Some((level, section));
        } else if let Some((_, section)) = &mut current
            && !is_link_definition(line)
        {
            section.body += line;
            section.body.push('\n');
        }
    }
    sections.extend(current.map(|(_, section)| section));
    for section in &mut sections {
        section.body = section.body.trim().to_owned();
    }
    sections
}

/// The anchor that GitHub gives a heading.
pub fn github_slug(heading: &str) -> String {
    let mut text = String::new();
    let mut rest = heading;
    // Only the text of links counts.
    while let Some((before, link)) = rest.split_once('[') {
        text += before;
        match link.split_once("](").and_then(|(name, url)| Some((name, url.split_once(')')?.1))) {
            Some((name, after)) if !name.contains(']') => {
                text += name;
                rest = after;
            }
            _ => rest = link,
        }
    }
    text += rest;
    text.to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || character.is_whitespace() || matches!(character, '_' | '-'))
        .map(|character| if character.is_whitespace() { '-' } else { character })
        .collect()
}
