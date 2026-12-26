//! The nodes that the tests of the document's ids are written with.

use super::*;

pub(super) fn heading(title: &str) -> Node {
    Node::Heading {
        slug: None,
        name: None,
        level: 2,
        text: vec![InlineNode::Text(title.to_string())],
        block: None,
        classes: Vec::new(),
    }
}

pub(super) fn label(name: &str) -> Node {
    Node::Target {
        name: TargetName::new(name).into(),
        destination: None,
        block: None,
    }
}

pub(super) fn paragraph() -> Node {
    Node::paragraph(vec![InlineNode::Text("Text.".to_string())])
}

pub(super) fn equation(name: &str, nowrap: bool) -> Node {
    Node::directive(Directive::Math {
        parts: Vec::new(),
        label: Some(TargetName::new(name).into()),
        name: None,
        nowrap,
        is_numbered: false,
        classes: Vec::new(),
        span: None,
    })
}

/// An equation with a `:name:` and, if `label` is one, a `:label:`.
pub(super) fn named_equation(name: &str, label: Option<&str>) -> Node {
    Node::directive(Directive::Math {
        parts: Vec::new(),
        label: label.map(|label| TargetName::new(label).into()),
        name: Some(TargetName::new(name).into()),
        nowrap: false,
        is_numbered: false,
        classes: Vec::new(),
        span: None,
    })
}

/// An equation without a label, which has a number if `is_numbered`.
pub(super) fn unlabelled_equation(is_numbered: bool) -> Node {
    Node::directive(Directive::Math {
        parts: Vec::new(),
        label: None,
        name: None,
        nowrap: true,
        is_numbered,
        classes: Vec::new(),
        span: None,
    })
}

pub(super) fn section_ids(nodes: &[Node]) -> Vec<String> {
    allocate_section_ids(nodes)
        .values()
        .map(|id| id.as_str().to_string())
        .collect()
}

pub(super) fn target_id(nodes: &[Node], name: &str) -> String {
    DocumentAnchors::of(nodes)
        .target(&TargetName::new(name))
        .to_string()
}
