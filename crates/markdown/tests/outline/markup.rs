//! The markup within a text in one line.

use rinx_markdown::{
    Inline, InlineKind, Link, LinkDefinitions, Options, Text, normalize_link, normalize_link_text,
    parse_inline,
};

use super::quoted;

/// Writes markup.
pub struct Markup {
    /// The link definitions of the document.
    pub definitions: LinkDefinitions,
}

impl Markup {
    /// The markup within `text`.
    pub fn outline(&self, text: &Text) -> String {
        let inlines = parse_inline(text, &self.definitions, &Options::myst(1000));
        assert_eq!(inlines.too_deep, None);
        outline(&inlines.nodes)
    }
}

/// `inlines`, a space between each two of them. Pieces of text that stand
/// together are one, as in markdown-it.
fn outline(inlines: &[Inline]) -> String {
    let mut pieces = Vec::new();
    let mut text = String::new();
    for inline in inlines {
        let piece = match &inline.kind {
            InlineKind::Text(found) => {
                text.push_str(found);
                continue;
            }
            InlineKind::Escaped(character) => format!("escaped {}", quoted(&character.to_string())),
            InlineKind::Entity(characters) => format!("entity {}", quoted(characters)),
            InlineKind::Code(code) => {
                format!("{} {}", "`".repeat(code.marker), quoted(&code.content))
            }
            InlineKind::Emphasis(content) => container("em", content),
            InlineKind::Strong(content) => container("strong", content),
            InlineKind::Link(link) => container_of_link("link", link),
            InlineKind::Image(link) => container_of_link("image", link),
            InlineKind::Autolink(found) => {
                let destination = quoted(&normalize_link(&found.destination()));
                let address = quoted(&normalize_link_text(&found.address));
                format!("autolink {destination} {address}")
            }
            InlineKind::Role(role) => format!("role {} {}", role.name, quoted(&role.content)),
            InlineKind::FootnoteReference(label) => format!("footnote {}", quoted(label)),
            InlineKind::Html(html) => format!("html {}", quoted(html)),
            InlineKind::SoftBreak => "soft".to_string(),
            InlineKind::HardBreak => "hard".to_string(),
        };
        flush(&mut text, &mut pieces);
        pieces.push(piece);
    }
    flush(&mut text, &mut pieces);
    pieces.join(" ")
}

/// Moves `text`, unless it is empty, to the end of `pieces`.
fn flush(text: &mut String, pieces: &mut Vec<String>) {
    if !text.is_empty() {
        pieces.push(quoted(text));
        text.clear();
    }
}

fn container(name: &str, content: &[Inline]) -> String {
    format!("{name}( {} )", outline(content))
}

fn container_of_link(name: &str, link: &Link) -> String {
    let destination = quoted(&normalize_link(link.target.destination()));
    let title = link.target.title().map_or("", |title| &title.text);
    container(
        &format!("{name} {destination} {}", quoted(title)),
        &link.content,
    )
}
