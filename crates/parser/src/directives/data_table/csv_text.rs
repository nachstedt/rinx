//! The data of a `.. csv-table::` and the fields read from it, each with where
//! its characters are written, so that a cell is parsed at its place.

use std::ops::Range;

use crate::context::ParseCtx;
use crate::directives::body::DirectiveContent;
use crate::directives::options::{OptionLine, kept_value_lines};
use crate::embedded_text::WrittenPiece;

/// How many bytes one [`Piece`] holds at most, so that a lookup, which counts
/// the characters of one, costs as much in a line of any length.
const LONGEST_PIECE: usize = 256;

/// CSV data as its reader takes it, and where it is written.
#[derive(Debug, Default)]
pub(super) struct CsvText {
    text: String,
    /// In the order of the text, with one at the start of every line.
    pieces: Vec<Piece>,
}

/// Text that is written in one line, character by character.
#[derive(Debug, Clone, Copy)]
struct Piece {
    /// The byte of the data it starts at.
    offset: usize,
    line: usize,
    column: usize,
}

/// A part of a line of data, and the line and the column it is written at.
struct WrittenPart {
    text: String,
    line: usize,
    column: usize,
}

impl CsvText {
    /// The text of a file.
    pub(super) fn of_file(text: &str) -> Self {
        let mut data = Self::default();
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                data.text.push('\n');
            }
            data.push(line, index, 0);
        }
        data
    }

    /// The content of the directive, without the indentation of its lines and
    /// without the blank lines above, its tabs as they were written if
    /// `with_tabs`.
    pub(super) fn of_content(content: &DirectiveContent<'_>, with_tabs: bool) -> Self {
        let mut data = Self::default();
        for (index, line) in content.lines.iter().enumerate() {
            let parts = written_parts(line, index, 0, &content.ctx, with_tabs);
            let text = whole(&parts);
            let indentation = text.len() - text.trim_start().len();
            if !data.text.is_empty() {
                data.text.push('\n');
            }
            data.push_parts(&parts, indentation);
        }
        data
    }

    /// The value of `option`, which `ctx` positions, line by line as docutils
    /// hands it to the directive, its tabs as they were written if `with_tabs`.
    pub(super) fn of_option(option: &OptionLine, ctx: &ParseCtx<'_>, with_tabs: bool) -> Self {
        let lines: Vec<Vec<WrittenPart>> = option
            .value_lines
            .iter()
            .map(|line| {
                line.parts()
                    .flat_map(|(start, part)| {
                        written_parts(part, start.line_index, start.column, ctx, with_tabs)
                    })
                    .collect()
            })
            .collect();
        let texts: Vec<String> = lines.iter().map(|parts| whole(parts)).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let mut data = Self::default();
        for (position, (index, kept)) in kept_value_lines(&texts).into_iter().enumerate() {
            if position > 0 {
                data.text.push('\n');
            }
            data.push_parts(&lines[index], texts[index].len() - kept.len());
        }
        data
    }

    /// The data itself.
    pub(super) fn as_str(&self) -> &str {
        &self.text
    }

    /// Adds `parts` of one line without its first `skipped` bytes.
    fn push_parts(&mut self, parts: &[WrittenPart], mut skipped: usize) {
        for part in parts {
            let (left_out, kept) = part.text.split_at(skipped.min(part.text.len()));
            skipped -= left_out.len();
            self.push(kept, part.line, part.column + left_out.chars().count());
        }
    }

    /// Adds `text`, written at `column` of `line`.
    fn push(&mut self, mut text: &str, line: usize, mut column: usize) {
        loop {
            self.pieces.push(Piece {
                offset: self.text.len(),
                line,
                column,
            });
            let (piece, rest) = text.split_at(text.floor_char_boundary(LONGEST_PIECE));
            self.text.push_str(piece);
            if rest.is_empty() {
                return;
            }
            column += piece.chars().count();
            text = rest;
        }
    }

    /// Where the bytes in `range` are written: the place of the first, and of
    /// each further one that is not known to stand behind the one before it.
    fn places_in(&self, range: Range<usize>) -> impl Iterator<Item = Piece> {
        let next = self
            .pieces
            .partition_point(|piece| piece.offset <= range.start);
        let first = next.checked_sub(1).map(|index| {
            let piece = self.pieces[index];
            let before = &self.text[piece.offset..range.start];
            Piece {
                offset: range.start,
                column: piece.column + before.chars().count(),
                ..piece
            }
        });
        let further = self.pieces[next..].iter().copied();
        first
            .into_iter()
            .chain(further.take_while(move |piece| piece.offset < range.end))
    }
}

/// `text`, which starts at `column` of `line` in `ctx`: in one part, or, if
/// `with_tabs`, with its tabs in place of what they were expanded to.
fn written_parts(
    text: &str,
    line: usize,
    column: usize,
    ctx: &ParseCtx<'_>,
    with_tabs: bool,
) -> Vec<WrittenPart> {
    let parts = if with_tabs {
        ctx.parts_with_tabs(line, column, text)
    } else {
        vec![(0, text.to_string())]
    };
    let part = |(offset, text)| WrittenPart {
        text,
        line,
        column: column + offset,
    };
    parts.into_iter().map(part).collect()
}

/// The text `parts` make together.
fn whole(parts: &[WrittenPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// One field of a [`CsvText`]: what it says, and which part of the data says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct CsvField {
    text: String,
    /// In the order of the text.
    runs: Vec<Run>,
}

/// Text of a field that the data has byte by byte, up to the next run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    /// The byte of the field it starts at.
    offset: usize,
    /// The byte of the data it starts at.
    in_data: usize,
}

