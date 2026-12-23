use serde::{Deserialize, Serialize};

use crate::block_id::BlockId;
use crate::inline_node::InlineNode;
use crate::node::Node;

/// A single `term` / indented-definition entry in a generic RST definition list.
///
/// Unlike in a [`GlossaryEntry`](crate::glossary_entry::GlossaryEntry), the
/// term has no name to be looked up by, and there is exactly one per entry
/// (glossary's "multiple terms share one definition" quirk is
/// glossary-specific and not modeled here).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionListItem {
    pub term: Vec<InlineNode>,
    pub definition: Vec<Node>,
    /// The term's and definition's lines, as the parse's source map
    /// records them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<BlockId>,
}
