//! The inline construct a start-string opens, for one the parser found
//! without its end-string — see [`crate::RoleRefusal::UnclosedStartString`].
//!
//! One variant per construct docutils names in its "Inline … start-string
//! without end-string." warning, since each is reported under a code of its
//! own. docutils' inline internal target (`` _`name` ``) has none: this
//! build does not read that construct at all.

use serde::{Deserialize, Serialize};

/// What a `*`, `**`, ``` `` ```, `` ` `` or `|` would have opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartString {
    /// `*`
    Emphasis,
    /// `**`
    Strong,
    /// ``` `` ```
    Literal,
    /// `` ` ``, interpreted text or a phrase reference — the start-string
    /// does not tell them apart.
    Interpreted,
    /// `|`
    Substitution,
}
