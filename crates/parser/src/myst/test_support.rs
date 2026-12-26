//! What the tests of the lowering read documents with.

use rinx_ast::{Diagnostic, InlineNode, Named, Node, Position, for_each_inline_node_mut};

use crate::context::ParseCtx;
use crate::{Parsed, load_parser_config, parse, parse_document, unplaced};

/// `text`, a Markdown document, read with `settings`, lines of a `[myst]`
/// table.
pub(super) fn parse_with(settings: &str, text: &str) -> Parsed {
    let config = load_parser_config(&format!("[myst]\n{settings}"));
    let config = config.expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);
    parse("a.md", text, &ctx)
}

/// `text`, a Markdown document, read with every extension.
fn parse_extended(text: &str) -> Parsed {
    let extensions = "enable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \"deflist\", \
                      \"dollarmath\", \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                      \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                      \"tasklist\"]\n";
    parse_with(extensions, text)
}

/// The nodes of `text`, a Markdown document read with every extension, none of
/// them placed.
pub(super) fn extended(text: &str) -> Vec<Node> {
    unplaced(&parse_extended(text).document).nodes
}

/// What [`reported`] gives for a document read with every extension.
pub(super) fn extended_reported(text: &str) -> Vec<(&'static str, u32, u32)> {
    places(&parse_extended(text).document.diagnostics)
}

/// The nodes of `text`, a Markdown document, none of them placed.
pub(super) fn markdown(text: &str) -> Vec<Node> {
    parse_document("a.md", text).nodes
}

/// The markup of the first block of `source`, a paragraph, without its places.
pub(super) fn inlines(source: &str) -> Vec<InlineNode> {
    paragraph_of("a.md", source)
}

/// The markup of the first block of the document `source` at `path`, a
/// paragraph, without its places.
pub(super) fn paragraph_of(path: &str, source: &str) -> Vec<InlineNode> {
    first_paragraph(parse_document(path, source).nodes)
}

/// What [`inlines`] gives for a document read with every extension.
pub(super) fn extended_inlines(source: &str) -> Vec<InlineNode> {
    first_paragraph(extended(source))
}

/// The markup of the first of `nodes`, a paragraph, without its places.
fn first_paragraph(nodes: Vec<Node>) -> Vec<InlineNode> {
    let mut nodes = match nodes.into_iter().next() {
        Some(Node::Paragraph { content, .. }) => content,
        node => panic!("a paragraph: {node:?}"),
    };
    for_each_inline_node_mut(&mut nodes, &mut |node| {
        if let InlineNode::InlineImage(options) = node {
            options.span = None;
        } else if let InlineNode::InternalTarget { name, .. } = node {
            *name = Named::unplaced(name.value().clone());
        } else if node.span().is_some() {
            *node = std::mem::replace(node, InlineNode::LineBreak).with_span(None);
        }
    });
    nodes
}

/// The text node `text`.
pub(super) fn text(text: &str) -> InlineNode {
    InlineNode::Text(text.to_string())
}

/// The code of each diagnostic of `text`, a Markdown document, and the line and
/// column it is reported at.
pub(super) fn reported(text: &str) -> Vec<(&'static str, u32, u32)> {
    places(&parse_document("a.md", text).diagnostics)
}

/// The code of each of `diagnostics` and the line and column it is reported at.
pub(super) fn places(diagnostics: &[Diagnostic]) -> Vec<(&'static str, u32, u32)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = diagnostic.span.expect("a diagnostic has a place").start;
            (diagnostic.code.as_str(), start.line, start.column)
        })
        .collect()
}

/// The code of each diagnostic of `text`, a Markdown document, and where it is
/// reported.
pub(super) fn reported_with(text: &str) -> Vec<(&'static str, Option<Position>)> {
    let document = parse_document("a.md", text);
    let diagnostics = document.diagnostics.iter();
    diagnostics
        .map(|found| (found.code.as_str(), found.span.map(|span| span.start)))
        .collect()
}
