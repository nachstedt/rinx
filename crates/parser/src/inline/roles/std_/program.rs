//! The `:program:` role, which shows the name of a program.

use rinx_ast::InlineNode;

use crate::inline::backquotes::backquoted_text;
use crate::inline::roles::spec::{ExternalPrefix, RoleSpec};

/// The role this module reads, as the role table lists it.
pub(crate) const SPEC: RoleSpec = RoleSpec {
    names: &["program"],
    domains: &[],
    external: ExternalPrefix::Unread,
    doc: "Show the name of a program.",
};

/// Builds the `InlineNode` for a matched `:program:` role.
pub(crate) fn handle_program_match(m_str: &str) -> InlineNode {
    InlineNode::Program(backquoted_text(m_str).to_string())
}
