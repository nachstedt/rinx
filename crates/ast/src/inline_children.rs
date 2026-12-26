//! What an [`InlineNode`] holds inside it, and the walks over a text's inline
//! content that descend into it.
//!
//! Emphasis, strong emphasis, spans and links hold inline content of their
//! own. reStructuredText only ever writes one text there; Markdown nests, as
//! in ``**bold `code`**``. A phase that looks for some kind of inline node
//! therefore goes through [`inline_nodes`] or [`for_each_inline_node_mut`],
//! never over a list alone, which would miss a reference written in bold.
//!
//! [`crate::for_each_inline_list`] finds the lists that blocks hold; these
//! walks take over from there.

use crate::inline_node::InlineNode;

/// Declares the method that gives a node's own content, taking the node by
/// `&` or, with a trailing `mut`, by `&mut`.
///
/// Exhaustive rather than a `_` catch-all, so a container added later is a
/// compile error here rather than a subtree no walk visits.
macro_rules! children_accessor {
    ($(#[$meta:meta])* $accessor:ident $(, $m:tt)?) => {
        impl InlineNode {
            $(#[$meta])*
            #[must_use]
            pub const fn $accessor(& $($m)? self) -> Option<& $($m)? Vec<InlineNode>> {
                match self {
                    Self::Emphasis(content)
                    | Self::Strong(content)
                    | Self::Strikethrough(content)
                    | Self::Span { content, .. }
                    | Self::Hyperlink { text: content, .. } => Some(content),
                    Self::MarkdownLink(link) => Some(& $($m)? link.text),
                    Self::Text(_)
                    | Self::Reference { .. }
                    | Self::AnonymousReference { .. }
                    | Self::AnonymousHyperlink { .. }
                    | Self::Literal(_)
                    | Self::Program(_)
                    | Self::Script { .. }
                    | Self::TitleReference(_)
                    | Self::InternalTarget { .. }
                    | Self::Code { .. }
                    | Self::TermReference { .. }
                    | Self::DomainObjectReference { .. }
                    | Self::OptionReference { .. }
                    | Self::AnyReference { .. }
                    | Self::DocReference { .. }
                    | Self::DownloadReference { .. }
                    | Self::NumberReference { .. }
                    | Self::RefusedRole { .. }
                    | Self::RegistryReference { .. }
                    | Self::IndexReference { .. }
                    | Self::DocutilsPepReference { .. }
                    | Self::DocutilsRfcReference { .. }
                    | Self::EntityReference { .. }
                    | Self::Math { .. }
                    | Self::EquationReference { .. }
                    | Self::SubstitutionReference { .. }
                    | Self::InlineImage(_)
                    | Self::RawHtml(_)
                    | Self::LineBreak => None,
                }
            }
        }
    };
}

children_accessor!(
    /// The inline content this node holds, or `None` for a node that can hold
    /// none.
    children
);

children_accessor!(
    /// [`Self::children`], mutably, so a pass can rewrite the content.
    children_mut,
    mut
);

/// Every node of `inlines` and of the content nested in it, in document
/// order: a container comes before what it holds.
///
/// # Examples
///
/// ```
/// use rinx_ast::{InlineNode, inline_nodes};
///
/// let text = InlineNode::Text("bold".to_string());
/// let inlines = [InlineNode::Strong(vec![text.clone()])];
///
/// let seen: Vec<&InlineNode> = inline_nodes(&inlines).collect();
/// assert_eq!(seen, [&inlines[0], &text]);
/// ```
#[must_use]
pub fn inline_nodes(inlines: &[InlineNode]) -> InlineNodes<'_> {
    InlineNodes {
        current: inlines.iter(),
        outer: Vec::new(),
    }
}

/// The iterator [`inline_nodes`] returns.
#[derive(Debug, Clone)]
pub struct InlineNodes<'a> {
    /// What is left of the list being walked.
    current: std::slice::Iter<'a, InlineNode>,
    /// What is left of the lists around it, outermost first.
    outer: Vec<std::slice::Iter<'a, InlineNode>>,
}

impl<'a> Iterator for InlineNodes<'a> {
    type Item = &'a InlineNode;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(node) = self.current.next() {
                if let Some(children) = node.children() {
                    let siblings = std::mem::replace(&mut self.current, children.iter());
                    // Mostly none are left, and nothing is allocated.
                    if !siblings.as_slice().is_empty() {
                        self.outer.push(siblings);
                    }
                }
                return Some(node);
            }
            self.current = self.outer.pop()?;
        }
    }
}

