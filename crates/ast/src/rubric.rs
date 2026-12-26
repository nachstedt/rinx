//! The `.. rubric::` node: a heading that is no section.
//!
//! docutils' directive, with the `:heading-level:` Sphinx adds to it. Being no
//! section, it may stand anywhere a paragraph may, and neither a table of
//! contents nor the section numbers know of it.

use serde::{Deserialize, Serialize};

use crate::heading_slug::HeadingSlug;
use crate::inline_node::InlineNode;
use crate::named::Named;
use crate::span::Span;
use crate::target_name::TargetName;

/// A `:heading-level:` value: which of HTML's six headings a rubric is
/// written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RubricLevel {
    /// `1`.
    One,
    /// `2`.
    Two,
    /// `3`.
    Three,
    /// `4`.
    Four,
    /// `5`.
    Five,
    /// `6`.
    Six,
}

impl RubricLevel {
    /// Every level, the highest first.
    pub const ALL: &'static [Self] = &[
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
    ];

    /// The number this level is written as.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
            Self::Three => "3",
            Self::Four => "4",
            Self::Five => "5",
            Self::Six => "6",
        }
    }

    /// Reads a `:heading-level:` value, or `None` when it is no level.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let written = value.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|level| level.as_str() == written)
    }
}

/// A `.. rubric::`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rubric {
    /// The directive's argument.
    pub title: Vec<InlineNode>,
    /// `:heading-level:` — `None` renders a paragraph, not a heading.
    pub heading_level: Option<RubricLevel>,
    /// `:class:`.
    pub classes: Vec<String>,
    /// `:name:` — makes the rubric a `:ref:` target.
    pub name: Option<Named<TargetName>>,
    /// What the title is called, for a heading of Markdown that starts no
    /// section: its anchor is made of it, as a section's is. A directive has
    /// none, and no anchor but that of its `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit_name: Option<String>,
    /// What a link names such a heading by, as a section's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<HeadingSlug>,
    /// Where the directive was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_reads_every_level_as_it_is_written() {
        // Given / When / Then
        for level in RubricLevel::ALL {
            assert_eq!(RubricLevel::parse(level.as_str()), Some(*level));
        }
        assert_eq!(RubricLevel::parse(" 3 "), Some(RubricLevel::Three));
    }

    #[test]
    fn test_parse_refuses_what_is_no_level() {
        // Given / When / Then
        for written in ["0", "7", "two", "", "03"] {
            assert_eq!(RubricLevel::parse(written), None, "{written:?}");
        }
    }
}
