//! The two math roles: `:math:`, which holds LaTeX, and `:eq:`, which
//! references a labeled `.. math::` by its equation number.
//!
//! They sit flat under `roles/` rather than in a domain subdirectory because
//! neither belongs to a domain — Sphinx's `math` roles are available in every
//! document regardless of `default_domain`, so neither handler takes one.
//!
//! Both are deliberately the *simplest* possible handlers: neither splits an
//! explicit title. `:math:` cannot, because its content is LaTeX and
//! `` :math:`a <b>` `` is an inequality, not a display-text override; `:eq:`
//! cannot, because the text it displays is the equation's number, which no
//! single document knows until the project index is merged.

use rinx_ast::InlineNode;

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:math:`, as the role table lists it.
pub(crate) const MATH_SPEC: RoleSpec = RoleSpec {
    names: &["math"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show inline LaTeX math.",
};

/// `:eq:`, as the role table lists it.
pub(crate) const EQ_SPEC: RoleSpec = RoleSpec {
    names: &["eq"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Reference a labelled equation by its number.",
};

/// Builds the `InlineNode` for a `:math:` role.
///
/// The LaTeX is taken verbatim — no trimming, no title split — because every
/// character between the backticks is content. Escape markers are still
/// present at this point and are turned back into backslashes later, by
/// `unescape_node`'s verbatim branch.
pub(crate) fn handle_math_role(text: &MarkedText<'_>) -> InlineNode {
    InlineNode::Math {
        latex: text.marked().to_string(),
        display: false,
        span: None,
    }
}

/// Builds the `InlineNode` for an `:eq:` role.
///
/// The label *is* trimmed, unlike `:math:`'s LaTeX: it is an identifier being
/// looked up, not content, and surrounding whitespace would silently break the
/// lookup. A leading `!` makes the rest text that is shown as written and never
/// looked up, as in Sphinx's `XRefRole`.
pub(crate) fn handle_eq_role(text: &MarkedText<'_>) -> InlineNode {
    let content = text.marked();
    let (label, link) = match content.strip_prefix('!') {
        Some(text) => (text, false),
        None => (content.trim(), true),
    };
    InlineNode::EquationReference {
        label: label.to_string(),
        link,
        span: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    #[test]
    fn test_handle_math_role_keeps_latex_verbatim() {
        // Given / When
        let result = role_node(r":math:`a^2 + b^2 = c^2`", Domain::Py);

        // Then
        assert_eq!(
            result,
            InlineNode::Math {
                latex: r"a^2 + b^2 = c^2".to_string(),
                display: false,
                span: None,
            }
        );
    }

    #[test]
    fn test_math_is_stored_without_the_field_only_markdown_sets() {
        // Given
        let result = role_node(":math:`x`", Domain::Py);

        // When
        let stored = serde_json::to_string(&result).expect("a node serializes");

        // Then
        assert!(stored.contains("latex"), "{stored}");
        assert!(!stored.contains("display"), "{stored}");
    }

    #[test]
    fn test_handle_math_role_does_not_split_an_angle_bracket_as_a_title() {
        // Given LaTeX that looks like an explicit-title override but is an
        // inequality
        let result = role_node(r":math:`a <b>`", Domain::Py);

        // Then the whole thing is kept as LaTeX
        assert_eq!(
            result,
            InlineNode::Math {
                latex: r"a <b>".to_string(),
                display: false,
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_math_role_keeps_surrounding_whitespace() {
        // Given LaTeX padded inside the backticks
        let result = role_node(r":math:` x `", Domain::Py);

        // Then it is preserved, since every character between backticks is content
        assert_eq!(
            result,
            InlineNode::Math {
                latex: r" x ".to_string(),
                display: false,
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_eq_role_reads_the_label() {
        // Given / When
        let result = role_node(":eq:`euler`", Domain::Py);

        // Then
        assert_eq!(
            result,
            InlineNode::EquationReference {
                label: "euler".to_string(),
                link: true,
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_eq_role_trims_the_label() {
        // Given a label written with padding
        let result = role_node(":eq:` euler `", Domain::Py);

        // Then the lookup key is trimmed
        assert_eq!(
            result,
            InlineNode::EquationReference {
                label: "euler".to_string(),
                link: true,
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_eq_role_keeps_an_unlinked_text_as_written() {
        // Given a `!`, and what looks like a title
        let result = role_node(":eq:`! Energy <euler>`", Domain::Py);

        // Then nothing is trimmed or split, since it is shown
        assert_eq!(
            result,
            InlineNode::EquationReference {
                label: " Energy <euler>".to_string(),
                link: false,
                span: None,
            }
        );
    }
}
