//! Paragraphs: the text every line that opens no other construct lands in, and
//! where it ends. Ported from docutils' `Text.text`.

use crate::context::{ParseCtx, SectionTitles};
use crate::diagnostics::Diagnostics;
use crate::headings::{
    MalformedOverline, detect_adornment, find_malformed_overline, find_title_in_text,
    is_long_adornment,
};
use crate::inline::{SourceMap, parse_inline_text_mapped};
use rinx_ast::{BlockKind, CodeLanguage, Diagnostic, DiagnosticCode, Node, Span};

use super::block_marker::is_never_a_term;
use super::dispatch::written_extent;
use super::field_marker::split_field_marker;
use super::indented_block::report_missing_blank_line;
use super::literal_block::{collect_literal_block_body, paragraph_before_literal_marker};
use super::simple_table::is_simple_table_top;
use super::table::is_grid_table_top;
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

        if ends_field_list(lines, i, current_pos_line) {
            report_missing_blank_line(
                DiagnosticCode::ListFieldNoBlankLine,
                "Field list",
                lines,
                current_pos_line,
                diagnostics,
                ctx,
            );
            break;
        }
        if starts_block_below_refused(lines, i, current_pos_line)
            && detect_adornment(lines, current_pos_line).is_some()
        {
            break;
        }
    }
    report_title_in_text(lines, i, current_pos_line, diagnostics, ctx);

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
            classes: Vec::new(),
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

/// Whether the text from `lines[start]` on is a field list, shown as a
/// paragraph for want of support, that ends above the unindented `lines[at]`:
/// docutils ends one at any such line that is no further field.
fn ends_field_list(lines: &[&str], start: usize, at: usize) -> bool {
    let is_field = |line: &str| split_field_marker(line).is_some();
    is_field(lines[start])
        && lines.get(at).is_some_and(|line| {
            !line.trim().is_empty() && !line.starts_with([' ', '\t']) && !is_field(line)
        })
}

/// Whether docutils starts a new block at `lines[at]`, although no blank line
/// ends the text from `lines[start]` on, because that text is no paragraph
/// but a block shown as one: an overline without a title or underline.
fn starts_block_below_refused(lines: &[&str], start: usize, at: usize) -> bool {
    find_malformed_overline(lines, start)
        .is_some_and(|malformed| at == start + malformed.line_count())
}

/// Whether `line` could be the first line of a section title, were it the
/// first of its block: an overline, or text no marker makes another block of.
fn may_open_title(line: &str) -> bool {
    is_long_adornment(line) || !(is_never_a_term(line) || split_field_marker(line).is_some())
}

/// Reports the first section title written inside the paragraph of
/// `lines[start..end]`. docutils reads it as text without a word, since only a
/// block's first line can be a title, but its author most likely forgot the
/// blank line above it.
///
/// Only the first one: the blank line it asks for makes titles of the others
/// as well. A refused table or overline, shown as a paragraph, has been
/// reported already.
fn report_title_in_text(
    lines: &[&str],
    start: usize,
    end: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let first = lines[start].trim_end();
    if is_simple_table_top(first) || is_grid_table_top(first) {
        return;
    }
    let refused = find_malformed_overline(lines, start).map_or(1, MalformedOverline::line_count);
    let Some(title) = (start + refused..end)
        .filter(|at| may_open_title(lines[*at].trim_end()))
        .find_map(|at| find_title_in_text(lines, at))
        // A title directly below the last line starts a block of its own.
        .filter(|title| *title < end)
    else {
        return;
    };
    let message = match ctx.section_titles() {
        SectionTitles::Allowed => {
            "this looks like a section title, but is read as part of the paragraph directly \
             above it; put a blank line before it"
        }
        SectionTitles::Forbidden => {
            "this looks like a section title, but is read as part of the paragraph directly \
             above it; a section title may only stand at the top level of a document or section"
        }
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::HeadingNoBlankLine,
        message,
        ctx.line_span(title, lines[title].trim_end()),
    ));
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
    fn test_starts_block_below_refused_only_where_docutils_starts_one() {
        // Given
        let untitled = ["====", "a", "b", "c"];
        let adjacent = ["====", "----", "a", "b"];
        let starts = |lines: &[&str], start: usize| -> Vec<usize> {
            (start + 1..lines.len())
                .filter(|at| starts_block_below_refused(lines, start, *at))
                .collect()
        };

        // When / Then
        assert_eq!(starts(&untitled, 0), [3]);
        assert_eq!(starts(&adjacent, 0), [2]);
        assert!(starts(&["a", "b", "c"], 0).is_empty());
    }

    #[test]
    fn test_ends_field_list_only_at_an_unindented_line_that_is_no_field() {
        // Given
        let lines = ["T", ":a: x", ":b: y", "    z", "", "====", "d"];
        let ends = |start: usize| -> Vec<usize> {
            (start + 1..=lines.len())
                .filter(|at| ends_field_list(&lines, start, *at))
                .collect()
        };

        // When / Then — text, not being a field list, never ends as one
        assert_eq!(ends(1), [5, 6]);
        assert!(ends(0).is_empty());
    }

    #[test]
    fn test_may_open_title_only_for_an_overline_or_plain_text() {
        // Given / When / Then
        for line in ["====", "Title", "1. Title", "---"] {
            assert!(may_open_title(line), "for {line:?}");
        }
        for line in ["- a", "| a", ".. a", ":a: b", "===  ==="] {
            assert!(!may_open_title(line), "for {line:?}");
        }
    }

    #[test]
    fn test_report_title_in_text_leaves_the_first_line_and_refused_tables_alone() {
        // Given
        let reports = |lines: &[&str]| {
            let mut diagnostics = Diagnostics::default();
            report_title_in_text(
                lines,
                0,
                lines.len(),
                &mut diagnostics,
                &ParseCtx::default(),
            );
            diagnostics.len()
        };

        // When / Then
        assert_eq!(reports(&["a", "b", "====", "c", "----"]), 1);
        assert_eq!(reports(&["b", "====", "c"]), 0);
        assert_eq!(reports(&["====", "----", "b", "----"]), 1);
        assert_eq!(reports(&["===  ===", "b", "===="]), 0);
        assert_eq!(reports(&["+---+---+", "b", "===="]), 0);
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
