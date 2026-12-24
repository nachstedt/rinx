//! What the page tests share.

use super::*;

/// A sidebar of one toctree without a caption.
pub(super) fn uncaptioned(entries: Vec<ResolvedNavEntry>) -> Vec<SidebarGroup> {
    vec![SidebarGroup {
        caption: None,
        entries,
    }]
}
