//! Hyperlink target parsing: the named `.. _label: destination` form and the
//! anonymous `.. __: destination` form, either of which may carry its
//! destination on the following indented line instead of inline. A
//! destination is a URI, or another target's name (`.. _a: b_`).

use std::ops::Range;

use rinx_ast::{
    Diagnostic, DiagnosticCode, Named, Node, Span, TargetName, TokenKind, TokenModifier,
    TokenModifiers,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::inline::{EscapedText, is_escaped_at, read_target_destination, unescape};

/// The marker every named target's line opens with.
const MARKER: &str = ".. _";

/// Parses the hyperlink target at `i`, if one starts there. A named target
/// records the span of its own line, which its label's definition is.
///
/// A `.. _` line that is no target is reported as docutils' "malformed
/// hyperlink target" and left to the block parsers after this one, so it
/// stays on the page as the paragraph it reads as.
pub(super) fn try_parse_target(
    lines: &[&str],
    i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let line = lines[i].trim();
    if let Some(rest) = line.strip_prefix(".. __:") {
        let mut uri = rest.trim().to_string();
        let mut consumed = 1;

        if uri.is_empty() && i + 1 < lines.len() {
            let next_line = lines[i + 1];
            if next_line.starts_with(' ') || next_line.starts_with('\t') {
                uri = next_line.trim().to_string();
                consumed = 2;
            }
        }

        if !uri.is_empty() {
            return Some((
                consumed,
                Node::AnonymousTarget {
                    destination: read_target_destination(&uri),
                },
            ));
        }
    }

    if !line.starts_with(MARKER) {
        return None;
    }

    let Some(parts) = split_named_target(line) else {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TargetMalformed,
            "malformed hyperlink target".to_string(),
            ctx.line_span(i, lines[i].trim_end()),
        ));
        return None;
    };
    let name = unescape(&EscapedText::new(line).as_str()[parts.name.clone()]);

    let mut uri = line[parts.destination..].trim().to_string();
    let mut consumed = 1;

    // If URI is empty on the same line, check the next line for an indented block
    if uri.is_empty() && i + 1 < lines.len() {
        let next_line = lines[i + 1];
        if next_line.starts_with(' ') || next_line.starts_with('\t') {
            uri = next_line.trim().to_string();
            consumed = 2;
        }
    }

    // An empty destination makes an internal target, labelling what
    // follows; anything else leads to a URI or to another target.
    let destination = (!uri.is_empty()).then(|| read_target_destination(&uri));

    let name_span = name_span(lines[i], parts.name, ctx, i);
    ctx.record_token(
        TokenKind::Reference,
        TokenModifiers::NONE.with(TokenModifier::Declaration),
        name_span,
    );
    Some((
        consumed,
        Node::Target {
            name: Named::new(TargetName::new(&name), ctx.record_name(name_span)),
            destination,
            block: ctx.record_block_lines(ctx.line_span(i, lines[i].trim_end())),
        },
    ))
}

/// Where the parts of a named target's line stand, as byte offsets into it.
#[derive(Debug, PartialEq, Eq)]
struct NamedTargetLine {
    /// The name as written, escapes included and backquotes excluded.
    name: Range<usize>,
    /// Just past the colon ending the name, where the destination begins.
    destination: usize,
}

/// Splits `line`, which opens with `.. _`, into its name and destination by
/// docutils' grammar (`Body.explicit.patterns.target`): a backquoted phrase,
/// or text up to a colon that is not escaped and is followed by whitespace or
/// the end of the line. So `.. _py:mod: url` names `py:mod`, as do
/// `.. _py\:mod: url` and `` .. _`py:mod`: url ``.
///
/// The scan runs over the escaped text, whose offsets are the line's own.
/// Blanks after the `_` and before the colon are skipped, deliberately more
/// lenient than docutils: it reads `.. _ name:` as a comment, silently
/// discarding what was evidently meant as a label.
fn split_named_target(line: &str) -> Option<NamedTargetLine> {
    let escaped = EscapedText::new(line);
    let text = escaped.as_str();
    let after_marker = text.get(MARKER.len()..)?;
    let start = MARKER.len() + (after_marker.len() - after_marker.trim_start().len());
    if text[start..].starts_with('`') {
        split_backquoted_name(text, start + 1)
    } else {
        split_simple_name(text, start)
    }
}

