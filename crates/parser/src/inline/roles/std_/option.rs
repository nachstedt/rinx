use rinx_ast::{Domain, InlineNode};

use crate::explicit_title::split_display_and_target;
use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// `:option:`, also spelled `:std:option:`.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["option"],
    domains: &[Domain::Std],
    external: ExternalPrefix::Accepted,
    doc: "Reference a command-line option of a program.",
};

/// Builds the `InlineNode` for an `:option:` (or `:std:option:`)
/// role. Unlike the `py`/`c` domain-object roles, `:option:` does no per-domain resolution —
/// there is only one `std`-domain object type it can mean.
pub(crate) fn handle_option_role(text: &MarkedText<'_>) -> InlineNode {
    let (display, target) = split_display_and_target(text.marked());
    InlineNode::OptionReference {
        display,
        target,
        span: None,
        inventory: rinx_ast::InventorySelector::Any,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::test_support::role_node;

    #[test]
    fn test_handle_option_role_basic() {
        let result = role_node(":option:`-m`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::OptionReference {
                display: "-m".to_string(),
                target: "-m".to_string(),
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
    #[test]
    fn test_handle_option_role_explicit_title_splits_display_from_target() {
        let result = role_node(":option:`the module flag <-m>`", Domain::Py);
        assert_eq!(
            result,
            InlineNode::OptionReference {
                display: "the module flag".to_string(),
                target: "-m".to_string(),
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }
        );
    }
}
