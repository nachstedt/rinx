//! The `:program:` role, which shows the name of a program.

use rinx_ast::InlineNode;

use crate::inline::escapes::MarkedText;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["program"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show the name of a program.",
};

/// Builds the `InlineNode` for a `:program:` role.
pub(crate) fn handle_program_role(text: &MarkedText<'_>) -> InlineNode {
    InlineNode::Program(text.marked().to_string())
}
