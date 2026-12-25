//! Text taken out of a document that still knows where it was written.

use std::borrow::Cow;
use std::ops::Range;

use crate::characters::{ASCII_TRIM, is_label_space};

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

    /// Where all of it stands.
    #[must_use]
    pub fn span(&self) -> ZeroBasedSpan {
        ZeroBasedSpan {
            start: self.start(),
            end: ZeroBasedPosition {
                line: self.line,
                column: self.column + self.text.chars().count(),
            },
        }
    }

    /// The slice without the ASCII whitespace at its start.
    #[must_use]
    pub fn trimmed_start(self) -> Self {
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

    /// The bytes up to `at`, and those from there on.
    pub(crate) fn split_at(self, at: usize) -> (Self, Self) {
        let (text, rest) = self.text.split_at(at);
        let after = Self {
            column: self.column + text.chars().count(),
            text: rest,
            ..self
        };
        (Self { text, ..self }, after)
    }

    /// The slice without the whitespace at its start, Unicode's included.
    pub(crate) fn trimmed_unicode_start(self) -> Self {
        let kept = self.text.trim_start_matches(is_label_space);
        self.split_at(self.text.len() - kept.len()).1
    }

    /// The slice without the whitespace at its end, Unicode's included.
    pub(crate) fn trimmed_unicode_end(self) -> Self {
        Self {
            text: self.text.trim_end_matches(is_label_space),
            ..self
        }
    }
}

/// One line of a [`Text`], or a part of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextLine<'a> {
    /// How many spaces stand before the slice in place of a tab that a
    /// block's indentation took only a part of. The tab is the character
    /// before the slice.
    pub padding: usize,
    /// The rest of the line of the source, or a piece of it.
    pub slice: Slice<'a>,
}

impl<'a> From<Slice<'a>> for TextLine<'a> {
    fn from(slice: Slice<'a>) -> Self {
        Self { padding: 0, slice }
    }
}

/// The text of a block, line by line, without what the blocks around it wrote
/// in front of each line: the `>` of a quote, the indentation of a list item.
///
/// Only the text of a table cell is part of a line, and that without the
/// backslash of each `\|`. It is the one text that may have several pieces of
/// one line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text<'a> {
    lines: Vec<TextLine<'a>>,
}

impl<'a> Text<'a> {
    /// The text made of `lines`, in this order.
    pub(crate) const fn new(lines: Vec<TextLine<'a>>) -> Self {
        Self { lines }
    }

