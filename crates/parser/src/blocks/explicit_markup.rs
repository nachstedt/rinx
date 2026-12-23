//! What every explicit markup block — a directive, target, substitution
//! definition or comment — shares: its `.. ` start, placing what is
//! written in it, which may wrap over its lines, and the blank line it ends at.

use std::ops::Range;

use rinx_ast::{DiagnosticCode, Span};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::block_marker::opens_explicit_markup;
use super::indented_block::{ends_without_blank_line, missing_blank_line};

/// The text after the explicit markup start of `line`: `..` and any number
/// of spaces, docutils' `\.\.[ ]+`. `None` when `line` starts otherwise, so
/// for `...` and for a bare `..` too.
pub(crate) fn explicit_markup_text(line: &str) -> Option<&str> {
    let after_dots = line.trim_start().strip_prefix(".. ")?;
    Some(after_dots.trim_start_matches(' '))
}

/// Exactly the characters `part` — a byte range of `text`, the lines from
/// the `i`th on joined by line breaks — takes.
pub(crate) fn span_in_block(
    text: &str,
    part: Range<usize>,
    ctx: &ParseCtx<'_>,
    i: usize,
) -> Option<Span> {
    let place = |offset: usize| {
        let before = &text[..offset];
        let line_start = before.rfind('\n').map_or(0, |end| end + 1);
        ctx.position(
            i + before.matches('\n').count(),
            before[line_start..].chars().count(),
        )
    };
    Some(place(part.start)?.to(place(part.end)?))
}

/// Reports the explicit markup block on `lines[start..end]`, if it is one,
/// when other text follows it directly — docutils' `explicit_list`, which any
/// further explicit markup continues.
///
/// Placed on `lines[reported_on]`, which has to be a line a `.. noqa:` above
/// the block covers.
pub(super) fn report_explicit_markup_end(
    lines: &[&str],
    Range { start, end }: Range<usize>,
    reported_on: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    if opens_explicit_markup(lines[start])
        && ends_without_blank_line(lines, end)
        && !opens_explicit_markup(lines[end])
    {
        diagnostics.push(missing_blank_line(
            DiagnosticCode::ExplicitMarkupNoBlankLine,
            "Explicit markup",
            ctx.line_span(reported_on, lines[reported_on].trim_end()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Position;

    #[test]
    fn test_explicit_markup_text_skips_any_number_of_spaces() {
        // Given / When / Then
        assert_eq!(explicit_markup_text(".. _a:"), Some("_a:"));
        assert_eq!(explicit_markup_text("..   _a:"), Some("_a:"));
        assert_eq!(explicit_markup_text("  .. a"), Some("a"));
        for line in ["..", "... a", "..a", "a"] {
            assert_eq!(explicit_markup_text(line), None, "{line}");
        }
    }

    #[test]
    fn test_span_in_block_counts_lines_and_characters() {
        // Given — `é` takes two bytes
        let text = "a\n é b";

        // When
        let span = span_in_block(text, 3..text.len(), &ParseCtx::default(), 2);

        // Then
        assert_eq!(
            span,
            Some(Span::new(Position::new(4, 2), Position::new(4, 5)))
        );
    }

    #[test]
    fn test_report_explicit_markup_end_needs_explicit_markup_then_other_text() {
        // Given
        let reports = |lines: &[&str]| {
            let mut diagnostics = Diagnostics::default();
            report_explicit_markup_end(lines, 0..1, 1, &mut diagnostics, &ParseCtx::default());
            !diagnostics.is_empty()
        };

        // When / Then
        assert!(reports(&[".. c", "text"]));
        for lines in [
            ["- a", "text"],
            [".. c", ""],
            [".. c", ".. d"],
            [".. c", "__ d"],
        ] {
            assert!(!reports(&lines), "for {lines:?}");
        }
    }
}
