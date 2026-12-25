//! What the tests of the lowering read documents with.

use rinx_ast::{InlineNode, Node, Position, for_each_inline_node_mut};

use crate::parse_document;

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
    let mut nodes = match parse_document(path, source).nodes.into_iter().next() {
        Some(Node::Paragraph { content, .. }) => content,
        node => panic!("a paragraph: {node:?}"),
    };
    for_each_inline_node_mut(&mut nodes, &mut |node| {
        if let InlineNode::InlineImage(options) = node {
            options.span = None;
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
    parse_document("a.md", text)
        .diagnostics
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