/// The name in backquotes opening at `open`, up to the earliest backquote
/// that closes it: one ending a name that neither starts nor ends with a
/// blank, nor ends in an escape, and is followed by the name's colon.
fn split_backquoted_name(text: &str, open: usize) -> Option<NamedTargetLine> {
    if text[open..].starts_with(char::is_whitespace) {
        return None;
    }
    text[open..]
        .match_indices('`')
        .map(|(offset, _)| open + offset)
        .filter(|&close| close > open && ends_a_name(text, close))
        .find_map(|close| {
            let destination = name_colon_end(text, close + 1)?;
            Some(NamedTargetLine {
                name: open..close,
                destination,
            })
        })
}

/// The name starting at `start`, up to the earliest colon that is not
/// escaped and is followed by a blank or the end: one whose name, without
/// the blanks before the colon, is not empty and ends in neither an escape
/// nor an unescaped colon.
fn split_simple_name(text: &str, start: usize) -> Option<NamedTargetLine> {
    text[start..]
        .match_indices(':')
        .map(|(offset, _)| start + offset)
        .filter(|&colon| !is_escaped_at(text, colon) && is_blank_or_end(&text[colon + 1..]))
        .find_map(|colon| {
            let end = start + text[start..colon].trim_end().len();
            let ends_in_colon = text[start..end].ends_with(':') && !is_escaped_at(text, end - 1);
            (end > start && ends_a_name(text, end) && !ends_in_colon).then_some(NamedTargetLine {
                name: start..end,
                destination: colon + 1,
            })
        })
}

/// Whether a name may end at `end` of `text`: its last character is neither
/// a blank nor an escaping backslash. docutils' `non_whitespace_escape_before`.
fn ends_a_name(text: &str, end: usize) -> bool {
    !text[..end].ends_with(char::is_whitespace) && !is_escaped_at(text, end)
}

/// Just past the colon ending a name at `from` of `text`, after any blanks,
/// when that colon is followed by a blank or the end.
fn name_colon_end(text: &str, from: usize) -> Option<usize> {
    let rest = &text[from..];
    let colon = from + (rest.len() - rest.trim_start().len());
    (text[colon..].starts_with(':') && is_blank_or_end(&text[colon + 1..])).then_some(colon + 1)
}

/// Whether `rest` is empty or opens with a blank.
fn is_blank_or_end(rest: &str) -> bool {
    rest.chars().next().is_none_or(char::is_whitespace)
}

/// Where the destination of the named target `text` opens with begins, as a
/// character index into it: just past the colon ending the target's name.
/// `None` when `text` holds no named target.
///
/// The same split the parser reads a target with, so an editor rewriting an
/// alias target's destination rewrites what the parser read.
#[must_use]
pub fn target_destination_start(text: &str) -> Option<usize> {
    let line = text.lines().next()?;
    let line = line.strip_suffix('\r').unwrap_or(line);
    let parts = split_named_target(line)?;
    Some(line[..parts.destination].chars().count())
}

/// Exactly the characters `name` — a byte range of the trimmed line — takes
/// on `line`, the `i`th.
fn name_span(line: &str, name: Range<usize>, ctx: &ParseCtx<'_>, i: usize) -> Option<Span> {
    let indent = line.len() - line.trim_start().len();
    let start = line[..indent + name.start].chars().count();
    let end = line[..indent + name.end].chars().count();
    Some(ctx.position(i, start)?.to(ctx.position(i, end)?))
}

