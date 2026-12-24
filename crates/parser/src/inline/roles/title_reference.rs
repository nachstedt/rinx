//! `:title-reference:`, also spelled `:title:` and `:t:` — docutils' generic
//! role for the title of a work, and the role interpreted text written without
//! one gets unless a `.. default-role::` says otherwise.
//!
//! Flat under `roles/` for the reason `:sub:` is: it belongs to no domain. Its
//! content is plain text, as docutils gives a generic role, and prose, so
//! `typeset_node` applies smart typography to it later. Escape markers are
//! still present here, too; `unescape_node` drops them.

use rinx_ast::InlineNode;

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:title-reference:`, also spelled `:title:` and `:t:`. No `:external:`
/// prefix and no domain: it is markup, not a reference.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["title-reference", "title", "t"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show the title of a work, in italics.",
};

/// The node a title — written with its role or as bare interpreted text —
/// shows `text` as.
pub(crate) fn handle_title_reference_role(text: &MarkedText<'_>) -> InlineNode {
    InlineNode::TitleReference(text.marked().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    #[test]
    fn test_handle_title_reference_role_reads_every_spelling() {
        // Given / When / Then
        for role in [":title-reference:`Dune`", ":title:`Dune`", ":t:`Dune`"] {
            assert_eq!(
                role_node(role, Domain::Py),
                InlineNode::TitleReference("Dune".to_string()),
                "{role}"
            );
        }
    }
}
