//! What a reference without a text of its own shows for a label.

use crate::directive::Directive;
use crate::inline_node::{InlineNode, visible_title};
use crate::named::Named;
use crate::node::Node;
use crate::target_name::TargetName;

/// Calls `found` with each target of `nodes`, one node list, that has a title,
/// and that title: the heading an internal target is written directly above, or
/// the caption of a figure, table, code block or diagram, or a rubric or an admonition with a title of
/// its own — for the targets above it and for its own `:name:` alike, as Sphinx takes them.
///
/// Follows docutils' `PropagateTargets`: consecutive targets chain onto the
/// same element, across a directive that leaves none
/// ([`Node::hands_targets_on`]), and anything else in between — including a
/// comment, which docutils counts as invisible and so will not move a target
/// onto — ends the chain. A target with a URI names a URL rather than what
/// follows it, so it ends the chain too. An element with no title, or one that
/// shows no text, leaves its targets without one. The lists nested in `nodes` are for the caller to go
/// over.
pub fn for_each_target_title<'a>(nodes: &'a [Node], found: &mut impl FnMut(&'a TargetName, &str)) {
    let mut pending: Vec<&TargetName> = Vec::new();
    for node in nodes {
        if node.hands_targets_on() {
            if let Node::Target { name, .. } = node {
                pending.push(name.value());
            }
            continue;
        }
        let (own_name, title) = element_title(node);
        if let Some(title) = title.and_then(visible_title) {
            for name in pending.drain(..).chain(own_name) {
                found(name, &title);
            }
        }
        pending.clear();
    }
}

/// The title a `:ref:` to `node` shows, paired with the `:name:` the node
/// makes a target of itself — `(None, None)` for anything with neither.
fn element_title(node: &Node) -> (Option<&TargetName>, Option<&[InlineNode]>) {
    if let Node::Heading { text, .. } = node {
        return (None, Some(text));
    }
    let Node::Directive { directive, .. } = node else {
        return (None, None);
    };
    let (name, title) = match directive {
        Directive::Figure(figure) => (figure.image.name.as_ref(), figure.caption.as_deref()),
        Directive::Table { title, name, .. }
        | Directive::DataTable { title, name, .. }
        | Directive::Admonition { title, name, .. } => (name.as_ref(), title.as_deref()),
        Directive::CodeBlock(block) => (block.name.as_ref(), block.caption.as_deref()),
        Directive::Uml(uml) => (uml.name.as_ref(), uml.caption.as_deref()),
        Directive::Rubric(rubric) => (rubric.name.as_ref(), Some(rubric.title.as_slice())),
        _ => (None, None),
    };
    (name.map(Named::value), title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rubric;

    fn text(value: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(value.to_string())]
    }

    fn target(name: &str) -> Node {
        Node::Target {
            name: Named::unplaced(TargetName::new(name)),
            destination: None,
            block: None,
        }
    }

    fn heading(title: &str) -> Node {
        Node::Heading {
            slug: None,
            name: None,
            level: 1,
            text: text(title),
            block: None,
            classes: Vec::new(),
        }
    }

    /// A rubric titled `title`, with `name` as its `:name:`.
    fn rubric(title: &str, name: &str) -> Node {
        Node::directive(Directive::Rubric(Box::new(Rubric {
            title: text(title),
            heading_level: None,
            classes: Vec::new(),
            name: Some(Named::unplaced(TargetName::new(name))),
            implicit_name: None,
            slug: None,
            span: None,
        })))
    }

    #[test]
    fn test_for_each_target_title_gives_each_chained_target_what_follows() {
        // Given
        let nodes = [
            target("a"),
            target("b"),
            heading("Title"),
            target("lost"),
            Node::paragraph(text("no title")),
            target("c"),
            rubric("Rubric", "own"),
        ];

        // When
        let mut titles = Vec::new();
        for_each_target_title(&nodes, &mut |name, title| {
            titles.push(format!("{}: {title}", name.as_str()));
        });

        // Then
        assert_eq!(titles, ["a: Title", "b: Title", "c: Rubric", "own: Rubric"]);
    }

    #[test]
    fn test_for_each_target_title_leaves_out_a_title_that_shows_no_text() {
        // Given
        let nodes = [target("a"), heading(""), target("b"), rubric(" ", "own")];

        // When
        let mut titles = Vec::new();
        for_each_target_title(&nodes, &mut |name, title| {
            titles.push(format!("{}: {title}", name.as_str()));
        });

        // Then
        assert_eq!(titles, [""; 0]);
    }

    #[test]
    fn test_element_title_is_that_of_the_element_and_its_name() {
        // Given
        let (heading, rubric) = (heading("Title"), rubric("Rubric", "own"));

        // When / Then
        assert_eq!(element_title(&heading), (None, Some(&text("Title")[..])));
        let own = TargetName::new("own");
        assert_eq!(
            element_title(&rubric),
            (Some(&own), Some(&text("Rubric")[..]))
        );
        assert_eq!(element_title(&target("a")), (None, None));
    }
}