/// Passes every node [`inline_nodes`] finds to `visit`, mutably and in the
/// same order. What `visit` makes of a node is what is descended into.
pub fn for_each_inline_node_mut(
    inlines: &mut [InlineNode],
    visit: &mut impl FnMut(&mut InlineNode),
) {
    for node in inlines {
        visit(node);
        if let Some(children) = node.children_mut() {
            for_each_inline_node_mut(children, visit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HyperlinkTarget, TargetName, inline_plain_text};

    fn text(value: &str) -> InlineNode {
        InlineNode::Text(value.to_string())
    }

    /// `a *b [c **d**](x) e* f`.
    fn nested() -> Vec<InlineNode> {
        vec![
            text("a"),
            InlineNode::Emphasis(vec![
                text("b"),
                InlineNode::Hyperlink {
                    text: vec![text("c"), InlineNode::Strong(vec![text("d")])],
                    target: HyperlinkTarget::Reference(TargetName::new("x")),
                    span: None,
                },
                text("e"),
            ]),
            text("f"),
        ]
    }

    /// What tells the nodes of [`nested`] apart.
    fn label(node: &InlineNode) -> String {
        match node {
            InlineNode::Emphasis(_) => "em".to_string(),
            InlineNode::Strong(_) => "strong".to_string(),
            InlineNode::Strikethrough(_) => "struck".to_string(),
            InlineNode::Span { .. } => "span".to_string(),
            InlineNode::Hyperlink { .. } => "link".to_string(),
            other => inline_plain_text(std::slice::from_ref(other)),
        }
    }

    const ORDER: [&str; 8] = ["a", "em", "b", "link", "c", "strong", "d", "e"];

    #[test]
    fn test_children_are_the_content_of_each_container_and_of_nothing_else() {
        // Given
        let content = vec![text("x")];
        let link = InlineNode::Hyperlink {
            text: content.clone(),
            target: HyperlinkTarget::Reference(TargetName::new("x")),
            span: None,
        };

        // When / Then
        for mut container in [
            InlineNode::Emphasis(content.clone()),
            InlineNode::Strong(content.clone()),
            InlineNode::Span {
                content: content.clone(),
                classes: Vec::new(),
            },
            link,
        ] {
            assert_eq!(container.children(), Some(&content));
            assert_eq!(container.children_mut(), Some(&mut content.clone()));
        }
        assert_eq!(text("x").children(), None);
        assert_eq!(InlineNode::Literal("x".to_string()).children_mut(), None);
    }

    #[test]
    fn test_inline_nodes_yields_a_container_before_what_it_holds() {
        // Given
        let inlines = nested();

        // When
        let seen: Vec<String> = inline_nodes(&inlines).map(label).collect();

        // Then
        assert_eq!(seen[..8], ORDER);
        assert_eq!(seen[8..], ["f"]);
    }

    #[test]
    fn test_inline_nodes_passes_over_an_empty_container() {
        // Given
        let inlines = [InlineNode::Strong(Vec::new()), text("after")];

        // When
        let seen: Vec<String> = inline_nodes(&inlines).map(label).collect();

        // Then
        assert_eq!(seen, ["strong", "after"]);
    }

    #[test]
    fn test_for_each_inline_node_mut_visits_what_inline_nodes_yields() {
        // Given
        let mut inlines = nested();
        let expected: Vec<String> = inline_nodes(&inlines).map(label).collect();

        // When
        let mut seen = Vec::new();
        for_each_inline_node_mut(&mut inlines, &mut |node| seen.push(label(node)));

        // Then
        assert_eq!(seen, expected);
    }

    #[test]
    fn test_for_each_inline_node_mut_descends_into_what_the_visitor_wrote() {
        // Given
        let mut inlines = vec![text("a")];

        // When
        let mut seen = 0;
        for_each_inline_node_mut(&mut inlines, &mut |node| {
            seen += 1;
            if *node == text("a") {
                *node = InlineNode::Strong(vec![text("b")]);
            }
        });

        // Then
        assert_eq!(seen, 2);
        assert_eq!(inline_plain_text(&inlines), "b");
    }
}
