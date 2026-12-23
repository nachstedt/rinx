//! Grid-table parsing: resolving the `+---+---+` / `|` character art into
//! rows and cells, whose rectangles [`super::cell_borders`] finds.

use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::headings::Adornment;
use crate::indent::{indent_width, strip_indent};
use rinx_ast::{Diagnostic, DiagnosticCode, Node, TableCell, TableRow};

use super::cell_borders::{CellBorders, UnclosedCell, trace_cells};
use super::geometry::{extract_cell_text, is_grid_table_top, is_header_separator};

/// Collects the table's physical block: every consecutive non-blank line from
/// `start_i`, with the common indent stripped. Validates that all lines share
/// the top line's indent and exact width (a mismatch means a `+`/`|` boundary
/// is misaligned), and that the block is terminated by a border line. Returns
/// the stripped rows, or `None` (with a diagnostic) if malformed.
fn collect_grid_rows(
    lines: &[&str],
    start_i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<Vec<String>> {
    let first_line = lines[start_i].trim_end();
    let indent = indent_width(first_line);
    let expected_width = strip_indent(first_line, indent).chars().count();

    let mut end = start_i;
    while end < lines.len() && !lines[end].trim().is_empty() {
        end += 1;
    }

    let mut raw_rows: Vec<String> = Vec::new();
    for (offset, &raw_line) in lines[start_i..end].iter().enumerate() {
        let line = raw_line.trim_end();
        let this_indent = indent_width(line);
        if this_indent != indent {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableGridInconsistentIndent,
                format!(
                    "grid table: inconsistent indentation (expected {indent}, got {this_indent})"
                ),
                ctx.line_span(start_i + offset, line),
            ));
            return None;
        }
        let content = strip_indent(line, indent);
        if content.chars().count() != expected_width {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableGridWidthMismatch,
                format!(
                    "grid table: width ({}) does not match the top border's width ({}) — a `+`/`|` column boundary is misaligned",
                    content.chars().count(),
                    expected_width,
                ),
                ctx.line_span(start_i + offset, line),
            ));
            return None;
        }
        raw_rows.push(content.to_string());
    }

    let is_closed = raw_rows.len() >= 2
        && raw_rows
            .last()
            .is_some_and(|line| is_grid_table_top(line) || is_header_separator(line));
    if !is_closed {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TableGridUnterminated,
            "grid table: not terminated by a border line",
            ctx.lines_span(start_i, end - 1, lines[end - 1]),
        ));
        return None;
    }

    Some(raw_rows)
}

/// The index of the at-most-one `=` header/body separator among `raw_rows`,
/// or `Err` (with a diagnostic) if there is more than one.
fn find_header_separator(
    raw_rows: &[String],
    lines: &[&str],
    start_i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Result<Option<usize>, ()> {
    let mut separators = (0..raw_rows.len()).filter(|&r| is_header_separator(&raw_rows[r]));
    let first = separators.next();
    let Some(second) = separators.next() else {
        return Ok(first);
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::TableGridMultipleHeaderSeparators,
        "grid table: more than one header/body separator (`=` line) found",
        ctx.line_span(start_i + second, lines[start_i + second]),
    ));
    Err(())
}

/// Parses the text inside `cell`'s borders. `start_i` is the document line of
/// the table's top border, and `indent` what every line was stripped of.
fn parse_cell_content(
    grid: &[Vec<char>],
    cell: CellBorders,
    start_i: usize,
    indent: usize,
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let text = extract_cell_text(grid, cell);
    let content_refs: Vec<&str> = text.lines.iter().map(String::as_str).collect();
    // The cell's first content line, and its left edge, in the original
    // document: past the blank lines normalization dropped, and past the
    // table's own indent plus the `|` and the margin that were stripped.
    let nested = ctx
        .nested(
            start_i + cell.top + 1 + text.first_line_offset,
            indent + cell.left + 1 + text.column_offset,
        )
        .without_section_titles()
        .in_table_cell();
    parse_blocks(&content_refs, adornment_order, diagnostics, &nested)
}

