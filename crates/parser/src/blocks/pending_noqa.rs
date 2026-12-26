//! The `.. noqa:` comments, `% noqa:` in Markdown, waiting for the block they
//! silence.

use std::ops::Range;

use rinx_ast::{Diagnostic, DiagnosticCode, Position, Span, SuppressionCodes, SuppressionSite};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::comment::{NoqaComment, parse_noqa_comment, parse_noqa_text};

/// The `.. noqa:` comments seen since the last block.
///
/// They accumulate rather than replace one another so that two written in a
/// row both apply, and blank lines and other comments leave them waiting — a
/// suppression is nearly always separated from its block by one. Each keeps
/// its line, which an editor adds a further code to.
#[derive(Debug, Default)]
pub(crate) struct PendingNoqa {
    comments: Vec<(SuppressionCodes, Option<Span>)>,
}

impl PendingNoqa {
    /// Whether no comment is waiting.
    pub(crate) fn is_empty(&self) -> bool {
        self.comments.is_empty()
    }

    /// Takes in `line`, the line `i` of `ctx`'s, if it is a `.. noqa:`,
    /// reporting each id in it that is no diagnostic code.
    pub(crate) fn read(
        &mut self,
        line: &str,
        i: usize,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) {
        if let Some(noqa) = parse_noqa_comment(line) {
            let span = ctx.line_span(i, line.trim_end());
            self.keep(noqa, ".. noqa:", span, diagnostics);
        }
    }

    /// [`Self::read`] for the `text` behind the `%` of a Markdown comment line
    /// written at `span`.
    pub(crate) fn read_markdown(
        &mut self,
        text: &str,
        span: Option<Span>,
        diagnostics: &mut Diagnostics,
    ) {
        if let Some(noqa) = parse_noqa_text(text) {
            self.keep(noqa, "% noqa:", span, diagnostics);
        }
    }

    /// Lets `noqa`, written at `span` as `spelling`, wait for the next block,
    /// and reports each id in it that is no diagnostic code.
    fn keep(
        &mut self,
        noqa: NoqaComment,
        spelling: &str,
        span: Option<Span>,
        diagnostics: &mut Diagnostics,
    ) {
        diagnostics.extend(noqa.unknown.iter().map(|unknown| {
            Diagnostic::at(
                DiagnosticCode::NoqaUnknownCode,
                format!(
                    "'{unknown}' is not a diagnostic code, so this `{spelling}` suppresses nothing"
                ),
                span,
            )
        }));
        self.comments.push((noqa.codes, span));
    }

    /// Resolves every waiting comment onto the block just read, which spans
    /// `consumed` lines from `start`, and records the block as one a
    /// `.. noqa:` written before it would cover.
    ///
    /// This is where the scope rule lives: a suppression applies to the *next*
    /// block, so it is only turned into a line range once that block's extent
    /// is known. Because `parse_blocks` recurses, a `.. noqa:` written inside
    /// a directive body or a list item resolves against that nested block, and
    /// one written before a container covers everything nested in it. Both the
    /// suppressions and the recorded site go through
    /// [`SuppressionSite::suppression`], so a comment an editor writes where
    /// the site says covers what the parser reads it as covering.
    pub(crate) fn resolve(
        &mut self,
        start: usize,
        consumed: usize,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) {
        // A block with no source position cannot be suppressed by line, so the
        // waiting comments are dropped rather than pinned to an invented range.
        let Some(block) = ctx.lines_span(start, start + consumed.saturating_sub(1), "") else {
            self.comments.clear();
            return;
        };
        self.resolve_onto(block, diagnostics, ctx);
    }

    /// [`Self::resolve`] for a block of Markdown whose first character stands at
    /// `first`: a line of it is known with the marks of its lists and quotes.
    pub(crate) fn resolve_from(
        &mut self,
        first: Option<Position>,
        lines: Range<usize>,
        diagnostics: &mut Diagnostics,
        ctx: &ParseCtx<'_>,
    ) {
        let last = lines.end.saturating_sub(1).max(lines.start);
        let Some(mut block) = ctx.lines_span(lines.start, last, "") else {
            self.comments.clear();
            return;
        };
        block.start = first.unwrap_or(block.start);
        self.resolve_onto(block, diagnostics, ctx);
    }

    /// Resolves every waiting comment onto the block written over `block`.
    fn resolve_onto(&mut self, block: Span, diagnostics: &mut Diagnostics, ctx: &ParseCtx<'_>) {
        let comment = self
            .comments
            .iter()
            .rev()
            .find(|(codes, _)| matches!(codes, SuppressionCodes::Only(_)))
            .and_then(|(_, line)| *line);
        let site = SuppressionSite {
            block,
            comment,
            format: ctx.format(),
        };
        ctx.record_suppression_site(site);
        for (codes, _) in self.comments.drain(..) {
            diagnostics.suppress(site.suppression(codes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_keeps_noqa_comments_only() {
        // Given
        let mut noqa = PendingNoqa::default();
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::default();

        // When / Then
        noqa.read(".. a comment", 0, &mut diagnostics, &ctx);
        assert!(noqa.is_empty());
        noqa.read(".. noqa: nope", 1, &mut diagnostics, &ctx);
        assert!(!noqa.is_empty());
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, DiagnosticCode::NoqaUnknownCode);
    }

    #[test]
    fn test_read_markdown_reads_the_same_codes_and_names_its_own_comment() {
        // Given
        let mut noqa = PendingNoqa::default();
        let mut diagnostics = Diagnostics::default();

        // When / Then
        for text in [" noqa-ish", " a noqa", ""] {
            noqa.read_markdown(text, None, &mut diagnostics);
            assert!(noqa.is_empty(), "{text}");
        }
        noqa.read_markdown(" noqa: nope, link.broken-ref", None, &mut diagnostics);
        assert_eq!(noqa.comments.len(), 1);
        assert_eq!(
            diagnostics[0].message,
            "'nope' is not a diagnostic code, so this `% noqa:` suppresses nothing"
        );
    }

    #[test]
    fn test_resolve_covers_the_blocks_lines_with_every_waiting_comment() {
        // Given
        let mut noqa = PendingNoqa::default();
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::default();
        noqa.read(".. noqa: link.broken-ref", 0, &mut diagnostics, &ctx);
        noqa.read(".. noqa", 1, &mut diagnostics, &ctx);

        // When
        noqa.resolve(3, 2, &mut diagnostics, &ctx);

        // Then
        assert!(noqa.is_empty());
        let lines: Vec<_> = diagnostics
            .suppressions()
            .iter()
            .map(|suppression| (suppression.start_line, suppression.end_line))
            .collect();
        assert_eq!(lines, [(4, 5), (4, 5)]);
    }
}
