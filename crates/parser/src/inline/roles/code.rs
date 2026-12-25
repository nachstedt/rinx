//! `:code:`. The roles a document derives from it with
//! `.. role:: name(code)` are built by [`super::custom`].
//!
//! Flat under `roles/` for the reason `:math:` is: it belongs to no domain.
//! It keeps every character between the backticks — no trimming and no
//! explicit-title split, since `` :code:`a <b>` `` is code, not a title.
//! Escape markers are still present here; `unescape_node` drops them later,
//! taking the display form because Sphinx's `code_role` receives interpreted
//! text rather than a literal's verbatim one.

use rinx_ast::{InlineNode, ResolvedLanguage};

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:code:`. No `:external:` prefix and no domain: it is markup, not a
/// reference. A role *derived* from it by `.. role::` has a name only the
/// document knows, so it has no spec.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["code"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show inline code.",
};

/// Builds the `InlineNode` for a `:code:` role: unhighlighted, with
/// no classes of its own.
pub(crate) fn handle_code_role(text: &MarkedText<'_>) -> InlineNode {
    InlineNode::Code {
        text: text.marked().to_string(),
        language: ResolvedLanguage::None,
        classes: Vec::new(),
        span: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    fn code(text: &str) -> InlineNode {
        InlineNode::Code {
            text: text.to_string(),
            language: ResolvedLanguage::None,
            classes: Vec::new(),
            span: None,
        }
    }

    #[test]
    fn test_handle_code_role_reads_the_text() {
        // Given / When
        let result = role_node(":code:`x = 1`", Domain::Py);

        // Then
        assert_eq!(result, code("x = 1"));
    }

    #[test]
    fn test_handle_code_role_keeps_surrounding_whitespace() {
        // Given code padded inside the backticks
        let result = role_node(":code:` x `", Domain::Py);

        // Then every character between the backticks is content
        assert_eq!(result, code(" x "));
    }

    #[test]
    fn test_handle_code_role_does_not_split_an_angle_bracket_as_a_title() {
        // Given code that looks like an explicit-title override
        let result = role_node(":code:`a <b>`", Domain::Py);

        // Then the whole thing is code
        assert_eq!(result, code("a <b>"));
    }
}
