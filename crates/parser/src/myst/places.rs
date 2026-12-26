//! Where the pieces of a Markdown text stand in the source.
//!
//! The grammar counts lines and columns of the text it was given from 0.
//! [`ParseCtx::position`] takes the same numbers and gives those of the source,
//! which count from 1, so [`place`] and [`span`] are the only conversion.

use std::ops::Range;

use rinx_ast::Span;
use rinx_markdown::{ZeroBasedPosition, ZeroBasedSpan};

use crate::context::{ParseCtx, SourcePoint};

/// Where `position` of the text `ctx` reads stands in the source.
pub(super) fn place(position: ZeroBasedPosition, ctx: &ParseCtx<'_>) -> Option<SourcePoint> {
    ctx.position(position.line, position.column)
}

/// Where `written` in the text `ctx` reads stands in the source.
pub(super) fn span(written: ZeroBasedSpan, ctx: &ParseCtx<'_>) -> Option<Span> {
    Some(place(written.start, ctx)?.to(place(written.end, ctx)?))
}

/// The lines of the text being lowered.
#[derive(Debug)]
pub(super) struct SourceLines<'t> {
    lines: Vec<&'t str>,
    /// How many characters each line has without the whitespace at its end,
    /// counted once: many problems may be on one long line.
    lengths: Vec<usize>,
}

impl<'t> SourceLines<'t> {
    /// The lines of `text`.
    pub(super) fn new(text: &'t str) -> Self {
        let lines: Vec<_> = text.lines().collect();
        let length = |line: &&str| line.trim_end().chars().count();
        Self {
            lengths: lines.iter().map(length).collect(),
            lines,
        }
    }

    /// The line at `index`, empty when there is none.
    fn line(&self, index: usize) -> &'t str {
        self.lines.get(index).copied().unwrap_or_default()
    }

    /// The span from `start` to the end of its line.
    pub(super) fn rest_of_line(
        &self,
        start: ZeroBasedPosition,
        ctx: &ParseCtx<'_>,
    ) -> Option<Span> {
        span(self.up_to_line(start, start.line), ctx)
    }

    /// The span of a block starting at `start`, to the end of the last line
    /// above `end` that is not blank: where it ends for an editor folding it.
    ///
    /// A line holding nothing but the `>` of quotes is blank too. A quote's or
    /// a list's lines may go on over such, and nothing else ends with one but
    /// code of just that text.
    pub(super) fn extent(
        &self,
        start: ZeroBasedPosition,
        end: usize,
        ctx: &ParseCtx<'_>,
    ) -> Option<Span> {
        let is_blank = |line: &str| line.trim_matches(['>', ' ', '\t']).is_empty();
        let last = (start.line + 1..end)
            .rev()
            .find(|&index| !is_blank(self.line(index)))
            .unwrap_or(start.line);
        span(self.up_to_line(start, last), ctx)
    }

    /// From `start` to the last character of the line at `last` that is no
    /// whitespace.
    fn up_to_line(&self, start: ZeroBasedPosition, last: usize) -> ZeroBasedSpan {
        let column = self.lengths.get(last).copied().unwrap_or_default();
        ZeroBasedSpan {
            start,
            end: ZeroBasedPosition {
                line: last,
                column: column.max(if last == start.line { start.column } else { 0 }),
            },
        }
    }

    /// The text of a block over `lines` that starts at `column`, for a block
    /// whose lines the grammar does not hand out.
    ///
    /// What stands in front of the block on each line is left out: as much of
    /// its first `column` characters as is indentation or the `>` of a quote.
    pub(super) fn block_text(&self, lines: Range<usize>, column: usize) -> String {
        let mut text = String::new();
        for (index, line) in lines.clone().map(|index| (index, self.line(index))) {
            let written = if index == lines.start {
                skip_characters(line, |at, _| at < column)
            } else {
                text.push('\n');
                skip_characters(line, |at, character| {
                    at < column && matches!(character, ' ' | '\t' | '>')
                })
            };
            text.push_str(written);
        }
        text.truncate(text.trim_end().len());
        text
    }
}

/// `line` from its first character on for which `skipped`, given how many stand
/// before it, does not hold.
fn skip_characters(line: &str, skipped: impl Fn(usize, char) -> bool) -> &str {
    let kept = line
        .char_indices()
        .enumerate()
        .find(|&(at, (_, character))| !skipped(at, character));
    kept.map_or("", |(_, (offset, _))| &line[offset..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Position;

    const fn at(line: usize, column: usize) -> ZeroBasedPosition {
        ZeroBasedPosition { line, column }
    }

    fn written(start: (u32, u32), end: (u32, u32)) -> Span {
        let position = |(line, column)| Position::new(line, column);
        Span::new(position(start), position(end))
    }

    #[test]
    fn test_places_count_from_one_in_the_source() {
        // Given — text starting on line 3, two characters in
        let ctx = ParseCtx::default().nested(2, 2);

        // When
        let start = place(at(0, 0), &ctx).map(|point| point.position);
        let found = span(
            ZeroBasedSpan {
                start: at(0, 1),
                end: at(1, 0),
            },
            &ctx,
        );

        // Then
        assert_eq!(start, Some(Position::new(3, 3)));
        assert_eq!(found, Some(written((3, 4), (4, 3))));
        assert!(place(at(0, 0), &ctx.synthetic()).is_none());
    }

    #[test]
    fn test_line_is_empty_past_the_end() {
        // Given
        let lines = SourceLines::new("a\nb\n");

        // When / Then
        assert_eq!([0, 1, 2].map(|index| lines.line(index)), ["a", "b", ""]);
    }

    #[test]
    fn test_rest_of_line_ends_at_its_last_character() {
        // Given
        let lines = SourceLines::new("> é b  \n");

        // When / Then
        let ctx = ParseCtx::default();
        assert_eq!(
            lines.rest_of_line(at(0, 2), &ctx),
            Some(written((1, 3), (1, 6)))
        );
    }

    #[test]
    fn test_extent_leaves_out_blank_lines_below() {
        // Given
        let lines = SourceLines::new("> - a\n>   b\n>\n> \n\nc\n");
        let ctx = ParseCtx::default();

        // When / Then
        assert_eq!(
            lines.extent(at(0, 2), 5, &ctx),
            Some(written((1, 3), (2, 6)))
        );
        assert_eq!(
            lines.extent(at(3, 2), 5, &ctx),
            Some(written((4, 3), (4, 3)))
        );
    }

    #[test]
    fn test_up_to_line_never_ends_before_its_start() {
        // Given
        let lines = SourceLines::new("a  \n");

        // When
        let found = lines.up_to_line(at(0, 3), 0);

        // Then
        assert_eq!((found.start, found.end), (at(0, 3), at(0, 3)));
    }

    #[test]
    fn test_block_text_drops_what_stands_in_front_of_each_line() {
        // Given
        let lines = SourceLines::new("> [^a]: one\n>     two\n>three\nfour  \n\n");

        // When
        let text = lines.block_text(0..5, 2);

        // Then
        assert_eq!(text, "[^a]: one\n    two\nthree\nfour");
    }

    #[test]
    fn test_skip_characters_counts_characters() {
        // Given / When / Then
        assert_eq!(skip_characters("éab", |at, _| at < 2), "b");
        assert_eq!(skip_characters("é", |_, _| true), "");
    }
}
