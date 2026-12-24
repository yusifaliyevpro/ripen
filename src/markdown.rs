//! The part of Markdown and HTML that release notes use.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Plain,
    Bold,
    Italic,
    Strikethrough,
    Code,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Segment {
    pub text: String,
    pub style: Style,
    pub link: Option<String>,
}

impl Segment {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self { text: text.into(), style, link: None }
    }

    pub fn link(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self { text: text.into(), style: Style::Plain, link: Some(url.into()) }
    }
}

/// Remove tags such as `<samp>` and keep what is between them.
pub fn strip_html_tags(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, tag)) = rest.split_once('<') {
        result += before;
        let name = tag.strip_prefix('/').unwrap_or(tag);
        match tag.find('>').filter(|_| name.starts_with(|character: char| character.is_ascii_alphabetic())) {
            Some(end) => rest = &tag[end + 1..],
            None => {
                result.push('<');
                rest = tag;
            }
        }
    }
    result + rest
}

fn decode_percent(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        bytes.push(match (first, after) {
            (b'%', [_, _, after @ ..]) => {
                let code = text.get(text.len() - rest.len()..)?.get(..2)?;
                rest = after;
                u8::from_str_radix(code, 16).ok()?
            }
            (b'%', _) => return None,
            _ => *first,
        });
    }
    String::from_utf8(bytes).ok()
}

/// Shorten links to issues, commits and comparisons the way GitHub does.
pub fn pretty_url(url: &str) -> String {
    let shorten = |path: &str| -> Option<String> {
        let mut parts = path.splitn(4, '/');
        let (owner, repo, page, rest) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if owner.is_empty() || repo.is_empty() {
            return None;
        }
        let id = rest.split(['#', '?']).next()?;
        match page {
            "issues" | "pull" if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) => {
                Some(format!("#{id}"))
            }
            "commit" if (7..=40).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
                Some(id[..7].to_owned())
            }
            "compare" if !id.is_empty() => Some(decode_percent(id).unwrap_or_else(|| id.to_owned())),
            _ => None,
        }
    };
    url.match_indices("github.com/")
        .find_map(|(index, host)| shorten(&url[index + host.len()..]))
        .unwrap_or_else(|| url.to_owned())
}

/// The text between two markers at the start of `text`, and the rest. It isn't empty.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let content = text.strip_prefix(open)?;
    let first = content.chars().next()?.len_utf8();
    let end = first + content.get(first..)?.find(close)?;
    Some((&content[..end], &content[end + close.len()..]))
}

/// The content of the tag at the start of `text` if it is one of `names`, and the rest.
fn in_tag<'a>(text: &'a str, names: &[&str]) -> Option<(&'a str, &'a str)> {
    let content = names.iter().find_map(|name| text.strip_prefix('<')?.strip_prefix(name)?.strip_prefix('>'))?;
    let first = content.chars().next()?.len_utf8();
    let (end, length) = names
        .iter()
        .filter_map(|name| {
            let tag = format!("</{name}>");
            Some((first + content.get(first..)?.find(&tag)?, tag.len()))
        })
        .min()?;
    Some((&content[..end], &content[end + length..]))
}

fn is_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// The length of the characters at the start that match.
fn length_of(text: &str, matches: fn(char) -> bool) -> usize {
    text.len() - text.trim_start_matches(matches).len()
}

/// The formatted part at the start of `text`, and the rest. `before` is the character in front.
fn parse_segment<'a>(text: &'a str, before: Option<char>, repo_url: &str) -> Option<(Segment, &'a str)> {
    let styled = |style| move |(content, rest): (&'a str, &'a str)| (Segment::new(content, style), rest);
    match text.as_bytes()[0] {
        b'*' => between(text, "**", "**").map(styled(Style::Bold)).or_else(|| {
            between(text, "*", "*").filter(|(content, _)| !content.starts_with('*')).map(styled(Style::Italic))
        }),
        b'~' => {
            between(text, "~~", "~~").filter(|(content, _)| !content.contains('~')).map(styled(Style::Strikethrough))
        }
        b'`' => between(text, "`", "`").filter(|(content, _)| !content.starts_with('`')).map(styled(Style::Code)),
        b'[' => {
            let (label, rest) = text[1..].split_once(']')?;
            let (url, rest) = between(rest, "(", ")").filter(|(url, _)| !url.starts_with(')'))?;
            let label = strip_html_tags(label);
            let label = label.trim();
            Some((Segment::link(if label.is_empty() { pretty_url(url) } else { label.to_owned() }, url), rest))
        }
        b'<' => [
            (&["strong", "b"][..], Style::Bold),
            (&["em", "i"], Style::Italic),
            (&["del", "s"], Style::Strikethrough),
            (&["code", "samp", "kbd"], Style::Code),
        ]
        .into_iter()
        .find_map(|(names, style)| in_tag(text, names).map(styled(style))),
        b'#' => {
            let is_reference = !before.is_some_and(|before| is_word(before) || matches!(before, '/' | '&' | '#'));
            let length = length_of(&text[1..], |character| character.is_ascii_digit());
            let (reference, rest) = text.split_at(1 + length);
            (is_reference && length > 0).then(|| {
                let segment = if repo_url.is_empty() {
                    Segment::new(reference, Style::Code)
                } else {
                    Segment::link(reference, format!("{repo_url}/issues/{}", &reference[1..]))
                };
                (segment, rest)
            })
        }
        b'@' if !before.is_some_and(is_word) && text[1..].starts_with(|next: char| next.is_ascii_alphanumeric()) => {
            let length = length_of(&text[1..], |character| character.is_ascii_alphanumeric() || character == '-');
            let (mention, rest) = text.split_at(1 + length);
            Some((Segment::link(mention, format!("https://github.com/{}", &mention[1..])), rest))
        }
        b'h' => {
            let scheme = ["https://", "http://"].into_iter().find(|scheme| text.starts_with(scheme))?;
            let is_part = |character: char| !character.is_whitespace() && !matches!(character, ')' | '>' | ']');
            let length = length_of(&text[scheme.len()..], is_part);
            let (url, rest) = text.split_at(scheme.len() + length);
            (length > 0).then(|| (Segment::link(pretty_url(url), url), rest))
        }
        _ => None,
    }
}

