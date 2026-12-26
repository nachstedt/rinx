//! Text taken out of a document that still knows where it was written.

use std::borrow::Cow;
use std::ops::Range;

use crate::characters::ASCII_TRIM;

/// A place in the text given to [`crate::parse`].
///
/// Line and column count from 0, unlike those of `rinx_ast::Position`, which
/// count from 1; hence the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ZeroBasedPosition {
    /// The line, counted from 0.
    pub line: usize,
    /// How many characters stand before the place on its line.
    pub column: usize,
}

/// The characters from `start` up to but not including `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroBasedSpan {
    /// The first character.
    pub start: ZeroBasedPosition,
    /// The place after the last one.
    pub end: ZeroBasedPosition,
}

/// A piece of one line of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice<'a> {
    /// The line of the source, counted from 0.
    pub line: usize,
    /// How many characters stand before it on that line.
    pub column: usize,
    /// Its text, without the line ending.
    pub text: &'a str,
}

impl Slice<'_> {
    /// Where its first character stands.
    #[must_use]
    pub const fn start(&self) -> ZeroBasedPosition {
        ZeroBasedPosition {
            line: self.line,
            column: self.column,
        }
    }

    /// The slice without the ASCII whitespace at its start.
    fn trimmed_start(self) -> Self {
        let text = self.text.trim_start_matches(ASCII_TRIM);
        Self {
            // ASCII only, so bytes are characters.
            column: self.column + self.text.len() - text.len(),
            text,
            ..self
        }
    }

    /// The slice without the ASCII whitespace at its end.
    fn trimmed_end(self) -> Self {
        Self {
            text: self.text.trim_end_matches(ASCII_TRIM),
            ..self
        }
    }

    /// The slice without the ASCII whitespace around it.
    pub(crate) fn trimmed(self) -> Self {
        self.trimmed_start().trimmed_end()
    }
}

/// One line of a [`Text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextLine<'a> {
    /// How many spaces stand before the slice in place of a tab that a
    /// block's indentation took only a part of. The tab is the character
    /// before the slice.
    pub padding: usize,
    /// The rest of the line of the source.
    pub slice: Slice<'a>,
}

impl<'a> From<Slice<'a>> for TextLine<'a> {
    fn from(slice: Slice<'a>) -> Self {
        Self { padding: 0, slice }
    }
}

/// The text of a block, line by line, without what the blocks around it wrote
/// in front of each line: the `>` of a quote, the indentation of a list item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text<'a> {
    lines: Vec<TextLine<'a>>,
}

impl<'a> Text<'a> {
    /// The text made of `lines`, in this order.
    pub(crate) const fn new(lines: Vec<TextLine<'a>>) -> Self {
        Self { lines }
    }

    /// The text made of `lines`, without the ASCII whitespace around it.
    pub(crate) fn trimmed(mut lines: Vec<TextLine<'a>>) -> Self {
        if let Some(first) = lines.first_mut() {
            *first = first.slice.trimmed_start().into();
        }
        if let Some(last) = lines.last_mut() {
            last.slice = last.slice.trimmed_end();
        }
        Self::new(lines)
    }

    /// The lines, in the order they are written.
    #[must_use]
    pub fn lines(&self) -> &[TextLine<'a>] {
        &self.lines
    }

    /// The text as one string: the lines, a `\n` between each two of them.
    #[must_use]
    pub fn joined(&self) -> Cow<'a, str> {
        if let [TextLine { padding: 0, slice }] = self.lines[..] {
            return Cow::Borrowed(slice.text);
        }
        let mut joined = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                joined.push('\n');
            }
            joined.extend(std::iter::repeat_n(' ', line.padding));
            joined.push_str(line.slice.text);
        }
        Cow::Owned(joined)
    }

    /// Where each byte of [`joined`](Self::joined) was written.
    #[must_use]
    pub fn positions(&self) -> TextPositions<'a> {
        TextPositions::new(&self.lines)
    }
}

/// How many bytes stand between two places whose column [`TextPositions`]
/// knows.
const KNOWN_EVERY: usize = 64;

/// Looks up where the bytes of a [`Text`] were written.
///
/// Making it takes time in proportion to the text, and each lookup next to
/// none, in any order and however long a line is.
#[derive(Debug, Clone)]
pub struct TextPositions<'a> {
    lines: Vec<LinePositions<'a>>,
    /// For each line in turn, how many characters stand before each
    /// [`KNOWN_EVERY`]th byte of its slice, the first included.
    characters: Vec<usize>,
}

