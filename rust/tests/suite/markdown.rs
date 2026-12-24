use ripen::markdown::Style::{Bold, Code, Italic, Plain, Strikethrough};
use ripen::markdown::{Block, Segment, decode_entities, parse_block, parse_inline, pretty_url, strip_html_tags};

const REPO: &str = "https://github.com/o/r";

fn plain(text: &str) -> Segment {
    Segment::new(text, Plain)
}

#[test]
fn shortens_github_urls() {
    for (url, short) in [
        ("https://github.com/owner/repo/issues/123", "#123"),
        ("https://github.com/owner/repo/pull/42", "#42"),
        ("https://github.com/owner/repo/commit/abcdef1234567890", "abcdef1"),
        ("https://github.com/owner/repo/issues/7#issuecomment-1", "#7"),
        ("https://github.com/vadimdemedes/ink/compare/v7.1.0...v7.1.1", "v7.1.0...v7.1.1"),
        ("https://github.com/o/r/compare/a%2Fb...c", "a/b...c"),
        ("https://example.com/foo", "https://example.com/foo"),
        ("https://github.com/owner/repo/issues/12/x", "https://github.com/owner/repo/issues/12/x"),
    ] {
        assert_eq!(pretty_url(url), short);
    }
}

#[test]
fn removes_tags_but_keeps_inner_text() {
    assert_eq!(strip_html_tags("<samp>npm i</samp>"), "npm i");
    assert_eq!(strip_html_tags("a <b>bold</b> word"), "a bold word");
    assert_eq!(strip_html_tags("no tags, 1 < 2"), "no tags, 1 < 2");
}

#[test]
fn decodes_entities() {
    assert_eq!(decode_entities("a &amp; b &lt; c &gt; d"), "a & b < c > d");
    assert_eq!(decode_entities("&mdash;"), "—");
    assert_eq!(decode_entities("&#65;&#66;"), "AB");
    assert_eq!(decode_entities("&#x41;&#x42;"), "AB");
    assert_eq!(decode_entities("&unknownentity; & &; &#;"), "&unknownentity; & &; &#;");
}

#[test]
fn returns_a_single_plain_segment_for_unformatted_text() {
    assert_eq!(parse_inline("just text", ""), [plain("just text")]);
    assert_eq!(parse_inline("", ""), []);
}

#[test]
fn parses_styles() {
    for (text, content, style) in [
        ("**b**", "b", Bold),
        ("*i*", "i", Italic),
        ("~~s~~", "s", Strikethrough),
        ("`c`", "c", Code),
        ("<b>x</b>", "x", Bold),
        ("<code>y</code>", "y", Code),
    ] {
        assert_eq!(parse_inline(text, ""), [Segment::new(content, style)]);
    }
    assert_eq!(parse_inline("a **b** c", ""), [plain("a "), Segment::new("b", Bold), plain(" c")]);
}

#[test]
fn parses_links() {
    assert_eq!(parse_inline("[docs](https://example.com)", ""), [Segment::link("docs", "https://example.com")]);
    for (url, short) in
        [("https://github.com/o/r/pull/9", "#9"), ("https://github.com/o/r/compare/v7.1.0...v7.1.1", "v7.1.0...v7.1.1")]
    {
        assert_eq!(parse_inline(url, ""), [Segment::link(short, url)]);
    }
}

#[test]
fn links_issues_when_the_repository_is_known() {
    let link = Segment::link("#12", "https://github.com/o/r/issues/12");
    assert_eq!(parse_inline("see #12", REPO), [plain("see "), link]);
    assert_eq!(parse_inline("see #12", ""), [plain("see "), Segment::new("#12", Code)]);
}

#[test]
fn links_a_mention_to_a_github_profile() {
    let link = Segment::link("@octocat", "https://github.com/octocat");
    assert_eq!(parse_inline("thanks @octocat", ""), [plain("thanks "), link]);
    assert_eq!(parse_inline("mail@octocat", ""), [plain("mail@octocat")]);
}

#[test]
fn leaves_a_bare_commit_sha_as_plain_text() {
    let link = Segment::link("#974", "https://github.com/o/r/issues/974");
    assert_eq!(parse_inline("fix thing (#974)  e51dfdd", REPO), [plain("fix thing ("), link, plain(")  e51dfdd")]);
}

#[test]
fn recognizes_kinds_of_lines() {
    for (line, block) in [
        ("## Title", Block::Heading { level: 2, text: "Title" }),
        ("####### seven", Block::Paragraph("####### seven")),
        ("> quote", Block::Quote("quote")),
        ("  - item", Block::ListItem { indent: 2, text: "item" }),
        ("12. item", Block::ListItem { indent: 0, text: "item" }),
        ("-item", Block::Paragraph("-item")),
        ("---", Block::Rule),
        ("  ", Block::Empty),
        ("text", Block::Paragraph("text")),
    ] {
        assert_eq!(parse_block(line), block);
    }
}

/// What the TypeScript version makes of the same lines. Every line of the file is a JSON array of
/// the line and its parts.
#[test]
fn parses_like_the_typescript_version() {
    let recorded = include_str!("../fixtures/inline-markdown.jsonl");
    for case in recorded.lines() {
        let (line, expected): (String, Vec<(String, String, Option<String>)>) = serde_json::from_str(case).unwrap();
        let actual: Vec<_> = parse_inline(&decode_entities(&line), REPO)
            .into_iter()
            .map(|segment| (segment.text, format!("{:?}", segment.style).to_lowercase(), segment.link))
            .collect();
        assert_eq!(actual, expected, "{line:?}");
    }
}