/// Split a line into parts with different styles. References to issues are linked if `repo_url` isn't
/// empty.
pub fn parse_inline(line: &str, repo_url: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let (mut plain_start, mut position) = (0, 0);
    while let Some(character) = line[position..].chars().next() {
        let before = line[..position].chars().next_back();
        if let Some((segment, rest)) = parse_segment(&line[position..], before, repo_url) {
            if plain_start < position {
                segments.push(Segment::new(&line[plain_start..position], Style::Plain));
            }
            segments.push(segment);
            position = line.len() - rest.len();
            plain_start = position;
        } else {
            position += character.len_utf8();
        }
    }
    if plain_start < line.len() {
        segments.push(Segment::new(&line[plain_start..], Style::Plain));
    }
    segments
}

/// Replace every `start...;` that `decode` knows.
fn replace_entities(text: &str, start: &str, decode: impl Fn(&str) -> Option<String>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(start) {
        let (before, entity) = rest.split_at(index);
        result += before;
        let decoded = entity[start.len()..].split_once(';').and_then(|(name, after)| Some((decode(name)?, after)));
        match decoded {
            Some((decoded, after)) => {
                result += &decoded;
                rest = after;
            }
            None => {
                result += start;
                rest = &entity[start.len()..];
            }
        }
    }
    result + rest
}

pub fn decode_entities(text: &str) -> String {
    let named = |name: &str| {
        let character = match name {
            "nbsp" => " ",
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "mdash" => "—",
            "ndash" => "–",
            "hellip" => "…",
            "laquo" => "«",
            "raquo" => "»",
            _ => return None,
        };
        Some(character.to_owned())
    };
    let numbered = |radix| {
        move |digits: &str| {
            let code =
                digits.chars().all(|digit| digit.is_digit(radix)).then(|| u32::from_str_radix(digits, radix).ok());
            code.flatten().and_then(char::from_u32).map(String::from)
        }
    };
    let text = replace_entities(text, "&", named);
    let text = replace_entities(&text, "&#", numbered(10));
    let text = replace_entities(&text, "&#x", numbered(16));
    replace_entities(&text, "&#X", numbered(16))
}

/// A line of a Markdown document.
#[derive(PartialEq, Debug)]
pub enum Block<'a> {
    Heading { level: usize, text: &'a str },
    Quote(&'a str),
    ListItem { indent: usize, text: &'a str },
    Rule,
    Empty,
    Paragraph(&'a str),
}

pub fn parse_block(line: &str) -> Block<'_> {
    /// What follows a marker, if there is a space between them.
    fn after_space(text: &str) -> Option<&str> {
        text.starts_with(char::is_whitespace).then(|| text.trim_start())
    }

    let level = length_of(line, |character| character == '#');
    if let Some(text) = after_space(&line[level..]).filter(|_| (1..=6).contains(&level)) {
        return Block::Heading { level, text };
    }
    if let Some(text) = line.strip_prefix("> ") {
        return Block::Quote(text);
    }
    let item = line.trim_start();
    let digits = length_of(item, |character| character.is_ascii_digit());
    let after_marker =
        item.strip_prefix(['-', '*', '+']).or_else(|| item[digits..].strip_prefix('.').filter(|_| digits > 0));
    if let Some(text) = after_marker.and_then(after_space) {
        return Block::ListItem { indent: line.chars().count() - item.chars().count(), text };
    }
    let trimmed = line.trim();
    if trimmed.len() >= 3 && trimmed.bytes().all(|byte| matches!(byte, b'-' | b'*' | b'_')) {
        return Block::Rule;
    }
    if trimmed.is_empty() { Block::Empty } else { Block::Paragraph(line) }
}
