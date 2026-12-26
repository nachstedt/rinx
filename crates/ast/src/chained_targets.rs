//! Which internal targets of a document lead where the target after them
//! does, rather than to a place of their own.
//!
//! docutils' `PropagateTargets` hands an internal target on to the element
//! after it, and that element may be another target: `.. _a:` above
//! `.. _b: https://b.example` makes `a` a second name of that URL, which the
//! reStructuredText specification calls chaining. The element after a target
//! ending a list item or a directive's body is what follows the container.

use std::collections::HashMap;

use crate::children::{Child, for_each_child};
use crate::link_destination::LinkDestination;
use crate::node::Node;

/// The internal targets of a document, named and anonymous, that stand
/// directly above a target with a destination, each with that destination.
///
/// Looked up by the target itself — its address, so it must be one of the
/// very nodes this was computed from, not a copy.
#[derive(Debug, Default)]
pub struct ChainedTargets<'a> {
    destinations: HashMap<usize, &'a LinkDestination>,
}

impl<'a> ChainedTargets<'a> {
    /// The chained targets found anywhere in `nodes`, a whole document's: of
    /// a part of one, what follows the last target is not known.
    #[must_use]
    pub fn of(nodes: &'a [Node]) -> Self {
        let mut chained = Self::default();
        chained.collect(nodes, None);
        chained
    }

    /// Where the internal target `target` leads, or `None` when it stands
    /// for a place in the document.
    #[must_use]
    pub fn destination_of(&self, target: &Node) -> Option<&'a LinkDestination> {
        self.destinations.get(&address(target)).copied()
    }

    /// Adds the chained targets in `nodes`, read from the last to the first.
    /// `after` is the destination of the target following the last one,
    /// when a target with a destination does.
    fn collect(&mut self, nodes: &'a [Node], after: Option<&'a LinkDestination>) {
        let mut next = after;
        for node in nodes.iter().rev() {
            match node {
                _ if node.is_internal_target() => {
                    if let Some(destination) = next {
                        self.destinations.insert(address(node), destination);
                    }
                }
                Node::Target { destination, .. } | Node::AnonymousTarget { destination, .. } => {
                    next = destination.as_ref();
                }
                _ if node.hands_targets_on() => {}
                _ => {
                    self.collect_children(node, next);
                    next = None;
                }
            }
        }
    }

    /// Adds the chained targets in the lists `node` holds, the last of which
    /// is followed by what follows `node`, and every other by its sibling.
    fn collect_children(&mut self, node: &'a Node, after: Option<&'a LinkDestination>) {
        let mut children = Vec::new();
        for_each_child(node, &mut |child| children.push(child));
        let mut after = after;
        for child in children.into_iter().rev() {
            if let Child::Nodes(nodes) = child {
                self.collect(nodes, after);
            }
            after = None;
        }
    }
}

/// The key a target is looked up by.
fn address(node: &Node) -> usize {
    std::ptr::from_ref(node) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directive::Directive;
    use crate::inline_node::InlineNode;
    use crate::list_item::ListItem;
    use crate::target_name::TargetName;

    fn label(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    fn external(uri: &str) -> Node {
        Node::Target {
            name: TargetName::new("external").into(),
            destination: Some(LinkDestination::Uri(uri.to_string())),
            block: None,
        }
    }

    fn quote(content: Vec<Node>, attribution: Option<&str>) -> Node {
        Node::BlockQuote {
            content,
            attribution: attribution.map(|text| vec![InlineNode::Text(text.to_string())]),
            block: None,
            classes: Vec::new(),
        }
    }

    fn paragraph() -> Node {
        Node::paragraph(vec![InlineNode::Text("Text.".to_string())])
    }

    /// The URI `chained` leads `target` to.
    fn uri<'a>(chained: &ChainedTargets<'a>, target: &Node) -> Option<&'a str> {
        match chained.destination_of(target)? {
            LinkDestination::Uri(uri) => Some(uri),
            LinkDestination::Name(name) => Some(name.as_str()),
        }
    }

    #[test]
    fn test_of_leads_every_target_of_a_chain_to_its_end() {
        // Given
        let nodes = [
            label("a"),
            Node::AnonymousTarget {
                destination: None,
                block: None,
            },
            label("b"),
            external("https://one.example"),
            external("https://two.example"),
        ];

        // When
        let chained = ChainedTargets::of(&nodes);

        // Then
        for target in &nodes[..3] {
            assert_eq!(uri(&chained, target), Some("https://one.example"));
        }
        assert_eq!(uri(&chained, &nodes[3]), None);
    }

    #[test]
    fn test_of_chains_across_a_directive_without_an_element() {
        // Given
        let nodes = [
            label("a"),
            Node::directive(Directive::PyCurrentModule { module: None }),
            external("https://one.example"),
        ];

        // When / Then
        assert_eq!(
            uri(&ChainedTargets::of(&nodes), &nodes[0]),
            Some("https://one.example")
        );
    }

    #[test]
    fn test_of_leads_a_target_above_an_alias_to_its_name() {
        // Given
        let nodes = [
            label("a"),
            Node::AnonymousTarget {
                destination: Some(LinkDestination::Name(TargetName::new("install"))),
                block: None,
            },
        ];

        // When / Then
        assert_eq!(uri(&ChainedTargets::of(&nodes), &nodes[0]), Some("install"));
    }

    #[test]
    fn test_of_ends_a_chain_at_anything_between() {
        // Given
        for between in [paragraph(), Node::Comment, quote(Vec::new(), None)] {
            let nodes = [label("a"), between, external("https://one.example")];

            // When / Then
            assert_eq!(uri(&ChainedTargets::of(&nodes), &nodes[0]), None);
        }
    }

    #[test]
    fn test_of_leads_the_last_target_of_a_container_to_what_follows_it() {
        // Given
        let item = |name| ListItem {
            checkbox: None,
            nodes: vec![paragraph(), label(name)],
            block: None,
        };
        let nodes = [
            Node::BulletList {
                bullet: '-',
                items: vec![item("first"), item("last")],
                classes: Vec::new(),
            },
            external("https://one.example"),
        ];
        let Node::BulletList { items, .. } = &nodes[0] else {
            unreachable!()
        };

        // When
        let chained = ChainedTargets::of(&nodes);

        // Then
        assert_eq!(uri(&chained, &items[0].nodes[1]), None);
        assert_eq!(
            uri(&chained, &items[1].nodes[1]),
            Some("https://one.example")
        );
    }

    #[test]
    fn test_of_ends_a_chain_at_a_container_s_inline_end() {
        // Given
        for (attribution, expected) in [(None, Some("https://one.example")), (Some("Author"), None)]
        {
            let nodes = [
                quote(vec![label("a")], attribution),
                external("https://one.example"),
            ];
            let Node::BlockQuote { content, .. } = &nodes[0] else {
                unreachable!()
            };

            // When / Then
            assert_eq!(uri(&ChainedTargets::of(&nodes), &content[0]), expected);
        }
    }

    #[test]
    fn test_address_tells_equal_nodes_apart() {
        // Given
        let nodes = [Node::Comment, Node::Comment];

        // When / Then
        assert_eq!(address(&nodes[0]), address(&nodes[0]));
        assert_ne!(address(&nodes[0]), address(&nodes[1]));
    }
}
