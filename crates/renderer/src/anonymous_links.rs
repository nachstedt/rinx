//! Pairing a document's anonymous references (`` `text`__ ``) with its
//! anonymous targets (`__ https://…`).
//!
//! docutils' `AnonymousHyperlinks` transform links the n-th reference of a
//! document to its n-th target, both counted in the order they are written
//! and wherever they are nested. Rendering cannot count along, because a page
//! is not drawn in that order: an entity's sections follow its schema, a
//! template may show one twice, a hidden `.. entity-update::` is not drawn
//! at all, and a button's label drops its links. So the pairs are made once,
//! in one walk, and each reference looks its own up.
//!
//! Unlike docutils, which links none of them when the two counts differ,
//! this pairs as many as there are and leaves the rest broken.

use std::collections::HashMap;

use rinx_ast::{Child, InlineNode, LinkDestination, Node, for_each_child};

/// Where each anonymous reference of a node tree leads.
///
/// Looked up by the reference itself — its address, so the nodes this was
/// computed from must be the very ones rendered, not a copy.
#[derive(Debug, Default)]
pub(crate) struct AnonymousLinks {
    destinations: HashMap<usize, LinkDestination>,
}

impl AnonymousLinks {
    /// Pairs the anonymous references and targets found anywhere in `nodes`.
    pub(crate) fn of(nodes: &[Node]) -> Self {
        let mut written = Written::default();
        written.collect(nodes);
        Self {
            destinations: written
                .references
                .into_iter()
                .zip(written.targets.into_iter().cloned())
                .collect(),
        }
    }

    /// Where `reference` leads, or `None` when its document has no anonymous
    /// target left for it.
    pub(crate) fn destination_of(&self, reference: &InlineNode) -> Option<&LinkDestination> {
        self.destinations.get(&address(reference))
    }
}

/// The key a reference is looked up by.
fn address(reference: &InlineNode) -> usize {
    std::ptr::from_ref(reference) as usize
}

/// The anonymous references and targets of a node tree, each in the order
/// they are written.
#[derive(Default)]
struct Written<'a> {
    references: Vec<usize>,
    targets: Vec<&'a LinkDestination>,
}

impl<'a> Written<'a> {
    /// Adds what `nodes` hold. Which containers there are is
    /// [`for_each_child`]'s to say, whose match is exhaustive.
    fn collect(&mut self, nodes: &'a [Node]) {
        for node in nodes {
            if let Node::AnonymousTarget { destination } = node {
                self.targets.push(destination);
            }
            for_each_child(node, &mut |child| match child {
                Child::Nodes(nodes) => self.collect(nodes),
                Child::Inline(inlines) => self.references.extend(
                    inlines
                        .iter()
                        .filter(|inline| matches!(inline, InlineNode::AnonymousReference { .. }))
                        .map(address),
                ),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(text: &str) -> InlineNode {
        InlineNode::AnonymousReference {
            text: text.to_string(),
            span: None,
        }
    }

    fn target(uri: &str) -> Node {
        Node::AnonymousTarget {
            destination: LinkDestination::Uri(uri.to_string()),
        }
    }

    /// Where `links` leads each reference in the paragraph `node`.
    fn destinations<'a>(links: &'a AnonymousLinks, node: &Node) -> Vec<Option<&'a str>> {
        let Node::Paragraph { content, .. } = node else {
            panic!("expected a paragraph, got {node:?}");
        };
        content
            .iter()
            .map(|inline| {
                links
                    .destination_of(inline)
                    .map(|destination| match destination {
                        LinkDestination::Uri(uri) => uri.as_str(),
                        LinkDestination::Name(name) => name.as_str(),
                    })
            })
            .collect()
    }

    #[test]
    fn test_of_pairs_references_and_targets_in_written_order() {
        // Given
        let nodes = vec![
            Node::paragraph(vec![reference("a"), reference("b")]),
            target("https://a.example"),
            target("https://b.example"),
        ];

        // When
        let links = AnonymousLinks::of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [Some("https://a.example"), Some("https://b.example")]
        );
    }

    #[test]
    fn test_of_counts_a_target_nested_in_a_container() {
        // Given
        let nodes = vec![
            Node::BlockQuote {
                content: vec![target("https://nested.example")],
                attribution: None,
                block: None,
            },
            target("https://top.example"),
            Node::paragraph(vec![reference("a"), reference("b")]),
        ];

        // When
        let links = AnonymousLinks::of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[2]),
            [Some("https://nested.example"), Some("https://top.example")]
        );
    }

    #[test]
    fn test_destination_of_is_none_once_the_targets_run_out() {
        // Given
        let nodes = vec![
            Node::paragraph(vec![reference("a"), reference("b")]),
            target("https://a.example"),
        ];

        // When
        let links = AnonymousLinks::of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [Some("https://a.example"), None]
        );
    }

    #[test]
    fn test_of_gives_an_embedded_destination_no_target() {
        // Given
        let nodes = vec![
            Node::paragraph(vec![
                InlineNode::AnonymousHyperlink {
                    text: "embedded".to_string(),
                    target: LinkDestination::Uri("https://embedded.example".to_string()),
                },
                reference("a"),
            ]),
            target("https://a.example"),
        ];

        // When
        let links = AnonymousLinks::of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [None, Some("https://a.example")]
        );
    }
}
