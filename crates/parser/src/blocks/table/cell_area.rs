//! One cell's rectangle of a table drawn in text, and reading what is in it —
//! shared by grid tables and [`super::super::simple_table`], which differ only
//! in how they find the rectangle.

use crate::blocks::parse_blocks;
use crate::column_line::ColumnLine;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::section_levels::SectionLevels;
use rinx_ast::Node;

use super::geometry::{NormalizedCell, normalize_cell_lines};

/// The rectangle between a cell's borders.
#[derive(Debug, Clone, Copy)]
pub(in crate::blocks) struct CellArea<'a> {
    /// The table's lines the cell covers.
    pub(in crate::blocks) lines: &'a [ColumnLine],
    /// The index of the first of them among the lines being parsed.
    pub(in crate::blocks) first_line: usize,
    /// The first column inside the cell.
    pub(in crate::blocks) left: usize,
    /// The first column right of the cell, or `None` for a cell that reaches
    /// as far as each line does.
    pub(in crate::blocks) right: Option<usize>,
}

impl CellArea<'_> {
    /// The cell's text, without its margins.
    fn text(&self) -> NormalizedCell {
        normalize_cell_lines(
            self.lines
                .iter()
                .map(|line| line.text(self.left, self.right.unwrap_or_else(|| line.width())))
                .collect(),
        )
    }

    /// Parses the cell's text.
    pub(in crate::blocks) fn parse(
        &self,
        section_levels: &mut SectionLevels,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let text = self.text();
        let content: Vec<&str> = text.lines.iter().map(String::as_str).collect();
        let shifts = ctx.line_shifts(
            self.first_line,
            self.lines
                .iter()
                .map(|line| (self.left, line.char_index(self.left))),
        );
        // The cell's first content line and its left edge in the document:
        // past the blank lines and the margin normalization dropped.
        let shifted = ctx.with_line_shifts(&shifts);
        let nested = shifted
            .nested(
                self.first_line + text.first_line_offset,
                self.left + text.column_offset,
            )
            .without_section_titles()
            .in_table_cell();
        parse_blocks(&content, section_levels, diagnostics, &nested)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Domain, Position};

    fn lines(lines: &[&str]) -> Vec<ColumnLine> {
        lines.iter().map(|line| ColumnLine::new(line)).collect()
    }

    #[test]
    fn test_text_strips_the_shared_margin() {
        // Given
        let lines = lines(&["|  hi |", "|  yo |"]);

        // When
        let cell = CellArea {
            lines: &lines,
            first_line: 1,
            left: 1,
            right: Some(6),
        }
        .text();

        // Then — a position inside the cell is offset by the margin
        assert_eq!(cell.lines, ["hi", "yo"]);
        assert_eq!(cell.column_offset, 2);
        assert_eq!(cell.first_line_offset, 0);
    }

    #[test]
    fn test_text_trims_leading_and_trailing_blank_lines() {
        // Given
        let lines = lines(&["|     |", "| hi  |", "|     |"]);

        // When
        let cell = CellArea {
            lines: &lines,
            first_line: 1,
            left: 1,
            right: Some(6),
        }
        .text();

        // Then — the dropped line is counted, or every position inside the
        // cell would be one line too high
        assert_eq!(cell.lines, ["hi"]);
        assert_eq!(cell.first_line_offset, 1);
    }

    #[test]
    fn test_text_without_a_right_edge_reads_to_the_end_of_each_line() {
        // Given a last cell overflowing its border, in lines of unequal length
        let lines = lines(&["1      overflowing text", "2      b", "3"]);

        // When
        let cell = CellArea {
            lines: &lines,
            first_line: 1,
            left: 7,
            right: None,
        }
        .text();

        // Then
        assert_eq!(cell.lines, ["overflowing text", "b"]);
    }

    #[test]
    fn test_parse_reports_columns_in_the_lines_own_characters() {
        // Given a cell right of one holding a wide and a combining character
        let lines = lines(&["漢 |.. nope::", "e\u{301}  |.. nope::"]);
        let area = CellArea {
            lines: &lines,
            first_line: 0,
            left: 4,
            right: None,
        };
        let mut diagnostics = Diagnostics::default();

        // When
        area.parse(
            &mut SectionLevels::default(),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        let starts: Vec<_> = diagnostics
            .iter()
            .filter_map(|d| d.span.map(|span| span.start))
            .collect();
        assert_eq!(starts, [Position::new(1, 4), Position::new(2, 6)]);
    }
}
