//! Paragraphs: the text every line that opens no other construct lands in, and
//! where it ends. Ported from docutils' `Text.text`.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::headings::{detect_adornment, is_long_adornment};
use crate::inline::{SourceMap, parse_inline_text_mapped};
use rinx_ast::{BlockKind, CodeLanguage, Diagnostic, DiagnosticCode, Node, Span};

use super::dispatch::written_extent;
use super::field_marker::split_field_marker;
use super::indented_block::report_missing_blank_line;
use super::literal_block::{collect_literal_block_body, paragraph_before_literal_marker};
use super::simple_table::is_simple_table_top;
use super::target::opens_target;

/// Parses the paragraph starting at `lines[i]`, and the literal block its
/// `::` introduces: the lines consumed and the nodes, one or two of them.
pub(super) fn parse_paragraph(
    lines: &[&str],
    i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (usize, Vec<Node>) {
    let mut paragraph_text = String::new();
    // Built alongside the joined text, because this loop is the only place
    // both forms exist at once: once the lines are trimmed and joined, which
    // line a byte offset came from is no longer recoverable.
    let mut map = SourceMap::none();
    let mut current_pos_line = i;

    while current_pos_line < lines.len() {
        let line = lines[current_pos_line].trim_end();
        if line.trim().is_empty() {
            break;
        }

        if !paragraph_text.is_empty() {
            paragraph_text.push('\n');
        }
        let trimmed = line.trim();
        map.push(
            paragraph_text.len(),
            trimmed,
            current_pos_line,
            // The leading whitespace `trim` just removed, in characters.
            line.chars().take_while(|c| c.is_whitespace()).count(),
        );
        paragraph_text.push_str(trimmed);
        current_pos_line += 1;

        let next_is_indented = lines
            .get(current_pos_line)
            .is_some_and(|next| !next.trim().is_empty() && next.starts_with([' ', '\t']));
        if opens_target(lines[i]) {
            // A malformed target is a paragraph of its own: it holds the
            // indented lines a target would, not the block directly below.
            if !next_is_indented {
                break;
            }
        } else if next_is_indented && !may_hold_indented_line(lines, i, current_pos_line) {
            report_unexpected_indentation(lines, current_pos_line, diagnostics, ctx);
            break;
        }

        // Peek at next line to ensure we don't consume a heading's text line or overline
        if current_pos_line < lines.len() && detect_adornment(lines, current_pos_line).is_some() {
            break;
        }
    }

    if let Some(kept) = paragraph_before_literal_marker(&paragraph_text) {
        let lit_start = current_pos_line;
        let (lit_consumed, content) =
            collect_literal_block_body(lines, lit_start, diagnostics, ctx);
        if lines[lit_start..lit_start + lit_consumed]
            .last()
            .is_some_and(|line| line.starts_with([' ', '\t']))
        {
            report_missing_blank_line(
                DiagnosticCode::LiteralBlockNoBlankLine,
                "Literal block",
                lines,
                lit_start + lit_consumed,
                diagnostics,
                ctx,
            );
        }
        let total_consumed = current_pos_line - i + lit_consumed;
        let literal_node = if let Some(content) = content {
            // Folded from the `::` line, as a directive is from its marker.
            let literal_lines = written_extent(lines, lit_start - 1, lit_consumed + 1, ctx);
            ctx.record_block(BlockKind::LiteralBlock, literal_lines);
            Some(Node::LiteralBlock {
                language: CodeLanguage::Inherit,
                content,
                block: ctx.record_block_lines(literal_lines),
            })
        } else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::LiteralBlockExpected,
                "Literal block expected; none found.",
                double_colon_span(lines[lit_start - 1], lit_start - 1, ctx),
            ));
            None
        };
        if kept.is_empty() {
            // A bare "::" is suppressed; emit only the literal block
            return (total_consumed, literal_node.into_iter().collect());
        }
        let inlines = parse_inline_text_mapped(kept, ctx.default_domain, &map, ctx);
        let paragraph = Node::Paragraph {
            content: inlines,
            block: ctx.record_block_lines(written_extent(lines, i, current_pos_line - i, ctx)),
        };
        let mut nodes = vec![paragraph];
        nodes.extend(literal_node);
        return (total_consumed, nodes);
    }

    let inlines = parse_inline_text_mapped(&paragraph_text, ctx.default_domain, &map, ctx);
    (current_pos_line - i, vec![Node::paragraph(inlines)])
}

