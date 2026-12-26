//! The markup within a text in one line.

use rinx_markdown::{
    Attribute, Feature, Inline, InlineKind, Link, LinkDefinitions, Options, Syntax, Text,
    normalize_link, parse_inline,
};

use super::quoted;
use crate::merged::merged;

/// Writes markup.
pub struct Markup {
    /// The link definitions of the document.
    pub definitions: LinkDefinitions,
    pub syntax: Syntax,
}

impl Markup {
    /// The markup within `text`.
    pub fn outline(&self, text: &Text) -> String {
        let options = Options {
            syntax: self.syntax,
            ..Options::myst(1000)
        };
        let inlines = parse_inline(text, &self.definitions, &options);
        assert_eq!(inlines.too_deep, None);
        self.outline_of(&inlines.nodes)
    }

    /// `inlines`, a space between each two of them. Pieces of text that stand
    /// together are one, as in markdown-it.
    fn outline_of(&self, inlines: &[Inline]) -> String {
        let mut pieces = Vec::new();
        let mut text = String::new();
        for inline in inlines {
            let piece = match &inline.kind {
                InlineKind::Text(found) | InlineKind::Typeset(found) => {
                    text.push_str(found);
                    continue;
                }
                InlineKind::Escaped(character) => {
                    format!("escaped {}", quoted(&character.to_string()))
                }
                InlineKind::Entity(characters) => format!("entity {}", quoted(characters)),
                InlineKind::Code(code) => {
                    let marker = "`".repeat(code.marker);
                    let attributes = attributes(&code.attributes);
                    format!("{marker} {}{attributes}", quoted(&code.content))
                }
                InlineKind::Span(span) => {
                    let name = format!("span{}", attributes(&span.attributes));
                    self.container(&name, &span.content)
                }
                InlineKind::Substitution(content) => format!("substitution {}", quoted(content)),
                InlineKind::Math(math) => {
                    let marker = if math.is_display { "$$" } else { "$" };
                    format!("{marker} {}", quoted(&math.content))
                }
                InlineKind::Emphasis(content) => self.container("em", content),
                InlineKind::Strong(content) => self.container("strong", content),
                InlineKind::Strikethrough(content) => self.container("s", content),
                InlineKind::Link(link) => self.container_of_link("link", link),
                InlineKind::Image(link) => self.container_of_link("image", link),
                InlineKind::Autolink(found) => {
                    let destination = quoted(&normalize_link(&found.destination()));
                    let address = quoted(&found.text());
                    let attributes = attributes(&found.attributes);
                    format!("autolink {destination} {address}{attributes}")
                }
                InlineKind::Role(role) => format!("role {} {}", role.name, quoted(&role.content)),
                InlineKind::FootnoteReference(label) => format!("footnote {}", quoted(label)),
                InlineKind::Html(html) => format!("html {}", quoted(html)),
                InlineKind::SoftBreak if !self.syntax.has(Feature::LineEnding) => {
                    text.push('\n');
                    continue;
                }
                InlineKind::SoftBreak => "soft".to_string(),
                InlineKind::HardBreak => "hard".to_string(),
            };
            flush(&mut text, &mut pieces);
            pieces.push(piece);
        }
        flush(&mut text, &mut pieces);
        pieces.join(" ")
    }

    fn container(&self, name: &str, content: &[Inline]) -> String {
        format!("{name}( {} )", self.outline_of(content))
    }

    fn container_of_link(&self, name: &str, link: &Link) -> String {
        let destination = quoted(&normalize_link(link.target.destination()));
        let title = link.target.title().map_or("", |title| &title.text);
        self.container(
            &format!(
                "{name} {destination} {}{}",
                quoted(title),
                attributes(&link.attributes)
            ),
            &link.content,
        )
    }
}

/// `found` as a JSON object behind a space, if there are any: all classes
/// together, and the last of anything else.
pub fn attributes(found: &[Attribute]) -> String {
    let merged = merged(found);
    if merged.is_empty() {
        return String::new();
    }
    let json = serde_json::to_string(&merged).expect("an object of texts");
    format!(" {json}")
}

/// Moves `text`, unless it is empty, to the end of `pieces`.
fn flush(text: &mut String, pieces: &mut Vec<String>) {
    if !text.is_empty() {
        pieces.push(quoted(text));
        text.clear();
    }
}
