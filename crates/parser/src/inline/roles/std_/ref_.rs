//! The `:ref:` role, which links a label. Named with a trailing underscore,
//! `ref` being a keyword.

use rinx_ast::{Domain, InlineNode, InventorySelector};

use crate::explicit_title::split_optional_title;
use crate::inline::regexes::REF_REGEX;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:ref:`, also spelled `:std:ref:`.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["ref"],
    domains: &[Domain::Std],
    external: ExternalPrefix::Accepted,
    doc: "Link a label, showing the title of what it labels.",
};

/// Builds the `InlineNode` for a matched `:ref:` (or `:std:ref:`) role.
/// Whether the label exists, and the title it shows when no explicit title is written, are
/// decided while rendering.
pub(crate) fn handle_ref_match(m_str: &str) -> InlineNode {
    let caps = REF_REGEX.captures(m_str).unwrap();
    let (display, target) = split_optional_title(&caps["target"]);
    InlineNode::Reference {
        display,
        target,
        span: None,
        inventory: InventorySelector::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(display: Option<&str>, target: &str) -> InlineNode {
        InlineNode::Reference {
            display: display.map(ToString::to_string),
            target: target.to_string(),
            span: None,
            inventory: InventorySelector::Any,
        }
    }

    #[test]
    fn test_handle_ref_match_leaves_a_bare_label_untitled() {
        // Given / When
        let node = handle_ref_match(":ref:`install`");

        // Then
        assert_eq!(node, reference(None, "install"));
    }

    #[test]
    fn test_handle_ref_match_splits_an_explicit_title() {
        // Given / When
        let node = handle_ref_match(":std:ref:`Setting up <install>`");

        // Then
        assert_eq!(node, reference(Some("Setting up"), "install"));
    }
}
