//! Whether an internal hyperlink target needs an anchor of its own.
//!
//! docutils' `PropagateTargets` moves the ids of an internal target written
//! directly before an element onto that element, so the target writes nothing
//! itself. rinx keeps writing a target's `<a id>` before the element — the
//! counterpart of the empty `<span id>` docutils' HTML writer adds for an
//! element's further ids — except where the element already carries that very
//! id: a label `.. _Sec:` before the section `Sec`, whose own id is `sec`.
//! Writing it there too would put one `id` on the page twice.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use rinx_ast::{Node, SectionId, TargetName};

use crate::RenderCtx;

/// Renders the internal target at `nodes[index]`, named `name`: its `<a id>`,
/// unless the page already holds that id — from an earlier definition of the
/// name, or on the heading the target lands on.
///
/// `section_ids` is as for [`heading_carries_target_id`]. The name is claimed
/// either way, so a later definition of it writes no anchor either.
pub(crate) fn render_target_anchor(
    html: &mut String,
    name: &TargetName,
    nodes: &[Node],
    index: usize,
    section_ids: Option<&BTreeMap<usize, SectionId>>,
    ctx: &mut RenderCtx<'_>,
) {
    if ctx.claim_target_id(Some(name)).is_some()
        && !heading_carries_target_id(nodes, index, name, section_ids)
    {
        let escaped_name = html_escape::encode_text(name.as_str());
        let _ = writeln!(html, "<a id=\"{escaped_name}\"></a>");
    }
}

/// Whether the target at `nodes[index]`, named `name`, lands on a heading
/// that already carries `name` as its id.
///
/// The target's own `<a id>` is redundant exactly then. `section_ids` are the
/// ids of the headings among `nodes`, keyed by their index, as
/// [`rinx_ast::allocate_section_ids`] returns them — `None` for a node list
/// nested in a directive or a list, whose headings carry no id. A run of
/// internal targets lands on the node after the last of them, as docutils'
/// chained targets do.
pub(crate) fn heading_carries_target_id(
    nodes: &[Node],
    index: usize,
    name: &TargetName,
    section_ids: Option<&BTreeMap<usize, SectionId>>,
) -> bool {
    let Some(section_ids) = section_ids else {
        return false;
    };
    let landing = nodes
        .iter()
        .enumerate()
        .skip(index + 1)
        .find(|(_, node)| !is_internal_target(node));
    landing.is_some_and(|(landing_index, node)| {
        matches!(node, Node::Heading { .. })
            && section_ids
                .get(&landing_index)
                .is_some_and(|id| id.as_str() == name.as_str())
    })
}

/// Whether `node` is a target naming a place in this document rather than an
/// external URL or another target.
fn is_internal_target(node: &Node) -> bool {
    matches!(
        node,
        Node::Target {
            destination: None,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::render_test_support::with_ctx;
    use rinx_ast::{InlineNode, LinkDestination, allocate_section_ids};

    fn target(name: &str) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination: None,
            block: None,
        }
    }

    fn heading(title: &str) -> Node {
        Node::Heading {
            level: 1,
            text: vec![InlineNode::Text(title.to_string())],
            block: None,
        }
    }

    fn paragraph(text: &str) -> Node {
        Node::paragraph(vec![InlineNode::Text(text.to_string())])
    }

    #[test]
    fn test_render_target_anchor_writes_an_anchor_before_another_heading() {
        // Given
        let nodes = vec![target("intro"), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);
        let mut html = String::new();

        // When
        with_ctx(|ctx| {
            render_target_anchor(
                &mut html,
                &TargetName::new("intro"),
                &nodes,
                0,
                Some(&section_ids),
                ctx,
            );
        });

        // Then
        assert_eq!(html, "<a id=\"intro\"></a>\n");
    }

    #[test]
    fn test_render_target_anchor_leaves_the_id_to_the_heading_carrying_it() {
        // Given
        let nodes = vec![target("sec"), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);
        let mut html = String::new();

        // When
        let claimed = with_ctx(|ctx| {
            render_target_anchor(
                &mut html,
                &TargetName::new("sec"),
                &nodes,
                0,
                Some(&section_ids),
                ctx,
            );
            ctx.claim_target_id(Some(&TargetName::new("sec"))).is_none()
        });

        // Then — nothing written, yet the name is claimed.
        assert_eq!(html, "");
        assert!(claimed);
    }

    #[test]
    fn test_render_target_anchor_writes_a_claimed_name_once() {
        // Given
        let nodes = vec![target("dup"), target("dup")];
        let mut html = String::new();

        // When
        with_ctx(|ctx| {
            for index in 0..2 {
                render_target_anchor(&mut html, &TargetName::new("dup"), &nodes, index, None, ctx);
            }
        });

        // Then
        assert_eq!(html, "<a id=\"dup\"></a>\n");
    }

    #[test]
    fn test_heading_carries_target_id_when_label_matches_the_next_title() {
        // Given
        let nodes = vec![target("sec"), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 0, &TargetName::new("sec"), Some(&section_ids));

        // Then
        assert!(carried);
    }

    #[test]
    fn test_heading_carries_target_id_through_a_chain_of_targets() {
        // Given
        let nodes = vec![target("sec"), target("alias"), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 0, &TargetName::new("sec"), Some(&section_ids));

        // Then
        assert!(carried);
    }

    #[test]
    fn test_heading_carries_target_id_not_when_the_title_differs() {
        // Given
        let nodes = vec![target("intro"), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 0, &TargetName::new("intro"), Some(&section_ids));

        // Then
        assert!(!carried);
    }

    #[test]
    fn test_heading_carries_target_id_not_when_a_paragraph_comes_first() {
        // Given
        let nodes = vec![target("sec"), paragraph("Text."), heading("Sec")];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 0, &TargetName::new("sec"), Some(&section_ids));

        // Then
        assert!(!carried);
    }

    #[test]
    fn test_heading_carries_target_id_not_through_an_external_target() {
        // Given — an external target is a link, not a place the chain can
        // pass through.
        let nodes = vec![
            target("sec"),
            Node::Target {
                name: TargetName::new("site").into(),
                destination: Some(LinkDestination::Uri("https://example.com".to_string())),
                block: None,
            },
            heading("Sec"),
        ];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 0, &TargetName::new("sec"), Some(&section_ids));

        // Then
        assert!(!carried);
    }

    #[test]
    fn test_heading_carries_target_id_not_at_the_end_of_the_nodes() {
        // Given
        let nodes = vec![heading("Sec"), target("sec")];
        let section_ids = allocate_section_ids(&nodes);

        // When
        let carried =
            heading_carries_target_id(&nodes, 1, &TargetName::new("sec"), Some(&section_ids));

        // Then
        assert!(!carried);
    }

    #[test]
    fn test_heading_carries_target_id_not_in_a_nested_node_list() {
        // Given — a heading nested in a directive body carries no id.
        let nodes = vec![target("sec"), heading("Sec")];

        // When
        let carried = heading_carries_target_id(&nodes, 0, &TargetName::new("sec"), None);

        // Then
        assert!(!carried);
    }

    #[test]
    fn test_is_internal_target_tells_labels_from_links() {
        // Given
        let label = target("sec");
        let link = Node::Target {
            name: TargetName::new("site").into(),
            destination: Some(LinkDestination::Uri("https://example.com".to_string())),
            block: None,
        };

        // When / Then
        assert!(is_internal_target(&label));
        assert!(!is_internal_target(&link));
        assert!(!is_internal_target(&paragraph("Text.")));
    }
}
