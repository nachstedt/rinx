//! Definitions and references the tests of this module are written with.

use rinx_ast::{Directive, InlineNode, Node, SubstitutionDefinition, SubstitutionKind, TrimSides};

pub(super) fn replace_def(name: &str, content: Vec<InlineNode>) -> Node {
    Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
        name: name.to_string(),
        kind: SubstitutionKind::Replace(content),
        span: None,
    }))
}

pub(super) fn unicode_def(name: &str, text: &str, trim: TrimSides) -> Node {
    Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
        name: name.to_string(),
        kind: SubstitutionKind::Unicode {
            text: text.to_string(),
            trim,
        },
        span: None,
    }))
}

pub(super) fn reference(name: &str) -> InlineNode {
    InlineNode::SubstitutionReference {
        name: name.to_string(),
        span: None,
    }
}
