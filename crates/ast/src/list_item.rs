use serde::{Deserialize, Serialize};

use crate::block_id::BlockId;
use crate::node::Node;

/// The box to check off that an item of a Markdown list starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkbox {
    pub is_checked: bool,
    /// Whether a reader can check it off, which nothing remembers.
    pub is_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    /// Drawn at the start of the paragraph that comes first. Only Markdown
    /// writes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkbox: Option<Checkbox>,
    pub nodes: Vec<Node>,
    /// The item's lines, bullet or enumerator included, as the parse's
    /// source map records them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<BlockId>,
}
