//! Pairing a document's anonymous references (`` `text`__ ``) with its
//! anonymous targets (`__ https://…`, or `.. __:` for what follows it, which
//! may be another target's destination: [`ChainedTargets`]).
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

use crate::chained_targets::ChainedTargets;
use crate::children::{Child, for_each_child};
use crate::inline_children::inline_nodes;
use crate::inline_node::InlineNode;
use crate::link_destination::LinkDestination;
use crate::node::Node;
use crate::section_id::AnchorIdAllocator;

/// Where each anonymous reference of a node tree leads, and the anchor of
/// each internal anonymous target in it.
///
/// Looked up by the reference or target itself — its address, so the nodes
/// this was computed from must be the very ones rendered, not a copy.
#[derive(Debug, Default)]
pub struct AnonymousLinks {
    destinations: HashMap<usize, LinkDestination>,
    anchors: HashMap<usize, String>,
}

/// What an internal target's id is numbered after: `target-1`, as docutils
/// makes it of the element's name.
const ANCHOR_PREFIX: &str = "target";

impl AnonymousLinks {
    /// Pairs the anonymous references and targets found anywhere in `nodes`,
    /// taking the ids of the internal targets from `ids`.
    #[must_use]
    pub fn of(nodes: &[Node], ids: &mut AnchorIdAllocator) -> Self {
        let mut written = Written::default();
        written.collect(nodes, &ChainedTargets::of(nodes));
        let mut anchors = HashMap::new();
        let destinations: Vec<LinkDestination> = written
            .targets
            .into_iter()
            .map(|(target, destination)| {
                destination.cloned().unwrap_or_else(|| {
                    let id = ids.allocate_numbered(ANCHOR_PREFIX);
                    let link = LinkDestination::Uri(format!("#{id}"));
                    anchors.insert(target, id);
                    link
                })
            })
            .collect();
        Self {
            destinations: written.references.into_iter().zip(destinations).collect(),
            anchors,
        }
    }

    /// Where `reference` leads, or `None` when its document has no anonymous
    /// target left for it.
    #[must_use]
    pub fn destination_of(&self, reference: &InlineNode) -> Option<&LinkDestination> {
        self.destinations.get(&address(reference))
    }

    /// The id the internal target `target` is to be written with, the first
    /// time it is asked for: a page holds an id once.
    pub fn take_anchor_of(&mut self, target: &Node) -> Option<String> {
        self.anchors.remove(&address(target))
    }
}

/// The key a reference or target is looked up by.
fn address<T>(node: &T) -> usize {
    std::ptr::from_ref(node) as usize
}

/// The anonymous references and targets of a node tree, each in the order
/// they are written.
#[derive(Default)]
struct Written<'a> {
    references: Vec<usize>,
    /// Each target's address and the destination it leads to, if any.
    targets: Vec<(usize, Option<&'a LinkDestination>)>,
}

impl<'a> Written<'a> {
    /// Adds what `nodes` hold. Which containers there are is
    /// [`for_each_child`]'s to say, whose match is exhaustive.
    fn collect(&mut self, nodes: &'a [Node], chained: &ChainedTargets<'a>) {
        for node in nodes {
            if let Node::AnonymousTarget { destination, .. } = node {
                let destination = destination
                    .as_ref()
                    .or_else(|| chained.destination_of(node));
                self.targets.push((address(node), destination));
            }
            for_each_child(node, &mut |child| match child {
                Child::Nodes(nodes) => self.collect(nodes, chained),
                Child::Inline(inlines) => self.references.extend(
                    inline_nodes(inlines)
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
            destination: Some(LinkDestination::Uri(uri.to_string())),
            block: None,
        }
    }

    /// [`AnonymousLinks::of`] in a document holding no other id.
    fn links_of(nodes: &[Node]) -> AnonymousLinks {
        AnonymousLinks::of(nodes, &mut AnchorIdAllocator::new())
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
        let links = links_of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [Some("https://a.example"), Some("https://b.example")]
        );
    }

    #[test]
    fn test_of_leads_a_target_without_a_destination_to_its_anchor() {
        // Given — the id the first would get is another element's
        let nodes = vec![
            Node::paragraph(vec![reference("a"), reference("b"), reference("c")]),
            Node::AnonymousTarget {
                destination: None,
                block: None,
            },
            Node::Comment,
            target("https://b.example"),
            Node::AnonymousTarget {
                destination: None,
                block: None,
            },
        ];
        let mut ids = AnchorIdAllocator::new();
        ids.reserve("target-1");

        // When
        let mut links = AnonymousLinks::of(&nodes, &mut ids);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [
                Some("#target-2"),
                Some("https://b.example"),
                Some("#target-3")
            ]
        );
        assert_eq!(links.take_anchor_of(&nodes[1]).as_deref(), Some("target-2"));
        assert_eq!(links.take_anchor_of(&nodes[3]), None);
        assert_eq!(links.take_anchor_of(&nodes[4]).as_deref(), Some("target-3"));
    }

    #[test]
    fn test_take_anchor_of_gives_an_anchor_once() {
        // Given
        let nodes = vec![Node::AnonymousTarget {
            destination: None,
            block: None,
        }];
        let mut links = links_of(&nodes);

        // When / Then
        assert!(links.take_anchor_of(&nodes[0]).is_some());
        assert_eq!(links.take_anchor_of(&nodes[0]), None);
    }

    #[test]
    fn test_of_counts_a_target_nested_in_a_container() {
        // Given
        let nodes = vec![
            Node::BlockQuote {
                content: vec![target("https://nested.example")],
                attribution: None,
                block: None,
                classes: Vec::new(),
            },
            target("https://top.example"),
            Node::paragraph(vec![reference("a"), reference("b")]),
        ];

        // When
        let links = links_of(&nodes);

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
        let links = links_of(&nodes);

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
                    span: None,
                },
                reference("a"),
            ]),
            target("https://a.example"),
        ];

        // When
        let links = links_of(&nodes);

        // Then
        assert_eq!(
            destinations(&links, &nodes[0]),
            [None, Some("https://a.example")]
        );
    }

    #[test]
    fn test_of_pairs_a_reference_inside_nested_markup_in_written_order() {
        // Given
        let nodes = vec![
            Node::paragraph(vec![
                InlineNode::Strong(vec![InlineNode::Emphasis(vec![reference("a")])]),
                reference("b"),
            ]),
            target("https://a.example"),
            target("https://b.example"),
        ];

        // When
        let links = links_of(&nodes);

        // Then
        let Node::Paragraph { content, .. } = &nodes[0] else {
            unreachable!()
        };
        let found: Vec<_> = inline_nodes(content)
            .filter_map(|inline| links.destination_of(inline))
            .collect();
        let uri = |uri: &str| LinkDestination::Uri(uri.to_string());
        assert_eq!(
            found,
            [&uri("https://a.example"), &uri("https://b.example")]
        );
    }
}
