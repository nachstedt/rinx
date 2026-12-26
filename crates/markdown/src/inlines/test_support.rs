//! What the tests of the inline rules share.

use super::parse_inline;
use super::state::{State, Token};
use super::tokenize::tokenize;
use crate::definitions::LinkDefinitions;
use crate::inline_tree::{Inline, InlineKind, Inlines, Link, LinkTarget};
use crate::text::{Text, TextLine};
use crate::{Options, Slice, Syntax, parse};

/// The definitions in `text`.
pub(super) fn definitions(text: &str) -> LinkDefinitions {
    let mut definitions = LinkDefinitions::default();
    for definition in parse(text, &Options::commonmark(0)).definitions {
        definitions.enter(definition);
    }
    definitions
}

/// The definitions of `/a` to `/c` as `a` to `c`.
pub(super) fn abc() -> LinkDefinitions {
    definitions("[a]: /a\n[b]: /b 'B'\n[c]: /c")
}

/// `text`, taken as the lines of a paragraph.
pub(super) fn text(text: &str) -> Text<'_> {
    let line = |(line, text)| {
        TextLine::from(Slice {
            line,
            column: 0,
            text,
        })
    };
    Text::new(text.split('\n').enumerate().map(line).collect())
}

/// What `source` holds with the definitions of [`abc`], in the form of
/// [`outline`].
pub(super) fn read(source: &str) -> String {
    read_with(source, Syntax::MYST)
}

/// The same for `source` read with `syntax`.
pub(super) fn read_with(source: &str, syntax: Syntax) -> String {
    let options = Options {
        syntax,
        ..Options::myst(20)
    };
    outline(&parse_inline(&text(source), &abc(), &options))
}

/// The text of each token of `source` that `is_wanted`.
pub(super) fn tokens(source: &str, is_wanted: impl Fn(&Token) -> bool) -> Vec<&str> {
    tokens_with(source, Syntax::MYST, is_wanted)
}

/// The same for `source` read with `syntax`.
pub(super) fn tokens_with(
    source: &str,
    syntax: Syntax,
    is_wanted: impl Fn(&Token) -> bool,
) -> Vec<&str> {
    let definitions = abc();
    let options = Options {
        syntax,
        ..Options::myst(1)
    };
    let mut state = State::new(source, &definitions, &options);
    tokenize(&mut state);
    let found = state.tokens.iter().filter(|token| is_wanted(token));
    found.map(|token| &source[token.range.clone()]).collect()
}

/// `inlines` in a short form: text as it is, everything else in braces.
pub(super) fn outline(inlines: &Inlines) -> String {
    nodes(&inlines.nodes)
}

fn nodes(inlines: &[Inline]) -> String {
    inlines.iter().map(node).collect()
}

fn node(inline: &Inline) -> String {
    let (shown, attributes) = match &inline.kind {
        InlineKind::Code(code) => (format!("{{code {}}}", code.content), &code.attributes),
        InlineKind::Link(found) => (format!("{{link {}}}", link(found)), &found.attributes),
        InlineKind::Image(found) => (format!("{{image {}}}", link(found)), &found.attributes),
        InlineKind::Span(span) => (
            format!("{{span {}}}", nodes(&span.content)),
            &span.attributes,
        ),
        InlineKind::Autolink(found) => (
            format!("{{auto {}}}", found.destination()),
            &found.attributes,
        ),
        other => return without_attributes(other),
    };
    let attributes: Vec<_> = attributes.iter().map(ToString::to_string).collect();
    if attributes.is_empty() {
        shown
    } else {
        format!("{shown}<{}>", attributes.join(" "))
    }
}

/// The same for what may have none.
fn without_attributes(kind: &InlineKind) -> String {
    match kind {
        InlineKind::Text(text) => (*text).to_string(),
        InlineKind::Escaped(character) => format!("{{\\{character}}}"),
        InlineKind::Entity(text) => format!("{{&{text}}}"),
        InlineKind::Typeset(text) => format!("{{{text}}}"),
        InlineKind::Math(math) => {
            let name = if math.is_display { "display" } else { "math" };
            format!("{{{name} {}}}", math.content)
        }
        InlineKind::Substitution(content) => format!("{{subst {content}}}"),
        InlineKind::Emphasis(content) => format!("{{em {}}}", nodes(content)),
        InlineKind::Strong(content) => format!("{{strong {}}}", nodes(content)),
        InlineKind::Strikethrough(content) => format!("{{s {}}}", nodes(content)),
        InlineKind::Role(role) => format!("{{role {} {}}}", role.name, role.content),
        InlineKind::FootnoteReference(label) => format!("{{footnote {label}}}"),
        InlineKind::Html(html) => format!("{{html {html}}}"),
        InlineKind::SoftBreak => "{soft}".to_string(),
        InlineKind::HardBreak => "{hard}".to_string(),
        other => panic!("may have attributes: {other:?}"),
    }
}

/// The content, destination and title of `link`, and how it names its
/// definition.
fn link(link: &Link) -> String {
    let title = link
        .target
        .title()
        .map_or(String::new(), |title| format!(" '{}'", title.text));
    let form = match link.target {
        LinkTarget::Inline { .. } => String::new(),
        LinkTarget::Reference { form, .. } => format!(" {form:?}"),
    };
    format!(
        "{}|{}{title}{form}",
        nodes(&link.content),
        link.target.destination()
    )
}
