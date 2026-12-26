//! The text of markup without the markup.

use rinx_markdown::{Inline, InlineKind};

/// The text of `inlines` without their markup, for an `alt` attribute.
pub fn of(inlines: &[Inline]) -> String {
    let text = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) | InlineKind::Typeset(text) => (*text).to_string(),
        InlineKind::Escaped(character) => character.to_string(),
        InlineKind::Entity(text) | InlineKind::Html(text) => text.clone(),
        InlineKind::Code(code) => code.content.clone(),
        InlineKind::Math(math) => math.content.clone(),
        InlineKind::Substitution(content) => content.clone(),
        InlineKind::Role(role) => role.content.clone(),
        InlineKind::FootnoteReference(label) => format!("[^{label}]"),
        InlineKind::Emphasis(content)
        | InlineKind::Strong(content)
        | InlineKind::Strikethrough(content) => of(content),
        InlineKind::Span(span) => of(&span.content),
        InlineKind::Link(link) | InlineKind::Image(link) => of(&link.content),
        InlineKind::Autolink(autolink) => autolink.text().into_owned(),
        InlineKind::SoftBreak | InlineKind::HardBreak => "\n".to_string(),
    };
    inlines.iter().map(text).collect()
}
