//! The level of each section title of a document.
//!
//! State a parse hands to every block parser, because whatever may hold a
//! title — an included file, an `.. if-builder::` — goes on counting where the
//! text around it stopped.

use crate::context::SectionTitles;
use crate::headings::Adornment;

/// The section titles read so far, as far as the level of the next one
/// depends on them.
#[derive(Debug, Default)]
pub(crate) struct SectionLevels {
    /// The adornments of reStructuredText titles, in the order they first
    /// occur, which is all that says how deep each lies.
    adornments: Vec<Adornment>,
}

impl SectionLevels {
    /// The level of a title drawn with `adornment`, which is the next deeper
    /// one when it is new. `titles` says whether a title may stand here.
    ///
    /// A title where none may stand still gets a level to render with, but must
    /// not claim one for the document: its style would otherwise shift every
    /// later top-level heading a level deeper.
    pub(crate) fn of_adorned(&mut self, adornment: Adornment, titles: SectionTitles) -> u8 {
        let known = self.adornments.iter().position(|&seen| seen == adornment);
        if known.is_none() && titles == SectionTitles::Allowed {
            self.adornments.push(adornment);
            return as_level(self.adornments.len());
        }
        as_level(known.unwrap_or(self.adornments.len()) + 1)
    }
}

/// `depth` as a level. No document nests 255 sections; saturating keeps that a
/// non-question rather than a cast that could wrap.
fn as_level(depth: usize) -> u8 {
    u8::try_from(depth).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headings::AdornmentStyle;

    const fn underlined(character: char) -> Adornment {
        Adornment {
            character,
            style: AdornmentStyle::Underline,
        }
    }

    #[test]
    fn test_of_adorned_registers_a_new_style_only_where_titles_are_allowed() {
        // Given
        let (top, other) = (underlined('='), underlined('-'));
        let mut levels = SectionLevels::default();
        levels.of_adorned(top, SectionTitles::Allowed);

        // When
        let forbidden = levels.of_adorned(other, SectionTitles::Forbidden);
        let known = levels.of_adorned(top, SectionTitles::Forbidden);
        let third = levels.of_adorned(underlined('~'), SectionTitles::Allowed);
        let allowed = levels.of_adorned(other, SectionTitles::Allowed);

        // Then
        assert_eq!((forbidden, known, third, allowed), (2, 1, 2, 3));
        assert_eq!(levels.adornments, [top, underlined('~'), other]);
    }

    #[test]
    fn test_as_level_stops_at_the_deepest() {
        // Given / When / Then
        assert_eq!([1, 255, 256].map(as_level), [1, 255, 255]);
    }
}