#[cfg(test)]
mod tests {
    use rinx_ast::{Node, Position, Span};

    /// The lines `map` records for every named target in `nodes`, in
    /// document order.
    fn target_spans(nodes: &[Node], map: &rinx_ast::SourceMap) -> Vec<Option<Span>> {
        let mut spans = Vec::new();
        rinx_ast::walk_nodes(nodes, &mut |node| {
            if let Node::Target { block, .. } = node {
                spans.push(block.and_then(|id| map.block_lines(id)));
            }
        });
        spans
    }

    #[test]
    fn test_parse_records_a_targets_name_as_a_declared_reference() {
        // When
        let map = crate::blocks::parse_source_map("test.rst", "Intro\n\n.. _install:\n\nText.\n");

        // Then
        assert_eq!(
            map.syntax.tokens,
            vec![rinx_ast::SyntaxToken {
                kind: rinx_ast::TokenKind::Reference,
                modifiers: rinx_ast::TokenModifiers::NONE
                    .with(rinx_ast::TokenModifier::Declaration),
                span: Span::new(Position::new(3, 5), Position::new(3, 12)),
            }]
        );
    }

    #[test]
    fn test_parse_records_an_internal_targets_line() {
        // When
        let (doc, map) = crate::parse_placed("test.rst", "Intro\n\n.. _install:\n\nText.\n");

        // Then
        assert_eq!(
            target_spans(&doc.nodes, &map),
            vec![Some(Span::new(Position::new(3, 1), Position::new(3, 13)))]
        );
    }

    #[test]
    fn test_parse_records_a_target_with_its_destination_on_the_next_line_at_its_name() {
        // When
        let (doc, map) = crate::parse_placed("test.rst", ".. _docs:\n   https://example.org\n");

        // Then
        assert_eq!(
            target_spans(&doc.nodes, &map),
            vec![Some(Span::new(Position::new(1, 1), Position::new(1, 10)))]
        );
    }

    #[test]
    fn test_parse_records_a_nested_targets_position_in_the_document() {
        // Given — a target inside a note's body, indented by three columns
        let input = ".. note::\n\n   .. _inside:\n\n   Text.\n";

        // When
        let (doc, map) = crate::parse_placed("test.rst", input);

        // Then
        assert_eq!(
            target_spans(&doc.nodes, &map),
            vec![Some(Span::new(Position::new(3, 4), Position::new(3, 15)))]
        );
    }

    /// `input` parsed under the default context, with its source map.
    fn parse_with_map(path: &str, input: &str) -> crate::Parsed {
        crate::parse(path, input, &crate::ParseCtx::default())
    }

    /// The span of every named target's name in `parsed`, in document order.
    fn name_spans(parsed: &crate::Parsed) -> Vec<Option<Span>> {
        let mut spans = Vec::new();
        rinx_ast::walk_nodes(&parsed.document.nodes, &mut |node| {
            if let Node::Target { name, .. } = node {
                spans.push(name.id().and_then(|id| parsed.source_map.name_span(id)));
            }
        });
        spans
    }

