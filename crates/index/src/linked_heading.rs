//! A heading as a Markdown link reaches it.

use serde::{Deserialize, Serialize};

/// Where a heading is on its page, and what a link without a text shows for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedHeading {
    /// The `id` a link leads to: the section's or rubric's own, or for a
    /// heading without one its slug.
    pub id: String,
    /// The heading's plain text.
    pub title: String,
}