/// One line in [`TextPositions`].
#[derive(Debug, Clone)]
struct LinePositions<'a> {
    /// Where the line starts in [`Text::joined`].
    offset: usize,
    /// Where its numbers in [`TextPositions::characters`] start.
    characters: usize,
    line: TextLine<'a>,
}

impl<'a> TextPositions<'a> {
    /// The positions of a text made of `lines`.
    fn new(lines: &[TextLine<'a>]) -> Self {
        let mut positions = Self {
            lines: Vec::with_capacity(lines.len()),
            characters: Vec::new(),
        };
        let mut offset = 0;
        for &line in lines {
            positions.lines.push(LinePositions {
                offset,
                characters: positions.characters.len(),
                line,
            });
            offset += line.padding + line.slice.text.len() + 1;
            let mut characters = 0;
            positions.characters.push(0);
            for bytes in line.slice.text.as_bytes().as_chunks::<KNOWN_EVERY>().0 {
                characters += count_characters(bytes);
                positions.characters.push(characters);
            }
        }
        positions
    }

    /// Where the character at byte `offset` of [`Text::joined`] was written,
    /// or `None` for a text without lines.
    ///
    /// The end of a line is the place after its last character, and so is
    /// every offset past the end of the text. A space standing for a part of a
    /// tab is where the tab is.
    #[must_use]
    pub fn at(&self, offset: usize) -> Option<ZeroBasedPosition> {
        let index = self.lines.partition_point(|line| line.offset <= offset);
        let found = self.lines.get(index.checked_sub(1)?)?;
        let slice = found.line.slice;
        let column = match (offset - found.offset).checked_sub(found.line.padding) {
            Some(within) => {
                let end = slice.text.floor_char_boundary(within);
                let known = end / KNOWN_EVERY;
                let rest = &slice.text.as_bytes()[known * KNOWN_EVERY..end];
                slice.column + self.characters[found.characters + known] + count_characters(rest)
            }
            None => slice.column.saturating_sub(1),
        };
        Some(ZeroBasedPosition {
            line: slice.line,
            column,
        })
    }

    /// The pieces of the source that the bytes `range` of [`Text::joined`]
    /// were written as, one for each line. Line endings and the spaces left of
    /// a tab are no part of any.
    pub(crate) fn slices(&self, range: Range<usize>) -> impl Iterator<Item = Slice<'a>> {
        let first = self
            .lines
            .partition_point(|line| line.offset <= range.start);
        self.lines[first.saturating_sub(1)..]
            .iter()
            .take_while({
                let end = range.end;
                move |line| line.offset < end
            })
            .filter_map(move |found| {
                let slice = found.line.slice;
                let text_offset = found.offset + found.line.padding;
                let start = range.start.max(text_offset);
                let end = range.end.min(text_offset + slice.text.len());
                (start < end).then_some((start, start - text_offset..end - text_offset, slice))
            })
            .filter_map(|(offset, within, slice)| {
                let ZeroBasedPosition { line, column } = self.at(offset)?;
                let text = &slice.text[within];
                Some(Slice { line, column, text })
            })
    }
}

