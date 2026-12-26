//! The level of each section title of a document.
//!
//! State a parse hands to every block parser, because whatever may hold a
//! title — an included file, an `.. if-builder::` — goes on counting where the
//! text around it stopped.

use crate::context::SectionTitles;
use crate::headings::Adornment;

/// The section titles read so far, as far as the level of the next one
/// depends on them.
#[derive(Debug, Clone, Default)]
pub(crate) struct SectionLevels {
    /// The adornments of reStructuredText titles, in the order they first
    /// occur, which is all that says how deep each lies.
    adornments: Vec<Adornment>,
    /// The number of `#` of each Markdown heading whose section is open, the
    /// outermost first. It grows from one to the next.
    open_signs: Vec<u8>,
    /// The level of the last title that may stand where it does, which is the
    /// section open now; that around all of these before the first.
    open: usize,
    /// The level of the section around all of these, 0 for a document's own.
    around: usize,
    /// The number of `#` of that section's heading, 0 without one.
    around_signs: u8,
}

/// The level of a Markdown heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MarkdownLevel {
    /// How deep its section lies, 1 at the top.
    pub(crate) level: u8,
    /// The number of `#` of the heading it is directly below, 0 at the top.
    pub(crate) parent_signs: u8,
}

impl SectionLevels {
    /// The levels of a text inside the section that is open now, whose
    /// first title lies one below that: its titles neither know those read here
    /// nor become known to them.
    pub(crate) fn inside_open_section(&self) -> Self {
        Self {
            around_signs: self.parent_signs(),
            ..self.of_other_document()
        }
    }

    /// [`Self::inside_open_section`] for a text that is a document of its own,
    /// so that its Markdown headings are expected to start with a single `#`.
    pub(crate) fn of_other_document(&self) -> Self {
        Self {
            open: self.open,
            around: self.open,
            ..Self::default()
        }
    }

    /// The level of the section that goes on behind a text read with `inside`,
    /// which these were around; `None` when no deeper one is open at its end.
    pub(crate) fn open_again_after(&self, inside: &Self) -> Option<u8> {
        (inside.open > self.open).then(|| as_level(self.open))
    }

    /// Reads a text with `read` whose sections end with it, so that the one open
    /// before is open again. The adornments in it stay known.
    pub(crate) fn within_open_section<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let open = self.open;
        let result = read(self);
        self.open = open;
        result
    }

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
        }
        let depth = known.unwrap_or_else(|| {
            self.adornments.len() - usize::from(titles == SectionTitles::Allowed)
        });
        let level = self.around + depth + 1;
        if titles == SectionTitles::Allowed {
            self.open = level;
        }
        as_level(level)
    }

    /// The level of a Markdown heading of `signs` times `#`, whose section ends
    /// every one that has as many or more.
    ///
    /// It is a depth and not that number: after `# A`, both `## B` and `### B`
    /// lie at level 2. Only for a heading that starts a section.
    pub(crate) fn of_markdown(&mut self, signs: u8) -> MarkdownLevel {
        while self.open_signs.last().is_some_and(|&open| open >= signs) {
            self.open_signs.pop();
        }
        let parent_signs = self.parent_signs();
        self.open_signs.push(signs);
        self.open = self.around + self.open_signs.len();
        MarkdownLevel {
            level: as_level(self.open),
            parent_signs,
        }
    }

    /// The number of `#` of the innermost heading whose section is open.
    fn parent_signs(&self) -> u8 {
        self.open_signs.last().copied().unwrap_or(self.around_signs)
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
    fn test_of_markdown_counts_the_open_sections_and_not_the_signs() {
        // Given
        let mut levels = SectionLevels::default();

        // When
        let found = [3, 1, 3, 3, 2, 6, 1].map(|signs| {
            let MarkdownLevel {
                level,
                parent_signs,
            } = levels.of_markdown(signs);
            (level, parent_signs)
        });

        // Then
        assert_eq!(
            found,
            [(1, 0), (1, 0), (2, 1), (2, 1), (2, 1), (3, 2), (1, 0)]
        );
    }

    #[test]
    fn test_inside_open_section_counts_from_the_section_around() {
        // Given a page at its second level
        let mut levels = SectionLevels::default();
        levels.of_markdown(1);
        levels.of_markdown(2);

        // When
        let mut inside = levels.inside_open_section();
        let adorned = inside.of_adorned(underlined('='), SectionTitles::Allowed);
        let unknown = inside.of_adorned(underlined('-'), SectionTitles::Forbidden);
        let mut deeper = levels.inside_open_section();
        let first = deeper.of_markdown(3);
        let deepest = deeper.inside_open_section().of_markdown(1).level;

        // Then
        assert_eq!((adorned, unknown, first.level, deepest), (3, 4, 3, 4));
        assert_eq!(first.parent_signs, 2, "that of the page's section");
        assert_eq!(levels.of_markdown(2).level, 2);
    }

    #[test]
    fn test_open_again_after_is_the_section_a_text_left_one_open_in() {
        // Given a page at its second level
        let mut levels = SectionLevels::default();
        levels.of_markdown(1);
        levels.of_markdown(2);

        // When
        let mut inside = levels.of_other_document();
        let before = levels.open_again_after(&inside);
        inside.of_markdown(1);
        inside.of_markdown(2);

        // Then
        assert_eq!(before, None, "no heading in it yet");
        assert_eq!(levels.open_again_after(&inside), Some(2));
        let top = SectionLevels::default();
        assert_eq!(top.open_again_after(&inside), Some(0));
    }

    #[test]
    fn test_of_other_document_counts_from_the_last_title_of_either_format() {
        // Given
        let mut rst = SectionLevels::default();
        rst.of_adorned(underlined('='), SectionTitles::Allowed);
        rst.of_adorned(underlined('-'), SectionTitles::Allowed);
        rst.of_adorned(underlined('~'), SectionTitles::Forbidden);
        let mut markdown = SectionLevels::default();
        markdown.of_markdown(2);
        markdown.of_markdown(3);

        for levels in [rst, markdown] {
            // When
            let mut other = levels.of_other_document();
            let first = other.of_markdown(1);
            let nested = other.of_other_document().of_markdown(1).level;

            // Then
            assert_eq!((first.level, first.parent_signs, nested), (3, 0, 4));
        }
    }

    #[test]
    fn test_within_open_section_opens_the_section_again_but_keeps_the_styles() {
        // Given
        let mut levels = SectionLevels::default();
        levels.of_adorned(underlined('='), SectionTitles::Allowed);

        // When
        let inner = levels.within_open_section(|levels| {
            levels.of_adorned(underlined('-'), SectionTitles::Allowed)
        });

        // Then
        assert_eq!((inner, levels.open), (2, 1));
        assert_eq!(
            levels.of_adorned(underlined('-'), SectionTitles::Allowed),
            2
        );
    }

    #[test]
    fn test_as_level_stops_at_the_deepest() {
        // Given / When / Then
        assert_eq!([1, 255, 256].map(as_level), [1, 255, 255]);
    }
}
