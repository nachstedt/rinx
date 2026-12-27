//! The `:ref:` role, which links a label. Named with a trailing underscore,
//! `ref` being a keyword.

use rinx_ast::{Domain, InlineNode, InventorySelector};

use crate::explicit_title::split_optional_title;
use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:ref:`, also spelled `:std:ref:`.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["ref"],
    domains: &[Domain::Std],
    external: ExternalPrefix::Accepted,
    doc: "Link a label, showing the title of what it labels.",
};

/// Builds the `InlineNode` for a `:ref:` (or `:std:ref:`) role.
///
/// A leading `!` turns the reference into text that is never looked up, and
/// — as Sphinx's `XRefRole` does it — that text is everything after the `!`,
/// an angle-bracketed target included. Whether the label exists, and the title
/// it shows when no explicit title is written, are decided while rendering.
pub(crate) fn handle_ref_role(text: &MarkedText<'_>) -> InlineNode {
    let content = text.marked();
    if let Some(text) = content.strip_prefix('!') {
        return InlineNode::Reference {
            display: None,
            target: text.to_string(),
            link: false,
            span: None,
            inventory: InventorySelector::Any,
        };
    }
    let (display, target) = split_optional_title(content);
    InlineNode::Reference {
        display,
        target,
        link: true,
        span: None,
        inventory: InventorySelector::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;

    fn reference(display: Option<&str>, target: &str) -> InlineNode {
        InlineNode::Reference {
            display: display.map(ToString::to_string),
            target: target.to_string(),
            link: true,
            span: None,
            inventory: InventorySelector::Any,
        }
    }

    #[test]
    fn test_handle_ref_role_leaves_a_bare_label_untitled() {
        // Given / When
        let node = role_node(":ref:`install`", Domain::Py);

        // Then
        assert_eq!(node, reference(None, "install"));
    }

    #[test]
    fn test_handle_ref_role_splits_an_explicit_title() {
        // Given / When
        let node = role_node(":std:ref:`Setting up <install>`", Domain::Py);

        // Then
        assert_eq!(node, reference(Some("Setting up"), "install"));
    }
}