/// How many characters start in `bytes`, a part of a string.
fn count_characters(bytes: &[u8]) -> usize {
    let is_start = |byte: &&u8| **byte & 0b1100_0000 != 0b1000_0000;
    bytes.iter().filter(is_start).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(line: usize, column: usize) -> ZeroBasedPosition {
        ZeroBasedPosition { line, column }
    }

    const fn slice(line: usize, column: usize, text: &str) -> Slice<'_> {
        Slice { line, column, text }
    }

    fn padded(padding: usize, slice: Slice) -> TextLine {
        TextLine { padding, slice }
    }

    #[test]
    fn test_trimmed_slice_moves_its_column() {
        // Given
        let written = slice(3, 2, " \tab \t");

        // When
        let trimmed = written.trimmed();

        // Then
        assert_eq!(trimmed, slice(3, 4, "ab"));
        assert_eq!(trimmed.start(), at(3, 4));
    }

    #[test]
    fn test_trimmed_start_and_end_leave_unicode_spaces() {
        // Given
        let written = slice(0, 0, "\u{a0}a\u{3000}");

        // When / Then
        assert_eq!(written.trimmed_start(), written);
        assert_eq!(written.trimmed_end(), written);
    }

    #[test]
    fn test_a_line_from_a_slice_has_no_padding() {
        // Given / When
        let line = TextLine::from(slice(1, 2, "a"));

        // Then
        assert_eq!(line, padded(0, slice(1, 2, "a")));
    }

    #[test]
    fn test_trimmed_text_keeps_the_whitespace_between_lines() {
        // Given
        let lines = vec![padded(2, slice(0, 1, " a  ")), slice(1, 0, "  b  ").into()];

        // When
        let text = Text::trimmed(lines);

        // Then
        assert_eq!(text.joined(), "a  \n  b");
        assert_eq!(text.positions().at(0), Some(at(0, 2)));
    }

    #[test]
    fn test_joined_writes_the_padding_and_no_final_line_ending() {
        // Given
        let text = Text::new(vec![
            padded(2, slice(0, 1, "a")),
            slice(1, 0, "").into(),
            slice(2, 4, "b").into(),
        ]);

        // When / Then
        assert_eq!(text.joined(), "  a\n\nb");
        assert_eq!(text.lines().len(), 3);
        assert_eq!(Text::default().joined(), "");
    }

    #[test]
    fn test_positions_count_characters_through_padding_and_line_ends() {
        // Given — line 5 is a tab, of which two columns are left, and `äöx`
        let text = Text::new(vec![padded(2, slice(5, 1, "äöx")), slice(7, 4, "b").into()]);
        assert_eq!(text.joined(), "  äöx\nb");

        // When
        let positions = text.positions();

        // Then
        let expected = [
            (0, at(5, 0)),
            (1, at(5, 0)),
            (2, at(5, 1)),
            (3, at(5, 1)),
            (4, at(5, 2)),
            (6, at(5, 3)),
            (7, at(5, 4)),
            (8, at(7, 4)),
            (100, at(7, 5)),
        ];
        for (offset, position) in expected {
            assert_eq!(positions.at(offset), Some(position), "{offset}");
        }
    }

    #[test]
    fn test_positions_are_right_everywhere_in_long_lines() {
        // Given — lengths around the bytes whose column is known
        for length in [31, 32, 33, 63, 64, 65, 200] {
            let line = "aé".repeat(length);
            let text = Text::new(vec![slice(0, 3, &line).into(), slice(1, 0, &line).into()]);
            let positions = text.positions();

            for (index, (offset, _)) in line.char_indices().enumerate() {
                // When
                let first = positions.at(offset);
                let second = positions.at(line.len() + 1 + offset);

                // Then
                assert_eq!(
                    (first, second),
                    (Some(at(0, 3 + index)), Some(at(1, index)))
                );
            }
            assert_eq!(positions.at(line.len()), Some(at(0, 3 + 2 * length)));
        }
    }

    #[test]
    fn test_positions_of_an_empty_text_are_none() {
        // Given
        let text = Text::default();

        // When / Then
        assert_eq!(text.positions().at(0), None);
    }

    #[test]
    fn test_slices_are_the_pieces_of_each_line() {
        // Given
        let text = Text::new(vec![
            padded(2, slice(5, 1, "äöx")),
            slice(6, 0, "").into(),
            slice(7, 4, "bcd").into(),
        ]);
        assert_eq!(text.joined(), "  äöx\n\nbcd");
        let positions = text.positions();

        // When
        let pieces = |range| positions.slices(range).collect::<Vec<_>>();

        // Then
        assert_eq!(pieces(4..7), [slice(5, 2, "öx")]);
        assert_eq!(pieces(0..11), [slice(5, 1, "äöx"), slice(7, 4, "bc")]);
        assert_eq!(pieces(7..9), []);
        assert_eq!(pieces(4..4), []);
        assert_eq!(Text::default().positions().slices(0..1).count(), 0);
    }

    #[test]
    fn test_count_characters_ignores_the_bytes_that_go_on_with_one() {
        // Given / When / Then
        assert_eq!(count_characters("aé€".as_bytes()), 3);
        assert_eq!(count_characters(&"é".as_bytes()[1..]), 0);
    }
}
