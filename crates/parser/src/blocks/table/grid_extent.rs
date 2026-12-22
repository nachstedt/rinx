//! Which lines belong to a grid table, as docutils' `isolate_grid_table`
//! decides before it looks at any cell.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use rinx_ast::{Diagnostic, DiagnosticCode};

use super::geometry::{is_grid_table_top, is_header_separator};

/// The end of the lines from `start` on that may belong to a grid table: the
/// first line that does not start with a border character, be it blank,
/// indented or text.
pub(super) fn left_edge_end(lines: &[&str], start: usize) -> usize {
    lines[start..]
        .iter()
        .position(|line| !line.starts_with(['+', '|']))
        .map_or(lines.len(), |length| start + length)
}

/// The end of the table that starts at `start` and whose left edge reaches to
/// `edge_end`: below its last border, as in docutils' `isolate_grid_table`.
/// `None` when no border closes it.
///
/// A table that ends in a header separator is let through when no other border
/// could close it, for the caller to say what is wrong with it.
///
/// docutils goes on two lines too high after cutting a table at an earlier
/// border, and so reads the table's last row and border a second time. That is
/// a slip in its line counting, not reproduced here.
pub(super) fn closed_table_end(lines: &[&str], start: usize, edge_end: usize) -> Option<usize> {
    let is_border = |at: usize| is_grid_table_top(lines[at].trim_end());
    let last = edge_end - 1;
    if last == start {
        return None;
    }
    if is_border(last) {
        return Some(edge_end);
    }
    (start + 2..last)
        .rev()
        .find(|&at| is_border(at))
        .map(|border| border + 1)
        .or_else(|| is_header_separator(lines[last].trim_end()).then_some(edge_end))
}

/// Reports the table from `start` on, whose left edge ends at `edge_end`
/// without a border that closes it.
pub(super) fn report_unclosed_table(
    lines: &[&str],
    start: usize,
    edge_end: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let next = lines
        .get(edge_end)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.trim_end());
    diagnostics.push(match next {
        Some(next) if next.starts_with(char::is_whitespace) => Diagnostic::at(
            DiagnosticCode::TableGridInconsistentIndent,
            "grid table: this line is indented further than the table's top border",
            ctx.line_span(edge_end, next),
        ),
        Some(_) => Diagnostic::at(
            DiagnosticCode::TableGridUnterminated,
            "grid table: not terminated by a border line — it ends above the line that does not start with `+` or `|`",
            ctx.lines_span(start, edge_end - 1, lines[edge_end - 1].trim_end()),
        ),
        None => Diagnostic::at(
            DiagnosticCode::TableGridUnterminated,
            "grid table: not terminated by a border line",
            ctx.lines_span(start, edge_end - 1, lines[edge_end - 1].trim_end()),
        ),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- left_edge_end ---

    #[test]
    fn test_left_edge_end_stops_at_a_blank_an_indented_and_a_text_line() {
        // Given
        let tables = [
            ["+---+", "| a |", ""],
            ["+---+", "| a |", " | b |"],
            ["+---+", "| a |", "text"],
            ["+---+", "| a |", "+---+"],
        ];

        // When
        let ends = tables.map(|lines| left_edge_end(&lines, 0));

        // Then
        assert_eq!(ends, [2, 2, 2, 3]);
    }

    // --- closed_table_end ---

    #[test]
    fn test_closed_table_end_is_below_the_last_border() {
        // Given a closed table, one with a row below its last border, and one
        // whose last line is a header separator below an ordinary border
        let tables: [&[&str]; 3] = [
            &["+---+", "| a |", "+---+", "| b |", "+---+"],
            &["+---+", "| a |", "+---+", "| b |"],
            &["+---+", "| a |", "+---+", "| b |", "+===+"],
        ];

        // When
        let ends = tables.map(|lines| closed_table_end(lines, 0, lines.len()));

        // Then
        assert_eq!(ends, [Some(5), Some(3), Some(3)]);
    }

    #[test]
    fn test_closed_table_end_is_none_without_a_border_to_close_it() {
        // Given a lone border, a row without one below, and — as in docutils —
        // a second line that is a border but not the last line
        let tables: [&[&str]; 3] = [
            &["+---+"],
            &["+---+", "| a |"],
            &["+---+", "+---+", "| a |"],
        ];

        // When
        let ends = tables.map(|lines| closed_table_end(lines, 0, lines.len()));

        // Then
        assert_eq!(ends, [None; 3]);
    }

    #[test]
    fn test_closed_table_end_lets_a_table_of_only_a_header_through() {
        // Given
        let lines = ["+---+", "| a |", "+===+"];

        // When / Then
        assert_eq!(closed_table_end(&lines, 0, 3), Some(3));
    }

    // --- report_unclosed_table ---

    #[test]
    fn test_report_unclosed_table_names_what_ended_it() {
        // Given an unclosed table above nothing, text and an indented line
        for (next, code, line, words) in [
            (
                None,
                DiagnosticCode::TableGridUnterminated,
                1,
                "border line",
            ),
            (
                Some("text"),
                DiagnosticCode::TableGridUnterminated,
                1,
                "does not start with",
            ),
            (
                Some(" | b |"),
                DiagnosticCode::TableGridInconsistentIndent,
                3,
                "indented further",
            ),
        ] {
            let lines: Vec<&str> = ["+---+", "| a |"].into_iter().chain(next).collect();
            let mut diagnostics = Diagnostics::default();

            // When
            report_unclosed_table(
                &lines,
                0,
                2,
                &mut diagnostics,
                &ParseCtx::with_domain(rinx_ast::Domain::Py),
            );

            // Then
            assert_eq!(diagnostics[0].code, code);
            assert!(diagnostics[0].message.contains(words));
            assert_eq!(diagnostics[0].span.map(|span| span.start.line), Some(line));
        }
    }
}
