//! Fixtures the inline pipeline test modules share: a document's paragraphs
//! as inline nodes, and the plain nodes most expectations are written in.

use crate::parse_document;
use rinx_ast::{InlineNode, Node};

pub(super) fn text(text: &str) -> InlineNode {
    InlineNode::Text(text.to_string())
}

pub(super) fn title(text: &str) -> InlineNode {
    InlineNode::TitleReference(text.to_string())
}

/// The inline content of every paragraph in the document, in order.
pub(super) fn paragraphs(input: &str) -> Vec<Vec<InlineNode>> {
    parse_document("test.rst", input)
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            Node::Paragraph {
                content: inlines, ..
            } => Some(inlines),
            _ => None,
        })
        .collect()
}

/// The inline content of the document's only paragraph.
pub(super) fn paragraph(input: &str) -> Vec<InlineNode> {
    let paragraphs = paragraphs(input);
    assert_eq!(paragraphs.len(), 1, "{paragraphs:?}");
    paragraphs.into_iter().next().unwrap()
}