    /// The text of the lines of `text`, whose places are those in `text`: for
    /// markup in a text that no document holds as it is.
    #[must_use]
    pub fn of(text: &'a str) -> Self {
        let lines = text.split('\n').enumerate();
        Self::new(
            lines
                .map(|(line, text)| {
                    TextLine::from(Slice {
                        line,
                        column: 0,
                        text,
                    })
                })
                .collect(),
        )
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

    /// The text without its first `count` bytes, which are on its first line,
    /// and the ASCII whitespace behind them.
    pub(crate) fn without_start(self, count: usize) -> Self {
        let mut lines = self.lines;
        if let Some(first) = lines.first_mut() {
            *first = first.slice.split_at(count).1.into();
        }
        let is_blank = |line: &TextLine<'_>| line.slice.trimmed_start().text.is_empty();
        let blank = lines.iter().take_while(|line| is_blank(line)).count();
        lines.drain(..blank);
        Self::trimmed(lines)
    }

    /// The lines, in the order they are written. Those of a table cell are the
    /// pieces of its one line.
    #[must_use]
    pub fn lines(&self) -> &[TextLine<'a>] {
        &self.lines
    }

    /// The text as one string: the lines, a `\n` between each two of them.
    /// Pieces of one line follow each other directly.
    #[must_use]
    pub fn joined(&self) -> Cow<'a, str> {
        if let [TextLine { padding: 0, slice }] = self.lines[..] {
            return Cow::Borrowed(slice.text);
        }
        let mut joined = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if starts_line(&self.lines, index) {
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

/// Whether a line ending stands before the line at `index` of `lines`: not
/// before the first, nor before another piece of the same line.
fn starts_line(lines: &[TextLine], index: usize) -> bool {
    let before = index.checked_sub(1).and_then(|before| lines.get(before));
    before.is_some_and(|before| before.slice.line != lines[index].slice.line)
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
#[derive(Debug, Clone, Copy)]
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
        for (index, &line) in lines.iter().enumerate() {
            offset += usize::from(starts_line(lines, index));
            positions.lines.push(LinePositions {
                offset,
                characters: positions.characters.len(),
                line,
            });
            offset += line.padding + line.slice.text.len();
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
        let after = self.lines.partition_point(|line| line.offset <= offset);
        self.at_in(after.checked_sub(1)?, offset)
    }

    /// Where byte `offset` was written if it belongs to the line at `index`,
    /// which does not start behind it.
    fn at_in(&self, index: usize, offset: usize) -> Option<ZeroBasedPosition> {
        let found = self.lines.get(index)?;
        let slice = found.line.slice;
        let column = match (offset - found.offset).checked_sub(found.line.padding) {
            Some(within) => {
                let end = slice.text.floor_char_boundary(within);
                slice.column + self.characters_in(index, end)
            }
            None => slice.column.saturating_sub(1),
        };
        Some(ZeroBasedPosition {
            line: slice.line,
            column,
        })
    }

    /// Where something ends that ends before byte `offset` of
    /// [`Text::joined`].
    ///
    /// It is the same place as [`at`](Self::at) gives, but for what stands
    /// before a piece of the same line: there it is the end of the piece
    /// before, and not behind the backslash between the two.
    #[must_use]
    pub fn end_at(&self, offset: usize) -> Option<ZeroBasedPosition> {
        let index = self.lines.partition_point(|line| line.offset < offset);
        let Some(before) = index.checked_sub(1) else {
            return self.at_in(0, offset);
        };
        let starts_line = self.lines.get(index).is_some_and(|next| {
            next.offset == offset && next.line.slice.line != self.lines[before].line.slice.line
        });
        self.at_in(if starts_line { index } else { before }, offset)
    }

    /// The byte of [`Text::joined`] that was written at `position`: the
    /// inverse of [`at`](Self::at) and [`end_at`](Self::end_at). A place
    /// outside of the text gives the nearest byte before it.
    #[must_use]
    pub fn offset_of(&self, position: ZeroBasedPosition) -> usize {
        let after = self
            .lines
            .partition_point(|line| line.line.slice.start() <= position);
        let Some(index) = after.checked_sub(1) else {
            return 0;
        };
        let LinePositions { offset, line, .. } = self.lines[index];
        let start = offset + line.padding;
        if position.line != line.slice.line {
            return start + line.slice.text.len();
        }
        start + self.length_of(index, position.column - line.slice.column)
    }

    /// How many bytes the first `characters` characters of the line at `index`
    /// take, or all of it if it has fewer.
    fn length_of(&self, index: usize, characters: usize) -> usize {
        let LinePositions {
            characters: first,
            line,
            ..
        } = self.lines[index];
        let text = line.slice.text;
        let known = &self.characters[first..=first + text.len() / KNOWN_EVERY];
        // The first is 0, so at least that one is not beyond.
        let block = known.partition_point(|&before| before <= characters) - 1;
        // A character that goes on there is counted as standing before.
        let from = text.ceil_char_boundary(block * KNOWN_EVERY);
        let left = characters - known[block];
        let mut starts = text[from..].char_indices().skip(left);
        starts
            .next()
            .map_or(text.len(), |(within, _)| from + within)
    }

    /// How many characters stand in the first `length` bytes of the line at
    /// `index`.
    fn characters_in(&self, index: usize, length: usize) -> usize {
        let LinePositions {
            characters, line, ..
        } = self.lines[index];
        let known = length / KNOWN_EVERY;
        let rest = &line.slice.text.as_bytes()[known * KNOWN_EVERY..length];
        self.characters[characters + known] + count_characters(rest)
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
    fn test_the_span_of_a_slice_counts_characters() {
        // Given / When / Then
        let expected = ZeroBasedSpan {
            start: at(2, 3),
            end: at(2, 5),
        };
        assert_eq!(slice(2, 3, "äb").span(), expected);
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
    fn test_without_start_goes_on_to_the_next_line_with_text() {
        // Given
        let text = |text| Text::of(text).without_start(3);

        // When / Then
        assert_eq!(
            text("[ ] a \n b"),
            Text::new(vec![slice(0, 4, "a ").into(), slice(1, 0, " b").into()])
        );
        assert_eq!(text("[ ] \n b"), Text::new(vec![slice(1, 1, "b").into()]));
        assert_eq!(text("[ ]"), Text::default());
        assert_eq!(Text::default().without_start(3), Text::default());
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

    /// The cell `é|b|c`, written `é\|b\|c` from column 2 of line 4 on.
    fn cell() -> Text<'static> {
        let pieces = [slice(4, 2, "é"), slice(4, 4, "|b"), slice(4, 7, "|c")];
        Text::new(pieces.map(Into::into).to_vec())
    }

    #[test]
    fn test_pieces_of_one_line_are_joined_without_a_line_ending() {
        // Given
        let text = cell();

        // When
        let starts = [0, 1, 2].map(|index| starts_line(text.lines(), index));

        // Then
        assert_eq!(text.joined(), "é|b|c");
        assert_eq!(starts, [false; 3]);
        let lines = [slice(0, 0, "a").into(), slice(1, 0, "b").into()];
        assert!(!starts_line(&lines, 0) && starts_line(&lines, 1));
    }

    #[test]
    fn test_what_ends_before_a_piece_ends_before_the_backslash() {
        // Given
        let positions = cell().positions();

        // When / Then — by the offset, where something starts and where it ends
        let expected = [
            (0, 2, 2),
            (2, 4, 3),
            (3, 5, 5),
            (4, 7, 6),
            (5, 8, 8),
            (6, 9, 9),
            (99, 9, 9),
        ];
        for (offset, start, end) in expected {
            assert_eq!(positions.at(offset), Some(at(4, start)), "{offset}");
            assert_eq!(positions.end_at(offset), Some(at(4, end)), "{offset}");
        }
        let pieces: Vec<_> = positions.slices(0..5).collect();
        assert_eq!(
            pieces,
            [slice(4, 2, "é"), slice(4, 4, "|b"), slice(4, 7, "|")]
        );
    }

    #[test]
    fn test_at_in_stays_on_the_line() {
        // Given
        let positions = cell().positions();

        // When / Then
        assert_eq!(positions.at_in(0, 2), Some(at(4, 3)));
        assert_eq!(positions.at_in(1, 2), Some(at(4, 4)));
        assert_eq!(positions.at_in(0, 9), Some(at(4, 3)));
        assert_eq!(positions.at_in(3, 9), None);
    }

    #[test]
    fn test_end_at_is_the_same_place_for_whole_lines() {
        // Given
        let text = Text::new(vec![padded(2, slice(5, 1, "äöx")), slice(7, 4, "b").into()]);
        let positions = text.positions();

        // When / Then
        for offset in 0..=text.joined().len() + 1 {
            assert_eq!(positions.end_at(offset), positions.at(offset), "{offset}");
        }
        assert_eq!(Text::default().positions().end_at(0), None);
    }

    #[test]
    fn test_characters_in_counts_from_the_start_of_the_line() {
        // Given
        let line = "é".repeat(100);
        let text = Text::new(vec![slice(0, 0, "a").into(), slice(1, 3, &line).into()]);
        let positions = text.positions();

        // When / Then
        assert_eq!(positions.characters_in(1, 130), 65);
        assert_eq!(positions.characters_in(0, 1), 1);
    }

    #[test]
    fn test_split_at_counts_characters() {
        // Given / When
        let (before, after) = slice(1, 2, "é b").split_at(2);

        // Then
        assert_eq!((before, after), (slice(1, 2, "é"), slice(1, 3, " b")));
    }

    #[test]
    fn test_unicode_spaces_are_trimmed_on_request() {
        // Given
        let written = slice(0, 1, "\u{3000} a\u{a0}");

        // When / Then
        assert_eq!(written.trimmed_unicode_start(), slice(0, 3, "a\u{a0}"));
        assert_eq!(written.trimmed_unicode_end(), slice(0, 1, "\u{3000} a"));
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
    fn test_text_of_a_string_has_its_lines() {
        // Given / When
        let text = Text::of("a\n\n b");

        // Then
        assert_eq!(text.joined(), "a\n\n b");
        assert_eq!(text.lines()[2], slice(2, 0, " b").into());
        assert_eq!(Text::of("").lines().len(), 1);
    }

    #[test]
    fn test_offset_of_is_the_inverse_of_at() {
        // Given — characters of one to three bytes, over the known places
        let line = "aé€".repeat(60);
        let texts = [
            Text::new(vec![padded(2, slice(3, 1, &line)), slice(5, 4, "é").into()]),
            cell(),
        ];
        for text in texts {
            let positions = text.positions();
            let joined = text.joined();
            for (offset, _) in joined.char_indices() {
                let Some(position) = positions.at(offset) else {
                    panic!("{offset} has no place");
                };

                // When
                let found = positions.offset_of(position);

                // Then — a space left of a tab is where the tab is
                assert!(found == offset || offset < 2, "{found} for {offset}");
            }
        }
    }

    #[test]
    fn test_offset_of_a_place_outside_is_the_nearest_before() {
        // Given
        let text = Text::new(vec![slice(3, 2, "äb").into(), slice(5, 0, "c").into()]);
        let positions = text.positions();

        // When / Then
        let expected = [
            (at(0, 0), 0),
            (at(3, 0), 0),
            (at(3, 3), 2),
            (at(3, 9), 3),
            (at(4, 0), 3),
            (at(5, 1), 5),
            (at(9, 9), 5),
        ];
        for (position, offset) in expected {
            assert_eq!(positions.offset_of(position), offset, "{position:?}");
        }
        assert_eq!(Text::default().positions().offset_of(at(1, 1)), 0);
    }

    #[test]
    fn test_length_of_stops_at_the_end_of_the_line() {
        // Given
        let text = Text::new(vec![slice(0, 0, "é€").into()]);

        // When
        let lengths = [0, 1, 2, 3].map(|n| text.positions().length_of(0, n));

        // Then
        assert_eq!(lengths, [0, 2, 5, 5]);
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
