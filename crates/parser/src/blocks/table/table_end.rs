//! What follows a table directly, shared by grid and simple tables.

use crate::blocks::indented_block::ends_without_blank_line;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use rinx_ast::{Diagnostic, DiagnosticCode};

/// Reports the table ending above `lines[end]` when that line is not blank, as
/// docutils' `table_top` does. The line starts the next block either way.
pub(in crate::blocks) fn report_no_blank_line_after_table(
    code: DiagnosticCode,
    lines: &[&str],
    end: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    if ends_without_blank_line(lines, end) {
        // On the table's last line, where a `.. noqa:` above it applies.
        diagnostics.push(Diagnostic::at(
            code,
            "blank line required after table",
            ctx.line_span(end - 1, lines[end - 1].trim_end()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;

    #[test]
    fn test_report_no_blank_line_after_table_only_for_a_line_directly_below() {
        // Given a table's last line above text, a blank line and nothing
        for (lines, expected) in [
            (&["+---+", "text"][..], Some(1)),
            (&["+---+", "", "text"], None),
            (&["+---+"], None),
        ] {
            let mut diagnostics = Diagnostics::default();

            // When
            report_no_blank_line_after_table(
                DiagnosticCode::TableGridNoBlankLine,
                lines,
                1,
                &mut diagnostics,
                &ParseCtx::with_domain(Domain::Py),
            );

            // Then
            let line = diagnostics
                .iter()
                .next()
                .and_then(|d| d.span)
                .map(|span| span.start.line);
            assert_eq!(line, expected, "for {lines:?}");
        }
    }
}
