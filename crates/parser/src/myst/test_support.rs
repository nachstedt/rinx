//! What the tests of the lowering read documents with.

use rinx_ast::{InlineNode, Node, for_each_inline_node_mut};

use crate::parse_document;

/// The nodes of `text`, a Markdown document, none of them placed.
pub(super) fn markdown(text: &str) -> Vec<Node> {
    parse_document("a.md", text).nodes
}

/// The markup of the first block of `source`, a paragraph, without its places.
pub(super) fn inlines(source: &str) -> Vec<InlineNode> {
    let mut nodes = match markdown(source).into_iter().next() {
        Some(Node::Paragraph { content, .. }) => content,
        node => panic!("a paragraph: {node:?}"),
    };
    for_each_inline_node_mut(&mut nodes, &mut |node| match node {
        InlineNode::Hyperlink { span, .. } => *span = None,
        InlineNode::InlineImage(options) => options.span = None,
        _ => {}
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