/// Tries to parse an RST grid table (the `+---+---+` / `|` / `=` ASCII-art
/// syntax) starting at line `i`.
///
/// The cells are the rectangles [`trace_cells`] finds, as in docutils, so
/// text is never mistaken for a border. A cell spans every row and column
/// boundary another cell introduces beside it: a header whose sub-columns
/// only appear on its second line, say, spans them on its first.
///
/// On any structural inconsistency (unterminated table, mismatched line
/// widths, more than one header/body separator, or borders that do not close
/// into cells), pushes a diagnostic and returns `None` so `parse_blocks` falls
/// back to treating the lines as an ordinary paragraph — consistent with
/// this parser's error-resilience policy.
pub(crate) fn try_parse_grid_table(
    lines: &[&str],
    start_i: usize,
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let first_line = lines[start_i].trim_end();
    let indent = indent_width(first_line);
    if !is_grid_table_top(strip_indent(first_line, indent)) {
        return None;
    }

    let raw_rows = collect_grid_rows(lines, start_i, diagnostics, ctx)?;
    let separator = find_header_separator(&raw_rows, lines, start_i, diagnostics, ctx).ok()?;
    if separator == Some(raw_rows.len() - 1) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TableGridNoBodyRows,
            "grid table: has no body rows",
            ctx.lines_span(
                start_i,
                start_i + raw_rows.len() - 1,
                lines[start_i + raw_rows.len() - 1],
            ),
        ));
        return None;
    }

    let mut grid: Vec<Vec<char>> = raw_rows.iter().map(|r| r.chars().collect()).collect();
    if let Some(separator) = separator {
        // An ordinary border from here on, as in docutils.
        for c in &mut grid[separator] {
            if *c == '=' {
                *c = '-';
            }
        }
    }

    let traced = match trace_cells(&grid) {
        Ok(traced) => traced,
        Err(UnclosedCell { top, left }) => {
            // The cell's first line rather than the border above it, which
            // is usually sound.
            let line = start_i + top + 1;
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableGridInconsistentColumnBoundary,
                format!(
                    "grid table: the borders around the cell at the table's column {} do not line up",
                    left + 1
                ),
                ctx.line_span(line, lines[line]),
            ));
            return None;
        }
    };

    let mut header_rows: Vec<TableRow> = traced
        .rows()
        .map(|row| TableRow {
            cells: row
                .into_iter()
                .map(|cell| TableCell {
                    colspan: traced.colspan(cell),
                    rowspan: traced.rowspan(cell),
                    content: parse_cell_content(
                        &grid,
                        cell,
                        start_i,
                        indent,
                        adornment_order,
                        diagnostics,
                        ctx,
                    ),
                })
                .collect(),
        })
        .collect();
    let body_rows = header_rows.split_off(separator.map_or(0, |row| traced.rows_above(row)));

    Some((
        raw_rows.len(),
        Node::Table {
            header_rows,
            body_rows,
            block: None,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::InlineNode;

    // --- try_parse_grid_table via parse() integration tests ---

    #[test]
    fn test_parse_grid_table_with_header() {
        // Given a table with one header row and one body row, no spans
        let input = "\
+------+------+
| A    | B    |
+======+======+
| a1   | b1   |
+------+------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        let Node::Table {
            header_rows,
            body_rows,
            ..
        } = &doc.nodes[0]
        else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert_eq!(header_rows.len(), 1);
        assert_eq!(body_rows.len(), 1);
        assert_eq!(header_rows[0].cells.len(), 2);
        assert_eq!(body_rows[0].cells.len(), 2);
        assert_eq!(header_rows[0].cells[0].colspan, 1);
        assert_eq!(header_rows[0].cells[0].rowspan, 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &header_rows[0].cells[0].content[0]
        {
            assert_eq!(inlines[0], InlineNode::Text("A".to_string()));
        } else {
            panic!("Expected Paragraph cell content");
        }
        if let Node::Paragraph {
            content: inlines, ..
        } = &body_rows[0].cells[1].content[0]
        {
            assert_eq!(inlines[0], InlineNode::Text("b1".to_string()));
        } else {
            panic!("Expected Paragraph cell content");
        }
    }

    #[test]
    fn test_parse_grid_table_without_header_row() {
        // Given — the spec says header rows are optional
        let input = "\
+------+------+
| a1   | b1   |
+------+------+
| a2   | b2   |
+------+------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let Node::Table {
            header_rows,
            body_rows,
            ..
        } = &doc.nodes[0]
        else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert!(header_rows.is_empty());
        assert_eq!(body_rows.len(), 2);
    }

    #[test]
    fn test_parse_grid_table_column_span() {
        // Given the spec's "Cells may span columns." example, reproduced
        // with original text
        let input = "\
+--------------+----------+-----------+-----------+
| row 1, col 1 | column 2 | column 3  | column 4  |
+--------------+----------+-----------+-----------+
| row 2        | Cells may span columns.          |
+--------------+----------+-----------+-----------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let Node::Table { body_rows, .. } = &doc.nodes[0] else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert_eq!(body_rows.len(), 2);
        let spanning_row = &body_rows[1];
        assert_eq!(spanning_row.cells.len(), 2);
        assert_eq!(spanning_row.cells[0].colspan, 1);
        assert_eq!(spanning_row.cells[1].colspan, 3);
        assert_eq!(spanning_row.cells[1].rowspan, 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &spanning_row.cells[1].content[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text("Cells may span columns.".to_string())
            );
        } else {
            panic!("Expected Paragraph cell content");
        }
    }

    #[test]
    fn test_parse_grid_table_row_span() {
        // Given the spec's row-span example (column 1 spans two grid rows,
        // column 0 does not), reproduced with original text. There are two
        // row-blocks here: "row 1, col 1"/"column 2" (no spans), then
        // "row 2"/"row 3" where column 1's cell spans both.
        let input = "\
+--------------+------------+
| row 1, col 1 | column 2   |
+--------------+------------+
| row 2        | Cells span |
+--------------+ two rows.  |
| row 3        |            |
+--------------+------------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let Node::Table { body_rows, .. } = &doc.nodes[0] else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert_eq!(body_rows.len(), 3);
        assert_eq!(body_rows[0].cells.len(), 2);

        // Second row-block: column 0 has its own "row 2" cell (rowspan 1)...
        assert_eq!(body_rows[1].cells.len(), 2);
        assert_eq!(body_rows[1].cells[0].rowspan, 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &body_rows[1].cells[0].content[0]
        {
            assert_eq!(inlines[0], InlineNode::Text("row 2".to_string()));
        } else {
            panic!("Expected Paragraph cell content");
        }
        // ...while column 1's cell spans both logical rows.
        assert_eq!(body_rows[1].cells[1].rowspan, 2);
        if let Node::Paragraph {
            content: inlines, ..
        } = &body_rows[1].cells[1].content[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text("Cells span\ntwo rows.".to_string())
            );
        } else {
            panic!("Expected Paragraph cell content");
        }

        // The third logical row only contributes column 0's cell — column 1
        // is already covered by the row-spanning cell above.
        assert_eq!(body_rows[2].cells.len(), 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &body_rows[2].cells[0].content[0]
        {
            assert_eq!(inlines[0], InlineNode::Text("row 3".to_string()));
        } else {
            panic!("Expected Paragraph cell content");
        }
    }

    #[test]
    fn test_parse_grid_table_rejects_unterminated_table() {
        // Given a table missing its closing border line — note the last
        // line is deliberately the same width as the rest, so this
        // exercises the "not terminated" check specifically, not the
        // width-mismatch check.
        let input = "+------+\n| a    |\n| a    |";

        // When
        let doc = parse_document("test.rst", input);

        // Then — falls back to a paragraph, with a diagnostic explaining why
        assert!(!matches!(doc.nodes[0], Node::Table { .. }));
        assert!(
            doc.diagnostics
                .iter()
                .any(|d| d.message.contains("not terminated by a border line"))
        );
    }

    #[test]
    fn test_parse_grid_table_rejects_misaligned_column_boundary() {
        // Given a table where one cell line is one character too wide,
        // shifting its trailing "|" out of alignment with the rest
        let input = "+------+------+\n| a    | b     |\n+------+------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then — falls back to a paragraph, with a diagnostic naming the
        // misaligned line
        assert!(!matches!(doc.nodes[0], Node::Table { .. }));
        assert!(
            doc.diagnostics
                .iter()
                .any(|d| d.message.contains("does not match the top border's width"))
        );
    }

    #[test]
    fn test_parse_grid_table_hierarchical_header_introduces_column_split_partway_through() {
        // Given a trimmed reproduction of a real CPython docs table
        // (Doc/c-api/apiabiversion.rst, "Bit-packing macros"): the top
        // border only shows 5 columns, and the header's second line
        // introduces a brand-new "+" boundary splitting the last column
        // into two sub-columns ("3.4.1a2" / "3.10.0"). The "=" divider and
        // every row below it already use that finer 6-column structure.
        let input = "\
+------------------+-------+----------------+-----------+--------------------------+
|                  | No.   |                |           | Example values           |
|                  | of    |                |           +-------------+------------+
| Argument         | bits  | Bit mask       | Bit shift | ``3.4.1a2`` | ``3.10.0`` |
+==================+=======+================+===========+=============+============+
| *major*          |   8   | ``0xFF000000`` | 24        | ``0x03``    | ``0x03``   |
+------------------+-------+----------------+-----------+-------------+------------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then — no diagnostics, and the header resolves into two logical
        // rows: one with four rowspan-2 cells plus a colspan-2 cell, and one
        // with the two sub-column cells.
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let Node::Table {
            header_rows,
            body_rows,
            ..
        } = &doc.nodes[0]
        else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert_eq!(header_rows.len(), 2);
        assert_eq!(header_rows[0].cells.len(), 5);
        for cell in &header_rows[0].cells[..4] {
            assert_eq!(cell.rowspan, 2);
            assert_eq!(cell.colspan, 1);
        }
        assert_eq!(header_rows[0].cells[4].colspan, 2);
        assert_eq!(header_rows[0].cells[4].rowspan, 1);
        assert_eq!(header_rows[1].cells.len(), 2);
        assert_eq!(body_rows.len(), 1);
        assert_eq!(body_rows[0].cells.len(), 6);
    }

    #[test]
    fn test_parse_grid_table_row_block_before_a_split_reads_as_implicit_colspan() {
        // Given a table whose top border only shows 2 columns, but a later
        // border (between the two body rows) introduces a 3rd column by
        // splitting the second one. The earlier row's "wide" cell has no
        // "|" at that not-yet-established boundary, so it must be resolved
        // as spanning both of the finer columns once the global column grid
        // is known.
        let input = "\
+-----+----------+
| A   | wide     |
+-----+-----+----+
| B   | C   | D  |
+-----+-----+----+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let Node::Table { body_rows, .. } = &doc.nodes[0] else {
            panic!("Expected Table, got {:?}", doc.nodes[0]);
        };
        assert_eq!(body_rows.len(), 2);
        assert_eq!(body_rows[0].cells.len(), 2);
        assert_eq!(body_rows[0].cells[0].colspan, 1);
        assert_eq!(body_rows[0].cells[1].colspan, 2);
        assert_eq!(body_rows[1].cells.len(), 3);
        for cell in &body_rows[1].cells {
            assert_eq!(cell.colspan, 1);
        }
    }

    /// The spans of every cell, by row, of the one table `input` holds.
    fn body_spans(input: &str) -> Vec<Vec<(usize, usize)>> {
        let doc = parse_document("test.rst", input);
        let [Node::Table { body_rows, .. }] = &doc.nodes[..] else {
            panic!("Expected one Table, got {:?}", doc.nodes);
        };
        body_rows
            .iter()
            .map(|row| row.cells.iter().map(|c| (c.colspan, c.rowspan)).collect())
            .collect()
    }

    #[test]
    fn test_parse_grid_table_reads_a_bar_in_a_cell_as_text() {
        // Given CPython's "Mapping Operators to Functions" (operator.rst):
        // the `|` of `a | b` lines up with a `+` in a later row's code
        let input = "\
+-----------------------+-------------------------+
| Concatenation         | ``seq1 + seq2``         |
+-----------------------+-------------------------+
| Bitwise Or            | ``a    | b``            |
+-----------------------+-------------------------+
| Alone                 | ``|``                   |
+-----------------------+-------------------------+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        assert_eq!(body_spans(input), vec![vec![(1, 1), (1, 1)]; 3]);
    }

    #[test]
    fn test_parse_grid_table_reads_dashes_between_plus_signs_in_a_cell_as_text() {
        // Given a border-like run inside a cell, not reaching its sides
        let input = "\
+---------+---+
| a +---+ | b |
| c       | d |
+---------+---+";

        // When
        let spans = body_spans(input);

        // Then
        assert_eq!(spans, vec![vec![(1, 1), (1, 1)]]);
    }

    #[test]
    fn test_parse_grid_table_whose_first_row_is_all_bars_is_no_title() {
        // Given a second line that could underline the first
        let input = "+---+\n|||||\n+---+";

        // When
        let spans = body_spans(input);

        // Then
        assert_eq!(spans, vec![vec![(1, 1)]]);
    }

    #[test]
    fn test_parse_grid_table_keeps_a_row_with_no_text_line() {
        // Given two borders with nothing between them
        let input = "+---+---+\n+---+---+";

        // When
        let spans = body_spans(input);

        // Then — as in docutils, a row of empty cells
        assert_eq!(spans, vec![vec![(1, 1), (1, 1)]]);
    }

    #[test]
    fn test_parse_grid_table_reports_borders_that_do_not_close() {
        // Given an indented table where `b` spans two rows, but the `|` on
        // its left is missing in the second
        let input = "\
Text

  +---+---+
  | a | b |
  +---+   |
  | c     |
  +---+---+";

        // When
        let doc = parse_document("test.rst", input);

        // Then — at the first line of the cell that does not close
        let [diagnostic] = &doc.diagnostics[..] else {
            panic!("Expected one diagnostic, got {:?}", doc.diagnostics);
        };
        assert_eq!(
            diagnostic.code,
            DiagnosticCode::TableGridInconsistentColumnBoundary
        );
        assert_eq!(diagnostic.span.map(|span| span.start.line), Some(4));
        assert!(diagnostic.message.contains("column 5"), "{diagnostic:?}");
    }

    #[test]
    fn test_parse_grid_table_reports_a_second_header_separator() {
        // Given
        let input = "+---+\n| a |\n+===+\n| b |\n+===+\n| c |\n+---+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(!matches!(doc.nodes[0], Node::Table { .. }));
        assert_eq!(
            doc.diagnostics[0].code,
            DiagnosticCode::TableGridMultipleHeaderSeparators
        );
        assert_eq!(doc.diagnostics[0].span.map(|span| span.start.line), Some(5));
    }

    #[test]
    fn test_parse_grid_table_reports_a_table_of_only_a_header() {
        // Given
        let input = "+---+\n| a |\n+===+";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        assert!(!matches!(doc.nodes[0], Node::Table { .. }));
        assert_eq!(doc.diagnostics[0].code, DiagnosticCode::TableGridNoBodyRows);
    }
}
