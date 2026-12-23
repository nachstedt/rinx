//! The `.. noqa:` comments waiting for the block they silence.

use rinx_ast::{Diagnostic, DiagnosticCode, Span, SuppressionCodes, SuppressionSite};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::comment::parse_noqa_comment;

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
        let Some(noqa) = parse_noqa_comment(line) else {
            return;
        };
        let span = ctx.line_span(i, line.trim_end());
        for unknown in &noqa.unknown {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::NoqaUnknownCode,
                format!(
                    "'{unknown}' is not a diagnostic code, so this `.. noqa:` suppresses nothing"
                ),
                span,
            ));
        }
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
        let comment = self
            .comments
            .iter()
            .rev()
            .find(|(codes, _)| matches!(codes, SuppressionCodes::Only(_)))
            .and_then(|(_, line)| *line);
        let site = SuppressionSite { block, comment };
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