    #[test]
    fn test_parse_records_exactly_a_targets_name() {
        // When
        let parsed = parse_with_map("test.rst", "Intro\n\n.. _install:\n\nText.\n");

        // Then — `install` takes columns 5 to 11
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(3, 5), Position::new(3, 12)))]
        );
    }

    #[test]
    fn test_parse_records_a_name_without_the_blanks_around_it() {
        // When
        let parsed = parse_with_map("test.rst", ".. _  Getting Started :\n\nText.\n");

        // Then
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(1, 7), Position::new(1, 22)))]
        );
    }

    #[test]
    fn test_parse_records_a_nested_targets_name_in_the_document() {
        // Given — a target inside a note's body, indented by three columns
        let input = ".. note::\n\n   .. _inside:\n\n   Text.\n";

        // When
        let parsed = parse_with_map("test.rst", input);

        // Then
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(3, 8), Position::new(3, 14)))]
        );
    }

    /// The name and destination of every named target `input` parses to.
    fn targets(input: &str) -> Vec<(String, Option<rinx_ast::LinkDestination>)> {
        let parsed = parse_with_map("test.rst", input);
        let mut found = Vec::new();
        rinx_ast::walk_nodes(&parsed.document.nodes, &mut |node| {
            if let Node::Target {
                name, destination, ..
            } = node
            {
                found.push((name.value().as_str().to_string(), destination.clone()));
            }
        });
        found
    }

    /// A URI destination of `text`.
    fn uri(text: &str) -> rinx_ast::LinkDestination {
        rinx_ast::LinkDestination::Uri(text.to_string())
    }

    #[test]
    fn test_parse_reads_a_colon_not_followed_by_a_blank_into_the_name() {
        // When / Then
        assert_eq!(
            targets(".. _py:mod: https://x.org\n"),
            vec![("py:mod".to_string(), Some(uri("https://x.org")))]
        );
    }

    #[test]
    fn test_parse_reads_an_escaped_colon_into_the_name() {
        // When / Then
        assert_eq!(
            targets(".. _py\\:mod: https://x.org\n"),
            vec![("py:mod".to_string(), Some(uri("https://x.org")))]
        );
    }

    #[test]
    fn test_parse_reads_a_backquoted_name_holding_a_colon() {
        // When / Then
        assert_eq!(
            targets(".. _`py: mod`: https://x.org\n"),
            vec![("py: mod".to_string(), Some(uri("https://x.org")))]
        );
    }

    #[test]
    fn test_parse_records_a_backquoted_name_inside_its_backquotes() {
        // When
        let parsed = parse_with_map("test.rst", ".. _`py:mod`: https://x.org\n");

        // Then — `py:mod` takes columns 6 to 11
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(1, 6), Position::new(1, 12)))]
        );
    }

    #[test]
    fn test_parse_records_an_escaped_name_as_written() {
        // When
        let parsed = parse_with_map("test.rst", ".. _py\\:mod: https://x.org\n");

        // Then — `py\:mod` takes columns 5 to 11
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(1, 5), Position::new(1, 12)))]
        );
    }

    /// The line of every `target.malformed` `input`'s parse reports.
    fn malformed_lines(input: &str) -> Vec<u32> {
        parse_with_map("test.rst", input)
            .document
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == rinx_ast::DiagnosticCode::TargetMalformed)
            .map(|diagnostic| diagnostic.span.map_or(0, |span| span.start.line))
            .collect()
    }

    #[test]
    fn test_parse_reports_a_target_line_whose_name_no_colon_ends() {
        // When / Then
        assert_eq!(malformed_lines("Intro.\n\n.. _foo\n"), vec![3]);
        assert_eq!(malformed_lines(".. _a:b\n"), vec![1]);
        assert_eq!(malformed_lines(".. _`a: b\n"), vec![1]);
    }

    #[test]
    fn test_parse_keeps_a_malformed_target_line_as_a_paragraph() {
        // When
        let parsed = parse_with_map("test.rst", ".. _a:b\n");

        // Then
        assert!(targets(".. _a:b\n").is_empty());
        assert!(matches!(
            parsed.document.nodes.as_slice(),
            [Node::Paragraph { .. }]
        ));
    }

    #[test]
    fn test_parse_reports_no_well_formed_target() {
        // When / Then
        assert!(
            malformed_lines(".. _a:\n\n.. _b: https://x.org\n\n.. __: https://y.org\n").is_empty()
        );
    }

    // --- split_named_target ---

    /// The name and destination `line` splits into, as text.
    fn split(line: &str) -> Option<(&str, &str)> {
        let parts = super::split_named_target(line)?;
        Some((&line[parts.name], &line[parts.destination..]))
    }

    #[test]
    fn test_split_named_target_ends_a_name_at_a_colon_before_a_blank_or_the_end() {
        // When / Then
        assert_eq!(split(".. _py:mod: url"), Some(("py:mod", " url")));
        assert_eq!(split(".. _a:b:c:"), Some(("a:b:c", "")));
    }

    #[test]
    fn test_split_named_target_skips_an_escaped_colon() {
        // When / Then
        assert_eq!(split(".. _a\\: b: url"), Some(("a\\: b", " url")));
        assert_eq!(split(".. _a\\:"), None);
    }

    #[test]
    fn test_split_named_target_refuses_a_name_ending_in_a_colon_or_an_escape() {
        // When / Then — docutils' `(?<!(?<!\x00):)` and `(?<![\s\x00])`
        assert_eq!(split(".. _a:: url"), None);
        assert_eq!(split(".. _a\\:: url"), Some(("a\\:", " url")));
        assert_eq!(split(".. _a\\ : url"), None);
    }

    #[test]
    fn test_split_named_target_skips_the_blanks_around_a_name() {
        // When / Then
        assert_eq!(
            split(".. _  Getting Started : url"),
            Some(("Getting Started", " url"))
        );
    }

    #[test]
    fn test_split_named_target_reads_a_backquoted_name_up_to_its_closing_backquote() {
        // When / Then
        assert_eq!(split(".. _`a: b`: url"), Some(("a: b", " url")));
        assert_eq!(split(".. _`a`b` : url"), Some(("a`b", " url")));
        assert_eq!(split(".. _`a\\``: url"), Some(("a\\`", " url")));
    }

    #[test]
    fn test_split_named_target_refuses_an_unclosed_or_blank_led_backquote() {
        // When / Then
        assert_eq!(split(".. _`a: url"), None);
        assert_eq!(split(".. _` a`: url"), None);
        assert_eq!(split(".. _`a `: url"), None);
        assert_eq!(split(".. _``: url"), None);
    }

    #[test]
    fn test_split_named_target_refuses_a_line_without_a_name() {
        // When / Then
        assert_eq!(split(".. _"), None);
        assert_eq!(split(".. _:"), None);
        assert_eq!(split(".. _foo"), None);
    }

    // --- target_destination_start ---

    #[test]
    fn test_target_destination_start_counts_characters_up_to_the_names_colon() {
        // When / Then
        assert_eq!(
            super::target_destination_start(".. _py:mod: other_"),
            Some(11)
        );
        assert_eq!(
            super::target_destination_start(".. _é:x: other_\nmore"),
            Some(8)
        );
        assert_eq!(super::target_destination_start(".. _foo"), None);
    }

    // --- helpers ---

    #[test]
    fn test_ends_a_name_refuses_a_blank_or_an_escape_before_the_end() {
        // Given
        let escaped = crate::inline::EscapedText::new("ab \\");

        // When / Then
        assert!(super::ends_a_name(escaped.as_str(), 2));
        assert!(!super::ends_a_name(escaped.as_str(), 3));
        assert!(!super::ends_a_name(escaped.as_str(), 4));
    }

    #[test]
    fn test_name_colon_end_skips_blanks_and_needs_a_blank_after_the_colon() {
        // When / Then
        assert_eq!(super::name_colon_end("`a` : b", 3), Some(5));
        assert_eq!(super::name_colon_end("`a`:", 3), Some(4));
        assert_eq!(super::name_colon_end("`a`:b", 3), None);
        assert_eq!(super::name_colon_end("`a`b:", 3), None);
    }

    #[test]
    fn test_is_blank_or_end_accepts_an_empty_or_blank_led_rest() {
        // When / Then
        assert!(super::is_blank_or_end(""));
        assert!(super::is_blank_or_end(" x"));
        assert!(!super::is_blank_or_end("x"));
    }
}
