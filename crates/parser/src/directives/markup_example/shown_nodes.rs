//! Taking out of a result the nodes that show nothing.

use rinx_ast::{ChildMut, Node, for_each_child_mut};

/// Takes the comments out of `nodes`, at any depth.
pub(super) fn remove_comments(nodes: &mut Vec<Node>) {
    retain_nodes(nodes, &mut |node| !matches!(node, Node::Comment));
}

/// Keeps those of `nodes`, at any depth, for which `keep` holds. It is asked
/// about all nodes of a list before those inside any of them.
pub(super) fn retain_nodes(nodes: &mut Vec<Node>, keep: &mut impl FnMut(&Node) -> bool) {
    nodes.retain(|node| keep(node));
    for node in nodes {
        for_each_child_mut(node, &mut |child| {
            if let ChildMut::Nodes(nodes) = child {
                retain_nodes(nodes, keep);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remove_comments_goes_into_every_list() {
        // Given
        let read = |text: &str| crate::parse_document("a.rst", text).nodes;
        let mut nodes = read(".. c\n\n- a\n\n  .. c\n\n.. note::\n\n   b\n\n   .. c");

        // When
        remove_comments(&mut nodes);

        // Then
        assert_eq!(nodes.len(), 2);
        assert!(!format!("{nodes:?}").contains("Comment"), "{nodes:?}");
    }

    #[test]
    fn test_retain_nodes_asks_about_a_list_before_what_is_in_it() {
        // Given
        let mut nodes = crate::parse_document("a.rst", "- a\n\nb").nodes;

        // When
        let mut asked = Vec::new();
        retain_nodes(&mut nodes, &mut |node| {
            asked.push(matches!(node, Node::BulletList { .. }));
            asked.len() < 3
        });

        // Then
        assert_eq!(asked, [true, false, false]);
        assert_eq!(nodes.len(), 2);
        assert!(!format!("{nodes:?}").contains("\"a\""), "{nodes:?}");
    }
}
