//! docutils' `:rfc-reference:` role, which links an RFC and nothing more —
//! no index entry and no title, though unlike `:pep-reference:` a `#`
//! section is allowed.
//!
//! Flat under `roles/` beside `pep_reference.rs`, its PEP counterpart. The
//! number is the whole of what can be wrong, so it is all this handler
//! checks; the URL is built while rendering, from the same `rfc_base_url`
//! `:rfc:` uses.

use rinx_ast::{DocutilsRfcNumber, InlineNode, RoleRefusal};

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// docutils' `:rfc-reference:`, `:rfc:`'s plain sibling, for the same reason
/// without a prefix or a domain.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["rfc-reference"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Link an RFC by its number, without indexing it.",
};

/// Builds the `InlineNode` for an `:rfc-reference:` role.
///
/// The target is unescaped first, as docutils does before splitting off the
/// section and handing the rest to `int()`: there is no `Title <2822>` form,
/// so such a target is refused like any other text whose number is not at
/// least 1, and becomes an [`InlineNode::RefusedRole`] showing the role's
/// source.
pub(crate) fn handle_rfc_reference_role(
    text: &MarkedText<'_>,
    source: &MarkedText<'_>,
) -> InlineNode {
    let target = text.unescaped();
    match DocutilsRfcNumber::parse(&target) {
        Ok(number) => InlineNode::DocutilsRfcReference { number, span: None },
        Err(_) => InlineNode::RefusedRole {
            text: source.marked().to_string(),
            refusal: RoleRefusal::DocutilsRfcNumber { target },
            span: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    fn refused(text: &str, target: &str) -> InlineNode {
        InlineNode::RefusedRole {
            text: text.to_string(),
            refusal: RoleRefusal::DocutilsRfcNumber {
                target: target.to_string(),
            },
            span: None,
        }
    }

    #[test]
    fn test_handle_rfc_reference_role_reads_a_number_and_a_section() {
        // Given / When
        let node = role_node(":rfc-reference:`2822#section-3`", Domain::Py);

        // Then
        assert_eq!(
            node,
            InlineNode::DocutilsRfcReference {
                number: DocutilsRfcNumber::parse("2822#section-3").unwrap(),
                span: None,
            }
        );
    }

    #[test]
    fn test_handle_rfc_reference_role_refuses_an_explicit_title() {
        // Given / When
        let node = role_node(":rfc-reference:`Mail <2822>`", Domain::Py);

        // Then
        assert_eq!(node, refused(":rfc-reference:`Mail <2822>`", "Mail <2822>"));
    }

    #[test]
    fn test_handle_rfc_reference_role_refuses_zero() {
        // Given / When
        let node = role_node(":rfc-reference:`0`", Domain::Py);

        // Then
        assert_eq!(node, refused(":rfc-reference:`0`", "0"));
    }
}
