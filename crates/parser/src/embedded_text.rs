//! Text of one format inside a document of another: the content of an
//! `{eval-rst}`, which is read as a document of its own.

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
    /// The line of `outer` the text starts on.
    first_line: usize,
    /// The column of `outer` the first character of each line stands at, less
    /// than 0 where the line starts with a part of a tab.
    starts: Vec<isize>,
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
            first_line,
            starts,
        }
    }

    /// Where `position`, counted in the text as written, stands in the source.
    pub(crate) fn position(&self, position: Position) -> Option<SourcePoint> {
        let line = usize::try_from(position.line).ok()?.checked_sub(1)?;
        let column = usize::try_from(position.column).ok()?.checked_sub(1)?;
        let start = self.starts.get(line).copied().unwrap_or(0);
        self.outer
            .position(self.first_line + line, column.saturating_add_signed(start))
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
}