impl CsvField {
    /// Adds `char`, which the bytes in `written` of the data stand for: more
    /// than its own where it is escaped.
    pub(super) fn push(&mut self, char: char, written: Range<usize>) {
        self.go_on_at(written.start);
        self.text.push(char);
        // Also behind the last character, where what ends with it ends.
        self.go_on_at(written.end);
    }

    /// Has the next character written at `in_data`.
    fn go_on_at(&mut self, in_data: usize) {
        let offset = self.text.len();
        let goes_on = |run: &Run| run.in_data + offset - run.offset == in_data;
        if !self.runs.last().is_some_and(goes_on) {
            self.runs.push(Run { offset, in_data });
        }
    }

    /// What the field says.
    pub(super) fn as_str(&self) -> &str {
        &self.text
    }

    /// Where each line of the field, which was read from `data`, is written.
    pub(super) fn written_lines(&self, data: &CsvText) -> Vec<Vec<WrittenPiece>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for line in self.text.split('\n') {
            lines.push(self.written_pieces(start..start + line.len(), data));
            start += line.len() + 1;
        }
        lines
    }

    /// Where the bytes in `line`, which are one line of the field, are written.
    fn written_pieces(&self, line: Range<usize>, data: &CsvText) -> Vec<WrittenPiece> {
        let mut pieces = Vec::new();
        let (mut column, mut counted) = (0, line.start);
        let behind = self.runs.partition_point(|run| run.offset <= line.start);
        for index in behind.saturating_sub(1)..self.runs.len() {
            let run = self.runs[index];
            if run.offset > line.end {
                break;
            }
            let next = self.runs.get(index + 1).map_or(line.end, |run| run.offset);
            let from = run.offset.max(line.start);
            let in_data = run.in_data + from - run.offset;
            let length = next.min(line.end) - from;
            for place in data.places_in(in_data..in_data + length) {
                let offset = from + place.offset - in_data;
                column += self.text[counted..offset].chars().count();
                counted = offset;
                pieces.push(WrittenPiece {
                    column,
                    written_line: place.line,
                    written_column: place.column,
                });
            }
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::rst_block::option_line;

    /// `(line, column)` of every byte of `data`.
    fn places(data: &CsvText) -> Vec<(usize, usize)> {
        (0..data.as_str().len())
            .filter(|offset| data.as_str().is_char_boundary(*offset))
            .filter_map(|offset| data.places_in(offset..offset).next())
            .map(|place| (place.line, place.column))
            .collect()
    }

    #[test]
    fn test_of_file_places_each_character_on_its_line() {
        // Given / When
        let data = CsvText::of_file("äb\n\nc");

        // Then — a line break stands behind its line
        assert_eq!(data.as_str(), "äb\n\nc");
        assert_eq!(places(&data), [(0, 0), (0, 1), (0, 2), (1, 0), (2, 0)]);
    }

    #[test]
    fn test_of_content_leaves_out_indentation_and_blank_lines_above() {
        // Given
        let content = DirectiveContent {
            lines: ["", "a", "  b"].map(str::to_string).to_vec(),
            ctx: ParseCtx::default(),
        };

        // When
        let data = CsvText::of_content(&content, false);

        // Then
        assert_eq!(data.as_str(), "a\nb");
        assert_eq!(places(&data), [(1, 0), (1, 1), (2, 2)]);
    }

    #[test]
    fn test_of_option_places_the_value_behind_the_name() {
        // Given / When
        let data = CsvText::of_option(&option_line("header", "a"), &ParseCtx::default(), false);

        // Then
        assert_eq!(data.as_str(), "a");
        assert_eq!(places(&data), [(0, 9)]);
    }

    #[test]
    fn test_a_long_line_is_cut_into_pieces_between_characters() {
        // Given
        let line = "ä".repeat(300);

        // When
        let data = CsvText::of_file(&line);

        // Then
        assert_eq!(data.pieces.len(), 3);
        let expected: Vec<_> = (0..300).map(|column| (0, column)).collect();
        assert_eq!(places(&data), expected);
    }

    #[test]
    fn test_push_parts_leaves_out_the_first_bytes_across_parts() {
        // Given
        let part = |text: &str, column| WrittenPart {
            text: text.to_string(),
            line: 0,
            column,
        };
        let mut data = CsvText::default();

        // When
        data.push_parts(&[part(" \t", 0), part(" a", 8)], 3);

        // Then
        assert_eq!(data.as_str(), "a");
        assert_eq!(places(&data), [(0, 9)]);
    }

    #[test]
    fn test_written_lines_of_a_field_with_an_escaped_character() {
        // Given `x""y` in quotes, `y` being followed by a line `z""`
        let data = CsvText::of_file("\"x\"\"y\nz\"\"\"");
        let mut field = CsvField::default();
        for (char, written) in [
            ('x', 1..2),
            ('"', 2..4),
            ('y', 4..5),
            ('\n', 5..6),
            ('z', 6..7),
            ('"', 7..9),
        ] {
            field.push(char, written);
        }

        // When
        let lines = field.written_lines(&data);

        // Then — the end of the second line is behind both of its quotes
        let piece = |column, written_line, written_column| WrittenPiece {
            column,
            written_line,
            written_column,
        };
        assert_eq!(field.as_str(), "x\"y\nz\"");
        assert_eq!(
            lines,
            [
                vec![piece(0, 0, 1), piece(2, 0, 4)],
                vec![piece(0, 1, 0), piece(2, 1, 3)],
            ]
        );
    }
}
