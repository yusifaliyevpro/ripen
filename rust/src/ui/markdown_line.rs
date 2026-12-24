use ink_tui::prelude::*;

use crate::markdown::{Block, Segment, Style, decode_entities, parse_block, parse_inline};

/// A link that terminals open on click.
fn hyperlink(text: &str, url: &str) -> String {
    format!("\x1b]8;;{url}\x07{text}\x1b]8;;\x07")
}

#[component]
fn StyledSegment(segment: Shared<Segment>, base_color: &'static str) -> Element {
    let text = &segment.text;
    if let Some(url) = &segment.link {
        return jsx! { <Text color="blueBright" underline>{hyperlink(text, url)}</Text> };
    }
    match segment.style {
        Style::Code => jsx! { <Text color="cyan">{text}</Text> },
        Style::Bold => jsx! { <Text bold color={base_color}>{text}</Text> },
        Style::Italic => jsx! { <Text italic color={base_color}>{text}</Text> },
        Style::Strikethrough => jsx! { <Text strikethrough color="gray">{text}</Text> },
        Style::Plain => jsx! { <Text color={base_color}>{text}</Text> },
    }
}

#[component]
pub fn MarkdownLine(line: String, repo_url: String) -> Element {
    let line = decode_entities(&line);
    let segments = |text: &str, color: &'static str| {
        let segments = parse_inline(text, &repo_url).into_iter().map(Shared::new).enumerate();
        jsx! {
            for (index, segment) in segments {
                <StyledSegment key={index} segment={segment} baseColor={color} />
            }
        }
    };

    match parse_block(&line) {
        Block::Heading { level, text } => {
            let color = match level {
                1 => "whiteBright",
                2 => "cyanBright",
                3 => "cyan",
                _ => "gray",
            };
            let indent = "  ".repeat(1 + level.saturating_sub(3));
            jsx! { <Text bold={level <= 3} color={color}>{indent} {segments(text, color)}</Text> }
        }
        Block::Quote(text) => jsx! { <Text color="gray">"  │ " {text}</Text> },
        Block::ListItem { indent, text } => {
            jsx! { <Text>"  " {" ".repeat(indent)} "• " {segments(text, "white")}</Text> }
        }
        Block::Rule => jsx! { <Text color="gray">"  ────────────────────"</Text> },
        Block::Empty => jsx! { <Text>" "</Text> },
        Block::Paragraph(text) => jsx! { <Text>"  " {segments(text, "white")}</Text> },
    }
}
