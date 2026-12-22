//! The indented block below — or beside — a construct's marker: which lines
//! belong to it and how far they are dedented. Ported from docutils'
//! `StringList.get_indented` and its three callers in `StateMachineWS`, which
//! every list item, definition and block quote reads its body through.
//!
//! The indentation is the *least* of the lines whose indentation is open, not
//! the first line's: a first line indented deeper is a block quote inside the
//! block rather than what ends it at the next line.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::headings::Adornment;
use crate::indent::{common_indent, indent_width, strip_indent};
use rinx_ast::{Diagnostic, DiagnosticCode, Node, Span};

use super::parse_blocks;

/// One construct's indented block: its lines, dedented, and where they were
/// written.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct IndentedBlock<'a> {
    /// The block's lines, each dedented and right-trimmed, with no blank line
    /// at either end. Empty when the marker owns nothing.
    pub(super) lines: Vec<&'a str>,
    /// Index of the block's first line in the slice it was read from.
    pub(super) first_line: usize,
    /// The column the first line starts at, when it shares the marker's line
    /// and so sits apart from the lines below it.
    pub(super) first_line_column: Option<usize>,
    /// How many characters were stripped from every line but a hanging first.
    pub(super) indent: usize,
    /// Index of the first line after the block, blank lines it ends with
    /// included.
    pub(super) end: usize,
}

