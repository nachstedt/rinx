//! The `:term:` role, which links a glossary term.

use rinx_ast::{Domain, InlineNode, InventorySelector};

use crate::explicit_title::split_display_and_target;
use crate::inline::regexes::TERM_ROLE_REGEX;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:term:`, also spelled `:std:term:`.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["term"],
    domains: &[Domain::Std],
    external: ExternalPrefix::Accepted,
    doc: "Link a term of a glossary.",
};

/// Builds the `InlineNode` for a matched `:term:` (or `:std:term:`) role. Whether a glossary
/// defines the term is decided while rendering.
pub(crate) fn handle_term_match(m_str: &str) -> InlineNode {
    let caps = TERM_ROLE_REGEX.captures(m_str).unwrap();
    let (display, term) = split_display_and_target(&caps["content"]);
    InlineNode::TermReference {
        display,
        term,
        span: None,
        inventory: InventorySelector::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_handle_term_match_splits_an_explicit_title_from_the_term() {
        // Given / When
        let bare = handle_term_match(":term:`bytecode`");
        let titled = handle_term_match(":std:term:`compiled code <bytecode>`");

        // Then
        assert_eq!(
            [bare, titled],
            [("bytecode", "bytecode"), ("compiled code", "bytecode")].map(|(display, term)| {
                InlineNode::TermReference {
                    display: display.to_string(),
                    term: term.to_string(),
                    span: None,
                    inventory: InventorySelector::Any,
                }
            })
        );
    }
}
