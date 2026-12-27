//! The `:term:` role, which links a glossary term.

use rinx_ast::{Domain, InlineNode, InventorySelector};

use crate::explicit_title::split_unless_unlinked;
use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:term:`, also spelled `:std:term:`.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["term"],
    domains: &[Domain::Std],
    external: ExternalPrefix::Accepted,
    doc: "Link a term of a glossary.",
};

/// Builds the `InlineNode` for a `:term:` (or `:std:term:`) role. A leading `!`
/// is read by [`split_unless_unlinked`]. Whether a glossary defines the term is
/// decided while rendering.
pub(crate) fn handle_term_role(text: &MarkedText<'_>) -> InlineNode {
    let (display, term, link) = split_unless_unlinked(text.marked());
    InlineNode::TermReference {
        display,
        term,
        link,
        span: None,
        inventory: InventorySelector::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;

    #[test]
    fn test_handle_term_role_splits_an_explicit_title_from_the_term() {
        // Given / When
        let bare = role_node(":term:`bytecode`", Domain::Py);
        let titled = role_node(":std:term:`compiled code <bytecode>`", Domain::Py);

        // Then
        assert_eq!(
            [bare, titled],
            [("bytecode", "bytecode"), ("compiled code", "bytecode")].map(|(display, term)| {
                InlineNode::TermReference {
                    display: display.to_string(),
                    term: term.to_string(),
                    link: true,
                    span: None,
                    inventory: InventorySelector::Any,
                }
            })
        );
    }
}