impl<'a> IndentedBlock<'a> {
    /// The block starting on `lines[start]`, itself indented past
    /// `outer_indent`: every following line that is blank or indented past
    /// `outer_indent` too — docutils' `get_indented`, which a definition and a
    /// block quote are read by.
    pub(super) fn starting_at(lines: &[&'a str], start: usize, outer_indent: usize) -> Self {
        let end = block_end(lines, start, outer_indent + 1);
        Self::from_lines(lines, start, end, common_indent(&lines[start..end]))
    }

    /// The block of a marker on `lines[marker]` whose text starts at `column`,
    /// or which stands alone on its line (`None`): that text, then every line
    /// that is blank or indented past `outer_indent`, at an indentation of
    /// their own — docutils' `get_first_known_indented`, which an option's
    /// description and the body of a bare bullet or enumerator are read by.
    pub(super) fn after_marker(
        lines: &[&'a str],
        marker: usize,
        outer_indent: usize,
        column: Option<usize>,
    ) -> Self {
        let Some(column) = column else {
            return Self::starting_at(lines, marker + 1, outer_indent);
        };
        let end = block_end(lines, marker + 1, outer_indent + 1);
        let below = &lines[marker + 1..end];
        let indent = if below.iter().all(|line| line.trim().is_empty()) {
            column
        } else {
            common_indent(below)
        };
        Self::hanging(lines, marker, end, column, indent)
    }

    /// The block of a marker on `lines[marker]` whose text starts at `column`,
    /// holding only the lines that are blank or indented at least as far —
    /// docutils' `get_known_indented`, which a list item with text beside its
    /// marker is read by.
    pub(super) fn aligned_with(lines: &[&'a str], marker: usize, column: usize) -> Self {
        let end = block_end(lines, marker + 1, column);
        Self::hanging(lines, marker, end, column, column)
    }

    /// The block of `lines[marker..end]`, `column` stripped from the first
    /// line and `indent` from the others.
    fn hanging(lines: &[&'a str], marker: usize, end: usize, column: usize, indent: usize) -> Self {
        let mut block = Self::from_lines(lines, marker, end, indent);
        block.lines[0] = strip_indent(lines[marker].trim_end(), column);
        block.first_line_column = Some(column);
        block
    }

    /// The block of `lines[start..end]`, `indent` stripped from each.
    fn from_lines(lines: &[&'a str], start: usize, end: usize, indent: usize) -> Self {
        let is_written = |at: &usize| !lines[*at].trim().is_empty();
        let first_line = (start..end).find(is_written).unwrap_or(end);
        let last_line = (first_line..end).rfind(is_written);
        Self {
            lines: last_line.map_or_else(Vec::new, |last| {
                lines[first_line..=last]
                    .iter()
                    .map(|line| strip_indent(line.trim_end(), indent))
                    .collect()
            }),
            first_line,
            first_line_column: None,
            indent,
            end,
        }
    }

    /// The context to parse the block's lines in: positioned at them, and
    /// taking no section titles, docutils' default for a nested parse.
    pub(super) fn context<'c>(&self, ctx: &ParseCtx<'c>) -> ParseCtx<'c> {
        match self.first_line_column {
            Some(column) => ctx.hanging(self.first_line, column, self.indent),
            None => ctx.nested(self.first_line, self.indent),
        }
        .without_section_titles()
    }

    /// Parses the block's lines as body elements, `ctx` being the context of
    /// the slice it was read from.
    pub(super) fn parse(
        &self,
        adornment_order: &mut Vec<Adornment>,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        parse_blocks(
            &self.lines,
            adornment_order,
            diagnostics,
            &self.context(ctx),
        )
    }
}

/// The index of the first line from `start` on that is neither blank nor
/// indented by at least `least` characters.
fn block_end(lines: &[&str], start: usize, least: usize) -> usize {
    (start..lines.len())
        .find(|&at| {
            let line = lines[at].trim_end();
            !line.is_empty() && indent_width(line) < least
        })
        .unwrap_or(lines.len())
}

/// Reports a `construct` whose lines end before `lines[end]` with no blank
/// line in between — docutils' `unindent_warning`. The end of the input ends
/// it as cleanly as a blank line does.
pub(super) fn report_missing_blank_line(
    code: DiagnosticCode,
    construct: &str,
    lines: &[&str],
    end: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    if ends_without_blank_line(lines, end) {
        // The last line consumed: the unindent is what follows it.
        let last = end - 1;
        diagnostics.push(missing_blank_line(
            code,
            construct,
            ctx.line_span(last, lines[last]),
        ));
    }
}

/// Whether text follows directly on a block ending before `lines[end]`, which
/// takes at least one line.
pub(super) fn ends_without_blank_line(lines: &[&str], end: usize) -> bool {
    let is_written = |at: usize| lines.get(at).is_some_and(|line| !line.trim().is_empty());
    is_written(end - 1) && is_written(end)
}

/// docutils' warning that a `construct` ends without a blank line, at `span`.
pub(super) fn missing_blank_line(
    code: DiagnosticCode,
    construct: &str,
    span: Option<Span>,
) -> Diagnostic {
    Diagnostic::at(
        code,
        format!("{construct} ends without a blank line; unexpected unindent."),
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ends_without_blank_line_needs_text_on_both_sides() {
        // Given / When / Then
        assert!(ends_without_blank_line(&["  a", "b"], 1));
        assert!(!ends_without_blank_line(&["  a", ""], 1));
        assert!(!ends_without_blank_line(&["", "b"], 1));
        assert!(!ends_without_blank_line(&["  a"], 1));
    }

    #[test]
    fn test_missing_blank_line_names_the_construct() {
        // Given / When
        let diagnostic = missing_blank_line(
            DiagnosticCode::LiteralBlockNoBlankLine,
            "Literal block",
            None,
        );

        // Then
        assert_eq!(
            diagnostic.message,
            "Literal block ends without a blank line; unexpected unindent."
        );
    }

    #[test]
    fn test_starting_at_dedents_by_the_least_indented_line() {
        // Given — a first line deeper than a later one
        let lines = ["Term", "     a", "", "   b", "", "End."];

        // When
        let block = IndentedBlock::starting_at(&lines, 1, 0);

        // Then — trailing blank lines are consumed but not kept
        assert_eq!(
            block,
            IndentedBlock {
                lines: vec!["  a", "", "b"],
                first_line: 1,
                first_line_column: None,
                indent: 3,
                end: 5,
            }
        );
    }

    #[test]
    fn test_starting_at_stops_at_the_outer_indentation() {
        // Given / When
        let block = IndentedBlock::starting_at(&["    a", "  b"], 0, 2);

        // Then
        assert_eq!((block.lines, block.end), (vec!["a"], 1));
    }

    #[test]
    fn test_after_marker_reads_the_lines_below_at_their_own_indent() {
        // Given
        let lines = ["-a  Desc", "  more", "", "    Para.", "", "-b  B"];

        // When
        let block = IndentedBlock::after_marker(&lines, 0, 0, Some(4));

        // Then
        assert_eq!(
            block,
            IndentedBlock {
                lines: vec!["Desc", "more", "", "  Para."],
                first_line: 0,
                first_line_column: Some(4),
                indent: 2,
                end: 5,
            }
        );
    }

    #[test]
    fn test_after_marker_keeps_the_column_when_nothing_follows() {
        // Given / When
        let block = IndentedBlock::after_marker(&["-a  Desc", "Para."], 0, 0, Some(4));

        // Then
        assert_eq!((block.lines, block.indent, block.end), (vec!["Desc"], 4, 1));
    }

    #[test]
    fn test_after_marker_alone_on_its_line_skips_the_blank_lines_below_it() {
        // Given
        let lines = ["-", "", "     a", "   b", "End."];

        // When
        let block = IndentedBlock::after_marker(&lines, 0, 0, None);

        // Then
        assert_eq!(
            block,
            IndentedBlock {
                lines: vec!["  a", "b"],
                first_line: 2,
                first_line_column: None,
                indent: 3,
                end: 4,
            }
        );
    }

    #[test]
    fn test_after_marker_alone_with_nothing_below_is_empty() {
        // Given / When
        let block = IndentedBlock::after_marker(&["-", "", "End."], 0, 0, None);

        // Then — the blank line still belongs to the item
        assert!(block.lines.is_empty());
        assert_eq!(block.end, 2);
    }

    #[test]
    fn test_aligned_with_holds_only_lines_reaching_the_column() {
        // Given
        let lines = ["-   a", "    b", "      c", "  d"];

        // When
        let block = IndentedBlock::aligned_with(&lines, 0, 4);

        // Then
        assert_eq!((block.lines, block.end), (vec!["a", "b", "  c"], 3));
    }

    #[test]
    fn test_context_places_a_hanging_first_line_apart_from_the_rest() {
        // Given
        let lines = ["-a  Desc", "  more"];
        let block = IndentedBlock::after_marker(&lines, 0, 0, Some(4));

        // When
        let ctx = block.context(&ParseCtx::default());

        // Then — columns are 1-based
        let column = |line| ctx.position(line, 0).map(|at| at.position.column);
        assert_eq!((column(0), column(1)), (Some(5), Some(3)));
    }

    #[test]
    fn test_parse_reads_the_lines_as_blocks() {
        // Given
        let block = IndentedBlock::starting_at(&["   a", "", "   b"], 0, 0);

        // When
        let nodes = block.parse(
            &mut Vec::new(),
            &mut Diagnostics::default(),
            &ParseCtx::default(),
        );

        // Then
        assert_eq!(nodes.len(), 2);
    }

    #[test]
    fn test_block_end_passes_blank_lines_and_stops_at_a_shallower_one() {
        // Given / When / Then
        assert_eq!(block_end(&["  a", "", " b"], 0, 2), 2);
        assert_eq!(block_end(&["  a", " "], 0, 2), 2);
    }

    #[test]
    fn test_report_missing_blank_line_reports_only_a_line_directly_below() {
        // Given
        let reported = |lines: &[&str], end| {
            let mut diagnostics = Diagnostics::default();
            report_missing_blank_line(
                DiagnosticCode::ListBulletNoBlankLine,
                "Bullet list",
                lines,
                end,
                &mut diagnostics,
                &ParseCtx::default(),
            );
            diagnostics.len()
        };

        // When / Then — a direct line, a blank line, the end of the input
        assert_eq!(reported(&["- a", "b"], 1), 1);
        assert_eq!(reported(&["- a", "", "b"], 2), 0);
        assert_eq!(reported(&["- a"], 1), 0);
    }
}
