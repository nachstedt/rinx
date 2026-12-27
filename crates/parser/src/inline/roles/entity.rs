//! The inline roles a schema declares, plus the built-in `:entity:`.
//!
//! Unlike every other role in this crate, these have no fixed spelling: a
//! project names them. Whether a name is one is decided against the schema, by
//! [`resolve_role`](crate::inline::role_invocation::resolve_role), which keeps
//! the role table static.
//!
//! A role is never required for an entity to be linkable: every entity
//! registers an ordinary target name, so `:ref:` reaches one regardless. What a
//! declared role adds is the type check on the link, and the spelling an
//! existing sphinx-needs project already writes.

use rinx_ast::InlineNode;

use crate::explicit_title::split_unless_unlinked;
use crate::inline::escapes::MarkedText;

/// Builds the entity reference of the role the schema declares as `role`,
/// whatever letter case it was written in.
///
/// Whether the entity exists, and is of a type the role accepts, is a
/// render-time question. A leading `!` is read by [`split_unless_unlinked`], as
/// sphinx-needs' roles, which are `XRefRole`s, read it.
pub(in crate::inline) fn handle_entity_role(role: String, text: &MarkedText<'_>) -> InlineNode {
    let (display, target, link) = split_unless_unlinked(text.marked());
    InlineNode::EntityReference {
        role,
        target,
        display,
        link,
        span: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(display: &str, target: &str) -> InlineNode {
        InlineNode::EntityReference {
            role: "req".to_string(),
            target: target.to_string(),
            display: display.to_string(),
            link: true,
            span: None,
        }
    }

    #[test]
    fn test_handle_entity_role_shows_a_bare_id_as_written() {
        // Given / When
        let node = handle_entity_role("req".to_string(), &MarkedText::verbatim("REQ_001"));

        // Then
        assert_eq!(node, reference("REQ_001", "REQ_001"));
    }

    #[test]
    fn test_handle_entity_role_splits_display_from_target() {
        // Given / When
        let node = handle_entity_role(
            "req".to_string(),
            &MarkedText::verbatim("the boot rule <REQ_001>"),
        );

        // Then
        assert_eq!(node, reference("the boot rule", "REQ_001"));
    }
}
