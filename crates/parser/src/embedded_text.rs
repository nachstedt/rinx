//! Text that is read as a document of its own, but written inside another: the
//! content of an `{eval-rst}`, or a cell of a `.. csv-table::`.

use rinx_ast::Position;

use crate::context::{ParseCtx, SourcePoint};

/// Where the lines of an embedded text are written.
///
/// They count from line 1, column 1 like those of a document, and have had
/// their tabs expanded by that count. A place is therefore first taken back
/// through that expansion, and only then moved by where its line starts, which
/// differs from line to line in a quote.
pub(crate) struct EmbeddedText<'a> {
    outer: &'a ParseCtx<'a>,
    lines: WrittenLines,
}

/// How the lines of the text are written in the one around it.
enum WrittenLines {
    /// One below the other, each as it reads.
    Whole {
        /// The line around that the text starts on.
        first_line: usize,
        /// The column around that the first character of each line stands at,
        /// less than 0 where the line starts with a part of a tab.
        starts: Vec<isize>,
    },
    /// Each in the pieces given, in their order.
    InPieces(Vec<Vec<WrittenPiece>>),
}

/// A part of a line that is written character by character as it reads, up to
/// the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WrittenPiece {
    /// The column of the line it starts at.
    pub(crate) column: usize,
    /// The line of the text around that it is written on.
    pub(crate) written_line: usize,
    /// The column of that line it starts at.
    pub(crate) written_column: usize,
}

impl<'a> EmbeddedText<'a> {
    /// The text written from `first_line` of `outer` on, each line from the
    /// column in `starts`.
    pub(crate) const fn new(
        outer: &'a ParseCtx<'a>,
        first_line: usize,
        starts: Vec<isize>,
    ) -> Self {
        Self {
            outer,
            lines: WrittenLines::Whole { first_line, starts },
        }
    }

    /// The text of which each line is written in `outer` in the pieces of
    /// `lines`.
    pub(crate) const fn in_pieces(outer: &'a ParseCtx<'a>, lines: Vec<Vec<WrittenPiece>>) -> Self {
        Self {
            outer,
            lines: WrittenLines::InPieces(lines),
        }
    }

    /// Where `position`, counted in the text as written, stands in the source.
    pub(crate) fn position(&self, position: Position) -> Option<SourcePoint> {
        let line = usize::try_from(position.line).ok()?.checked_sub(1)?;
        let column = usize::try_from(position.column).ok()?.checked_sub(1)?;
        match &self.lines {
            WrittenLines::Whole { first_line, starts } => {
                let start = starts.get(line).copied().unwrap_or(0);
                self.outer
                    .position(first_line + line, column.saturating_add_signed(start))
            }
            WrittenLines::InPieces(lines) => {
                let pieces = lines.get(line)?;
                let behind = pieces.partition_point(|piece| piece.column <= column);
                let piece = pieces.get(behind.checked_sub(1)?)?;
                let column = piece.written_column + column - piece.column;
                self.outer.position(piece.written_line, column)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_position_moves_a_place_by_the_start_of_its_line() {
        // Given a text from line 5 on, whose lines start at columns 2 and -1
        let outer = ParseCtx::default();
        let text = EmbeddedText::new(&outer, 4, vec![2, -1]);
        let at = |line, column| {
            text.position(Position::new(line, column))
                .map(|point| (point.position.line, point.position.column))
        };

        // When / Then
        assert_eq!(at(1, 1), Some((5, 3)));
        assert_eq!(at(2, 1), Some((6, 1)));
        assert_eq!(at(2, 4), Some((6, 3)));
        assert_eq!(at(3, 4), Some((7, 4)));
    }

    #[test]
    fn test_position_in_pieces_is_counted_from_the_last_one_before_it() {
        // Given a line written in two pieces, and one written nowhere
        let outer = ParseCtx::default();
        let piece = |column, written_line, written_column| WrittenPiece {
            column,
            written_line,
            written_column,
        };
        let lines = vec![vec![piece(0, 4, 3), piece(5, 6, 0)], Vec::new()];
        let text = EmbeddedText::in_pieces(&outer, lines);
        let at = |line, column| {
            text.position(Position::new(line, column))
                .map(|point| (point.position.line, point.position.column))
        };

        // When / Then
        assert_eq!(at(1, 1), Some((5, 4)));
        assert_eq!(at(1, 5), Some((5, 8)));
        assert_eq!(at(1, 7), Some((7, 2)));
        assert_eq!(at(2, 1), None);
        assert_eq!(at(3, 1), None);
    }
}
