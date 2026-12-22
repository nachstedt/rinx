//! Where an image sits relative to the text around it.
//!
//! docutils names six alignments: three horizontal (`left`/`center`/`right`),
//! valid on a block-level `.. image::`/`.. figure::`, and three vertical
//! (`top`/`middle`/`bottom`), valid only on an image inside a substitution
//! definition, where the image is inline and there is a text baseline to
//! align to. A `.. figure::` is always a block, so it takes the horizontal
//! three alone.
//!
//! All six are variants of one enum because [`Self::css_class`] treats them
//! identically — docutils' own HTML writer emits `align-<value>` for any of
//! the six and leaves the stylesheet to interpret `align-top` as a
//! `vertical-align`, not a float. What differs by context is which names are
//! valid: [`ImageAlign::parse`] reads the horizontal three of a block, and
//! [`ImageAlign::parse_vertical`] the vertical three of a substitution.
use std::fmt;

use serde::{Deserialize, Serialize};

/// The alignment an `.. image::`/`.. figure::` (horizontal) or a
/// substitution-definition image (vertical) may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageAlign {
    Left,
    Center,
    Right,
    /// Valid only inside a substitution definition.
    Top,
    /// Valid only inside a substitution definition.
    Middle,
    /// Valid only inside a substitution definition.
    Bottom,
}

impl ImageAlign {
    /// The three alignments a block-level `.. image::`/`.. figure::` accepts,
    /// in docutils' own declaration order.
    pub const HORIZONTAL: &'static [Self] = &[Self::Left, Self::Center, Self::Right];

    /// The three alignments valid only inside a substitution definition, in
    /// docutils' own declaration order.
    pub const VERTICAL: &'static [Self] = &[Self::Top, Self::Middle, Self::Bottom];

    /// The name this alignment is written as, which is also the suffix of the
    /// `align-*` CSS class docutils' HTML writer emits for it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::Top => "top",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
        }
    }

    /// Reads an `:align:` value for a block-level image, ignoring case and
    /// surrounding whitespace.
    ///
    /// Returns `None` for anything else, the three vertical names included:
    /// [`Self::parse_vertical`] reads those.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Self::parse_from(raw, Self::HORIZONTAL)
    }

    /// Reads an `:align:` value for an image inside a substitution
    /// definition, where only the vertical three are valid, ignoring case and
    /// surrounding whitespace.
    #[must_use]
    pub fn parse_vertical(raw: &str) -> Option<Self> {
        Self::parse_from(raw, Self::VERTICAL)
    }

    fn parse_from(raw: &str, candidates: &[Self]) -> Option<Self> {
        let normalized = raw.trim().to_lowercase();
        candidates
            .iter()
            .copied()
            .find(|align| align.as_str() == normalized)
    }

    /// The `align-*` CSS class for this alignment.
    #[must_use]
    pub fn css_class(self) -> String {
        format!("align-{}", self.as_str())
    }
}

impl fmt::Display for ImageAlign {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_reads_every_horizontal_alignment() {
        for align in ImageAlign::HORIZONTAL {
            // Given
            let raw = align.as_str();

            // When
            let parsed = ImageAlign::parse(raw);

            // Then
            assert_eq!(parsed, Some(*align));
        }
    }

    #[test]
    fn test_parse_ignores_case_and_whitespace() {
        // Given
        let raw = "  CENTER  ";

        // When
        let parsed = ImageAlign::parse(raw);

        // Then
        assert_eq!(parsed, Some(ImageAlign::Center));
    }

    #[test]
    fn test_parse_rejects_a_vertical_alignment() {
        // Given — valid in docutils only inside a substitution definition
        let raw = "middle";

        // When
        let parsed = ImageAlign::parse(raw);

        // Then
        assert_eq!(parsed, None);
    }

    #[test]
    fn test_parse_rejects_an_unknown_name() {
        // Given
        let raw = "sideways";

        // When
        let parsed = ImageAlign::parse(raw);

        // Then
        assert_eq!(parsed, None);
    }

    #[test]
    fn test_parse_vertical_reads_every_vertical_alignment() {
        for align in ImageAlign::VERTICAL {
            // Given — only valid inside a substitution definition
            let raw = align.as_str();

            // When
            let parsed = ImageAlign::parse_vertical(raw);

            // Then
            assert_eq!(parsed, Some(*align));
        }
    }

    #[test]
    fn test_parse_vertical_ignores_case_and_whitespace() {
        // Given
        let raw = "  Top  ";

        // When
        let parsed = ImageAlign::parse_vertical(raw);

        // Then
        assert_eq!(parsed, Some(ImageAlign::Top));
    }

    #[test]
    fn test_parse_vertical_rejects_a_horizontal_alignment() {
        for align in ImageAlign::HORIZONTAL {
            // Given / When / Then
            assert_eq!(ImageAlign::parse_vertical(align.as_str()), None);
        }
    }

    #[test]
    fn test_parse_vertical_rejects_an_unknown_name() {
        // Given
        let raw = "sideways";

        // When
        let parsed = ImageAlign::parse_vertical(raw);

        // Then
        assert_eq!(parsed, None);
    }

    #[test]
    fn test_css_class_is_the_docutils_align_class() {
        // Given
        let align = ImageAlign::Right;

        // When
        let class = align.css_class();

        // Then
        assert_eq!(class, "align-right");
    }

    #[test]
    fn test_css_class_works_for_a_vertical_alignment_too() {
        // Given
        let align = ImageAlign::Top;

        // When
        let class = align.css_class();

        // Then
        assert_eq!(class, "align-top");
    }

    #[test]
    fn test_display_matches_the_written_name() {
        // Given / When / Then
        assert_eq!(ImageAlign::Left.to_string(), "left");
    }

    #[test]
    fn test_serialization_round_trips() {
        // Given
        let align = ImageAlign::Center;

        // When
        let json = serde_json::to_string(&align).expect("should serialize");
        let restored: ImageAlign = serde_json::from_str(&json).expect("should deserialize");

        // Then
        assert_eq!(restored, align);
    }

    #[test]
    fn test_vertical_alignment_serialization_round_trips() {
        // Given
        let align = ImageAlign::Bottom;

        // When
        let json = serde_json::to_string(&align).expect("should serialize");
        let restored: ImageAlign = serde_json::from_str(&json).expect("should deserialize");

        // Then
        assert_eq!(restored, align);
    }
}
