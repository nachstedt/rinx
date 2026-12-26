//! `:sub:`/`:subscript:` and `:sup:`/`:superscript:`, docutils' generic roles
//! for text set below or above the line.
//!
//! Flat under `roles/` for the reason `:math:` is: they belong to no domain.
//! Their content is plain text, as docutils gives a generic role — no nested
//! markup and no explicit-title split, so `` :sup:`a <b>` `` is that text.
//! Unlike `:code:` it is prose, though, so `typeset_node` applies smart
//! typography to it later, as it does to emphasis. Escape markers are still
//! present here, too; `unescape_node` drops them.

use rinx_ast::{InlineNode, ScriptPosition};

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:sub:`/`:subscript:` and `:sup:`/`:superscript:`: one spec, since they
/// are one construct whose name says which side of the line. No
/// `:external:` prefix and no domain: they are markup, not a reference.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["sub", "subscript", "sup", "superscript"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show text as a subscript or superscript.",
};

/// The node a script role — built in or derived with `.. role::` — shows
/// `text` as.
pub(crate) fn script_node(
    position: ScriptPosition,
    text: &MarkedText<'_>,
    classes: Vec<String>,
) -> InlineNode {
    InlineNode::Script {
        position,
        text: text.marked().to_string(),
        classes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;
    use rinx_ast::Domain;

    fn script(position: ScriptPosition, text: &str) -> InlineNode {
        InlineNode::Script {
            position,
            text: text.to_string(),
            classes: Vec::new(),
        }
    }

    #[test]
    fn test_handle_script_role_reads_every_spelling() {
        // Given / When / Then
        assert_eq!(
            role_node(":sub:`2`", Domain::Py),
            script(ScriptPosition::Subscript, "2")
        );
        assert_eq!(
            role_node(":subscript:`2`", Domain::Py),
            script(ScriptPosition::Subscript, "2")
        );
        assert_eq!(
            role_node(":sup:`2`", Domain::Py),
            script(ScriptPosition::Superscript, "2")
        );
        assert_eq!(
            role_node(":superscript:`2`", Domain::Py),
            script(ScriptPosition::Superscript, "2")
        );
    }

    #[test]
    fn test_handle_script_role_keeps_surrounding_whitespace() {
        // Given text padded inside the backticks
        let result = role_node(":sup:` th `", Domain::Py);

        // Then every character between the backticks is content
        assert_eq!(result, script(ScriptPosition::Superscript, " th "));
    }

    #[test]
    fn test_handle_script_role_does_not_split_an_angle_bracket_as_a_title() {
        // Given text that looks like an explicit-title override
        let result = role_node(":sub:`a <b>`", Domain::Py);

        // Then the whole thing is the text
        assert_eq!(result, script(ScriptPosition::Subscript, "a <b>"));
    }

    #[test]
    fn test_script_node_keeps_the_classes() {
        // Given / When
        let result = script_node(
            ScriptPosition::Subscript,
            &MarkedText::verbatim("2"),
            vec!["chem".to_string()],
        );

        // Then
        assert_eq!(
            result,
            InlineNode::Script {
                position: ScriptPosition::Subscript,
                text: "2".to_string(),
                classes: vec!["chem".to_string()],
            }
        );
    }
}