/// Whether the text from `lines[start]` on, shown as a paragraph for want of a
/// better reading, goes on at the indented `lines[at]`: it does in a field,
/// whose list is not supported, and where docutils refuses all of it as one
/// malformed block, which has been reported: a simple table, and an overline
/// with the inset title below it.
fn may_hold_indented_line(lines: &[&str], start: usize, at: usize) -> bool {
    let first = lines[start].trim_end();
    split_field_marker(first).is_some()
        || is_simple_table_top(first)
        || (at == start + 1 && is_long_adornment(first))
}

/// Reports the paragraph that ends above `lines[indented]` because that line
/// is indented, as docutils' `Text.text` does.
///
/// Placed on the paragraph's last line, as a missing blank line is: the
/// indented line opens the next block, which no `.. noqa:` can be written
/// directly above.
fn report_unexpected_indentation(
    lines: &[&str],
    indented: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let last = indented - 1;
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::ParagraphUnexpectedIndentation,
        "Unexpected indentation: the next line is indented, which ends the paragraph; \
         align it with the paragraph, or put a blank line before it.",
        ctx.line_span(last, lines[last].trim_end()),
    ));
}

/// The span of the `::` ending `line`, the `local_line`-th of the slice being
/// parsed: where a missing literal block is reported, since that is what the
/// author would change, and inside the paragraph a `.. noqa:` before it covers.
fn double_colon_span(line: &str, local_line: usize, ctx: &ParseCtx<'_>) -> Option<Span> {
    let end = line.trim_end().chars().count();
    let start = ctx.position(local_line, end.saturating_sub(2))?;
    Some(start.to(ctx.position(local_line, end)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_double_colon_span_covers_the_two_trailing_colons() {
        // Given — the second line of a slice, with trailing whitespace
        let ctx = ParseCtx::default();

        // When
        let span = double_colon_span("  text::  ", 1, &ctx).expect("a span");

        // Then — 1-based columns 7 and 8, ending after the second colon
        assert_eq!(span.start, rinx_ast::Position::new(2, 7));
        assert_eq!(span.end, rinx_ast::Position::new(2, 9));
    }

    #[test]
    fn test_may_hold_indented_line_only_below_a_refused_or_unsupported_block() {
        // Given
        let below_first = |first| may_hold_indented_line(&[first, "  x"], 0, 1);
        let below_second = |first| may_hold_indented_line(&[first, "a", "  x"], 0, 2);

        // When / Then — an overline holds only the title directly below it
        assert!(below_first(":field: a") && below_second(":field: a"));
        assert!(below_first("===  ===") && below_second("===  ==="));
        assert!(below_first("====") && !below_second("===="));
        for text in ["Text", "+---+---+", ":func:`f`"] {
            assert!(!below_first(text) && !below_second(text), "for {text:?}");
        }
    }

    #[test]
    fn test_report_unexpected_indentation_points_at_the_line_above() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        report_unexpected_indentation(
            &["a", "b", "  c"],
            2,
            &mut diagnostics,
            &ParseCtx::default(),
        );

        // Then
        let span = diagnostics[0].span.expect("positioned");
        assert_eq!(
            diagnostics[0].code,
            DiagnosticCode::ParagraphUnexpectedIndentation
        );
        assert_eq!((span.start.line, span.end.column), (2, 2));
    }
}
