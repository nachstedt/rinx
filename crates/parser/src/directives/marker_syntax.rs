//! Recording a directive's marker and block for an editor: the block it
//! folds and the name it colours — see [`rinx_ast::SyntaxTable`].
//!
//! Recorded once, where a marker is recognized, so a directive the build
//! does not know folds and is coloured like any other.

use crate::context::ParseCtx;
use rinx_ast::{BlockKind, TokenKind, TokenModifier, TokenModifiers};

use super::body::DirectiveBody;
use super::marker::DirectiveMarker;
use super::substitution::split_substitution_marker;

/// Records the directive whose marker is `line`, split into `marker`, at index
/// `index` of the slice `ctx` positions, with `body` below it.
pub(in crate::directives) fn record_marker_syntax(
    line: &str,
    index: usize,
    marker: &DirectiveMarker<'_>,
    body: &DirectiveBody<'_>,
    ctx: &ParseCtx<'_>,
) {
    let last = match body.lines.last() {
        Some(text) => (index + body.first_line_offset + body.lines.len(), *text),
        None => (index, line),
    };
    ctx.record_block(BlockKind::Directive, ctx.lines_span(index, last.0, last.1));
    let name = marker.name;
    let column = line[..marker.name_start].chars().count();
    let end = line[..marker.end].chars().count();
    let token = |kind, modifiers, start: usize, end: usize| {
        let span = ctx
            .position(index, start)
            .zip(ctx.position(index, end))
            .map(|(start, end)| start.to(end));
        ctx.record_token(kind, modifiers, span);
    };
    let declared = TokenModifiers::NONE.with(TokenModifier::Declaration);
    match substitution_split(name) {
        Some(inner_offset) => {
            // `|name|` is the substitution defined, the rest the directive
            // defining it.
            let bars = name[..inner_offset].trim_end().chars().count();
            token(TokenKind::Substitution, declared, column, column + bars);
            let inner = column + name[..inner_offset].chars().count();
            token(TokenKind::Directive, TokenModifiers::NONE, inner, end);
        }
        None => token(TokenKind::Directive, TokenModifiers::NONE, column, end),
    }
}

/// Where the directive's name starts within a substitution definition's
/// `|name| directive`, or `None` when `name` is no such marker.
fn substitution_split(name: &str) -> Option<usize> {
    let (_, inner) = split_substitution_marker(name)?;
    Some(name.len() - inner.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::marker::read_directive_marker;
    use crate::syntax_recorder::SyntaxRecorder;
    use rinx_ast::{Domain, Position, Span, SyntaxBlock, SyntaxToken};

    fn span(line: u32, start: u32, end: u32) -> Span {
        Span::new(Position::new(line, start), Position::new(line, end))
    }

    fn recorded(lines: &[&str]) -> rinx_ast::SyntaxTable {
        let base = ParseCtx::with_domain(Domain::Py);
        let recorder = SyntaxRecorder::default();
        let ctx = base.with_syntax_recorder(&recorder);
        let body = super::super::body::collect_directive_body(lines, 1, 0);
        let marker = read_directive_marker(lines[0], &ctx).unwrap();
        record_marker_syntax(lines[0], 0, &marker, &body, &ctx);
        recorder.into_source_map().syntax
    }

    #[test]
    fn test_substitution_split_finds_the_inner_directive() {
        // Given / When / Then
        assert_eq!(substitution_split("|name| replace"), Some(7));
        assert_eq!(substitution_split("note"), None);
    }

    #[test]
    fn test_record_marker_syntax_records_the_block_to_its_last_written_line() {
        // Given a directive whose body ends before a trailing blank line
        let lines = [".. note::", "", "   First.", "   Last.", "", "After."];

        // When
        let table = recorded(&lines);

        // Then
        assert_eq!(
            table.blocks,
            vec![SyntaxBlock {
                kind: BlockKind::Directive,
                lines: Span::new(Position::new(1, 1), Position::new(4, 9)),
            }]
        );
        assert_eq!(
            table.tokens,
            vec![SyntaxToken {
                kind: TokenKind::Directive,
                modifiers: TokenModifiers::NONE,
                span: span(1, 4, 10),
            }]
        );
    }

    #[test]
    fn test_record_marker_syntax_records_a_bodiless_directive_on_its_line() {
        // Given
        let lines = [".. image:: logo.png", "After."];

        // When
        let table = recorded(&lines);

        // Then
        assert_eq!(table.blocks[0].lines, span(1, 1, 20));
    }

    #[test]
    fn test_record_marker_syntax_splits_a_substitution_definition() {
        // Given
        let lines = [".. |name| replace:: text"];

        // When
        let table = recorded(&lines);

        // Then
        assert_eq!(
            table.tokens,
            vec![
                SyntaxToken {
                    kind: TokenKind::Substitution,
                    modifiers: TokenModifiers::NONE.with(TokenModifier::Declaration),
                    span: span(1, 4, 10),
                },
                SyntaxToken {
                    kind: TokenKind::Directive,
                    modifiers: TokenModifiers::NONE,
                    span: span(1, 11, 20),
                },
            ]
        );
    }
}
