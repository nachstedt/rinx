//! Targets in the content of a directive that is one element, such as a table
//! or a figure.

use rinx_ast::{Node, SourceFormat};

/// Takes the targets directly above the first of `nodes` that `is_element` out
/// of them, for a directive to put them above itself: in Markdown, `{#name}`
/// above the element makes one. In reStructuredText the content of these
/// directives may hold no target, so nothing is taken.
pub(super) fn take_targets_above(
    nodes: &mut Vec<Node>,
    format: SourceFormat,
    is_element: impl Fn(&Node) -> bool,
) -> Vec<Node> {
    let Some(element) = nodes.iter().position(is_element) else {
        return Vec::new();
    };
    if format == SourceFormat::Rst {
        return Vec::new();
    }
    let is_target = |node: &&Node| matches!(node, Node::Target { .. });
    let count = nodes[..element].iter().rev().take_while(is_target).count();
    nodes.drain(element - count..element).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Named, TargetName};

    fn target(name: &str) -> Node {
        Node::Target {
            name: Named::unplaced(TargetName::new(name)),
            destination: None,
            block: None,
        }
    }

    #[test]
    fn test_take_targets_above_leaves_all_others() {
        // Given
        let element = || Node::paragraph(Vec::new());
        let nodes = || {
            vec![
                target("a"),
                Node::Comment,
                target("b"),
                target("c"),
                element(),
            ]
        };
        let is_paragraph = |node: &Node| matches!(node, Node::Paragraph { .. });

        // When
        let mut markdown = nodes();
        let taken = take_targets_above(&mut markdown, SourceFormat::Markdown, is_paragraph);
        let mut rst = nodes();
        let of_rst = take_targets_above(&mut rst, SourceFormat::Rst, is_paragraph);
        let of_none = take_targets_above(&mut rst, SourceFormat::Markdown, |_| false);

        // Then
        assert_eq!(taken, [target("b"), target("c")]);
        assert_eq!(markdown, [target("a"), Node::Comment, element()]);
        assert_eq!((of_rst, of_none), (Vec::new(), Vec::new()));
        assert_eq!(rst, nodes());
    }
}
