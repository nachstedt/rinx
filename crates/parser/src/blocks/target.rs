//! Hyperlink target parsing: the named `.. _label: destination` form and the
//! anonymous one, `.. __: destination` or `__ destination` for short. A
//! destination is a URI, or another target's name (`.. _a: b_`); a target of
//! either form without one leads to what follows it.
//!
//! A target takes the indented lines below it up to a blank one, and both its
//! name and its destination may wrap over them.

use std::ops::Range;

use rinx_ast::{
    Diagnostic, DiagnosticCode, LinkDestination, Named, Node, TargetName, TokenKind, TokenModifier,
    TokenModifiers,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::inline::{EscapedText, is_escaped_at, read_target_destination, unescape};

use super::explicit_markup::{explicit_markup_text, span_in_block};

/// What opens a target after the `.. ` of its explicit markup.
const MARKER: char = '_';

/// The marker the short form of an anonymous target opens with.
const SHORT_ANONYMOUS_MARKER: &str = "__";

/// Parses the hyperlink target at `i`, if one starts there. The lines it
/// wraps over are recorded by the block parser, as any other block's are.
///
/// A `.. _` line that is no target is reported as docutils' "malformed
/// hyperlink target" and left to the block parsers after this one, so it
/// stays on the page as the text it reads as.
pub(super) fn try_parse_target(
    lines: &[&str],
    i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    if !opens_target(lines[i]) && !lines[i].starts_with(SHORT_ANONYMOUS_MARKER) {
        return None;
    }
    let (consumed, text) = target_block(lines, i);

    if let Some(start) = anonymous_destination_start(&text) {
        return Some((
            consumed,
            Node::AnonymousTarget {
                destination: read_destination(&text[start..]),
                block: None,
            },
        ));
    }
    if !opens_target(&text) {
        return None;
    }

    let Some(parts) = split_named_target(&text) else {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::TargetMalformed,
            "malformed hyperlink target".to_string(),
            ctx.line_span(i, lines[i].trim_end()),
        ));
        return None;
    };
    let name = unescape(&EscapedText::new(&text).as_str()[parts.name.clone()]);

    let name_span = span_in_block(&text, parts.name, ctx, i);
    ctx.record_token(
        TokenKind::Reference,
        TokenModifiers::NONE.with(TokenModifier::Declaration),
        name_span,
    );
    Some((
        consumed,
        Node::Target {
            name: Named::new(TargetName::new(&name), ctx.record_name(name_span)),
            // Without a destination it is an internal target, labelling what
            // follows; with one it leads to a URI or to another target.
            destination: read_destination(&text[parts.destination..]),
            block: None,
        },
    ))
}

/// Whether `line` opens a target by its `.. _`, well-formed or not.
pub(super) fn opens_target(line: &str) -> bool {
    marker_end(line).is_some()
}

/// Just past the `.. _` that `text` opens with, however many spaces it
/// holds, or `None` when `text` opens otherwise.
fn marker_end(text: &str) -> Option<usize> {
    let rest = explicit_markup_text(text)?.strip_prefix(MARKER)?;
    Some(text.len() - rest.len())
}

/// The lines of the target at `i` — its own and the indented ones below it,
/// up to a blank one — and how many they are. docutils'
/// `get_first_known_indented(until_blank=True)`.
///
/// They are joined by line breaks, which the scans below read as the blank a
/// continuation line opens with anyway, so an offset still tells its line.
fn target_block(lines: &[&str], i: usize) -> (usize, String) {
    let continuation = lines[i + 1..]
        .iter()
        .take_while(|line| line.starts_with(' ') && !line.trim().is_empty());
    let block: Vec<&str> = std::iter::once(&lines[i])
        .chain(continuation)
        .map(|line| line.trim_end())
        .collect();
    (block.len(), block.join("\n"))
}

/// Where the destination of the anonymous target `text` opens with begins,
/// or `None` when `text` opens with no anonymous target's marker.
fn anonymous_destination_start(text: &str) -> Option<usize> {
    if let Some(rest) = text.strip_prefix(SHORT_ANONYMOUS_MARKER) {
        return (rest.is_empty() || rest.starts_with([' ', '\n']))
            .then_some(SHORT_ANONYMOUS_MARKER.len());
    }
    let after_marker = text[marker_end(text)?..].strip_prefix(MARKER)?;
    name_colon_end(text, text.len() - after_marker.len())
}

/// The destination `raw` writes, or `None` when it writes none.
fn read_destination(raw: &str) -> Option<LinkDestination> {
    let destination = read_target_destination(raw);
    (destination != LinkDestination::Uri(String::new())).then_some(destination)
}

/// Where the parts of a named target stand, as byte offsets into its text.
#[derive(Debug, PartialEq, Eq)]
struct NamedTargetParts {
    /// The name as written, escapes included and backquotes excluded.
    name: Range<usize>,
    /// Just past the colon ending the name, where the destination begins.
    destination: usize,
}

/// Splits `block`, which opens with `.. _`, into its name and destination by
/// docutils' grammar (`Body.explicit.patterns.target`): a backquoted phrase,
/// or text up to a colon that is not escaped and is followed by whitespace or
/// the end of the line. So `.. _py:mod: url` names `py:mod`, as do
/// `.. _py\:mod: url` and `` .. _`py:mod`: url ``. Either may wrap over the
/// lines of `block`, but starts on the first one.
///
/// The scan runs over the escaped text, whose offsets are the block's own.
/// Blanks after the `_` and before the colon are skipped, deliberately more
/// lenient than docutils: it reads `.. _ name:` as a comment, silently
/// discarding what was evidently meant as a label.
///
/// An underscore opens no name, unless escaped or in backquotes: it is an
/// anonymous target's (`.. __:`), so `.. __a: url` is malformed, as in
/// docutils.
fn split_named_target(block: &str) -> Option<NamedTargetParts> {
    let escaped = EscapedText::new(block);
    let text = escaped.as_str();
    let marker_end = marker_end(text)?;
    let start = marker_end + text[marker_end..].find(|c: char| c == '\n' || !c.is_whitespace())?;
    if text[start..].starts_with(['\n', MARKER]) {
        None
    } else if text[start..].starts_with('`') {
        split_backquoted_name(text, start + 1)
    } else {
        split_simple_name(text, start)
    }
}

/// The name in backquotes opening at `open`, up to the earliest backquote
/// that closes it: one ending a name that neither starts nor ends with a
/// blank, nor ends in an escape, and is followed by the name's colon.
fn split_backquoted_name(text: &str, open: usize) -> Option<NamedTargetParts> {
    if text[open..].starts_with(char::is_whitespace) {
        return None;
    }
    text[open..]
        .match_indices('`')
        .map(|(offset, _)| open + offset)
        .filter(|&close| close > open && ends_a_name(text, close))
        .find_map(|close| {
            let destination = name_colon_end(text, close + 1)?;
            Some(NamedTargetParts {
                name: open..close,
                destination,
            })
        })
}

/// The name starting at `start`, up to the earliest colon that is not
/// escaped and is followed by a blank or the end: one whose name, without
/// the blanks before the colon, is not empty and ends in neither an escape
/// nor an unescaped colon.
fn split_simple_name(text: &str, start: usize) -> Option<NamedTargetParts> {
    text[start..]
        .match_indices(':')
        .map(|(offset, _)| start + offset)
        .filter(|&colon| !is_escaped_at(text, colon) && is_blank_or_end(&text[colon + 1..]))
        .find_map(|colon| {
            let end = start + text[start..colon].trim_end().len();
            let ends_in_colon = text[start..end].ends_with(':') && !is_escaped_at(text, end - 1);
            (end > start && ends_a_name(text, end) && !ends_in_colon).then_some(NamedTargetParts {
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

/// Where the destination of the target `text` opens with begins, as a
/// character index into it: just past the colon ending the target's name, or
/// past an anonymous target's marker. `None` when `text` opens with no target.
///
/// `text` is the target as its file holds it, every line it wraps over
/// included. The same split the parser reads a target with, so an editor
/// rewriting an alias target's destination rewrites what the parser read.
#[must_use]
pub fn target_destination_start(text: &str) -> Option<usize> {
    let start = anonymous_destination_start(text)
        .or_else(|| Some(split_named_target(text)?.destination))?;
    Some(text[..start].chars().count())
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
    fn test_parse_records_every_line_a_target_wraps_over() {
        // When
        let (doc, map) = crate::parse_placed(
            "test.rst",
            ".. _a long\n   name:\n   https://example.org\n\nText.\n",
        );

        // Then
        assert_eq!(
            target_spans(&doc.nodes, &map),
            vec![Some(Span::new(Position::new(1, 1), Position::new(3, 23)))]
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

    /// A destination naming the target `name`.
    fn alias(name: &str) -> rinx_ast::LinkDestination {
        rinx_ast::LinkDestination::Name(rinx_ast::TargetName::new(name))
    }

    #[test]
    fn test_parse_reads_a_name_wrapped_over_indented_lines() {
        // Given — a plain name, a backquoted one, one whose colon stands
        // alone on the last line, and one wrapped at an escaped blank
        for (input, name) in [
            (".. _a long\n   name: https://x.org\n", "a long name"),
            (".. _`a: b\n c`: https://x.org\n", "a: b c"),
            (".. _a\n b\n : https://x.org\n", "a b"),
            (".. _a\\\n   b: https://x.org\n", "a b"),
        ] {
            // When / Then
            assert_eq!(
                targets(input),
                vec![(name.to_string(), Some(uri("https://x.org")))],
                "for {input:?}"
            );
        }
    }

    #[test]
    fn test_parse_ends_a_name_at_the_first_line_whose_colon_ends_it() {
        // When / Then
        assert_eq!(
            targets(".. _a:\n   b: c\n"),
            vec![("a".to_string(), Some(uri("b:c")))]
        );
    }

    #[test]
    fn test_parse_joins_a_uri_wrapped_over_indented_lines() {
        // Given — started beside the name, below it, and with an escaped
        // blank, the only one a URI keeps
        for (input, expected) in [
            (
                ".. _b: https://x.org/very/\n   long/\n     path\n",
                "https://x.org/very/long/path",
            ),
            (".. _b:\n   https://x.org/\n   path\n", "https://x.org/path"),
            (".. _b: https://x.org/a\\\n   b\n", "https://x.org/a b"),
        ] {
            // When / Then
            assert_eq!(
                targets(input),
                vec![("b".to_string(), Some(uri(expected)))],
                "for {input:?}"
            );
        }
    }

    #[test]
    fn test_parse_joins_an_alias_wrapped_over_indented_lines() {
        // When / Then
        assert_eq!(
            targets(".. _a: `the other\n   target`_\n"),
            vec![("a".to_string(), Some(alias("the other target")))]
        );
        assert_eq!(
            targets(".. _a:\n   other_\n"),
            vec![("a".to_string(), Some(alias("other")))]
        );
    }

    #[test]
    fn test_parse_ends_a_target_at_a_blank_or_unindented_line() {
        // Given — a block quote after a blank line, and a paragraph below
        for input in [".. _a:\n\n   Quote.\n", ".. _a:\nText.\n"] {
            // When
            let parsed = parse_with_map("test.rst", input);

            // Then
            assert_eq!(targets(input), vec![("a".to_string(), None)]);
            assert_eq!(parsed.document.nodes.len(), 2, "for {input:?}");
        }
    }

    #[test]
    fn test_parse_reports_a_wrapped_target_no_colon_ends_at_its_first_line() {
        // When / Then
        assert_eq!(
            malformed_lines("Intro.\n\n.. _a\n   b\n\n   c: d\n"),
            vec![3]
        );
        assert_eq!(malformed_lines(".. _\n   a: b\n"), vec![1]);
    }

    #[test]
    fn test_parse_records_a_wrapped_name_from_its_first_to_its_last_character() {
        // Given — inside a note's body, indented by three columns
        let input = ".. note::\n\n   .. _a long\n      näme: https://x.org\n";

        // When
        let parsed = parse_with_map("test.rst", input);

        // Then — `a` stands in column 8 of line 3, `e` in column 10 of line 4
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(3, 8), Position::new(4, 11)))]
        );
    }

    #[test]
    fn test_parse_records_a_name_wrapped_in_a_list_item() {
        // Given — the item's first line stands behind its marker
        let parsed = parse_with_map("test.rst", "- .. _a\n     b:\n\n  Text.\n");

        // When / Then
        assert_eq!(
            name_spans(&parsed),
            vec![Some(Span::new(Position::new(1, 7), Position::new(2, 7)))]
        );
    }

    #[test]
    fn test_parse_reports_a_name_opening_with_an_underscore() {
        // When / Then
        for input in [
            ".. __w: https://x.org\n",
            ".. __w:\n",
            ".. __ w: https://x.org\n",
            ".. _ _w: https://x.org\n",
        ] {
            assert!(targets(input).is_empty(), "for {input:?}");
            assert_eq!(malformed_lines(input), vec![1], "for {input:?}");
        }
    }

    #[test]
    fn test_parse_reads_an_escaped_or_backquoted_leading_underscore_into_the_name() {
        // When / Then
        for input in [".. _\\_w: https://x.org\n", ".. _`_w`: https://x.org\n"] {
            assert_eq!(
                targets(input),
                vec![("_w".to_string(), Some(uri("https://x.org")))],
                "for {input:?}"
            );
        }
    }

    #[test]
    fn test_parse_reads_the_target_below_a_malformed_one() {
        // When
        let input = ".. __w: https://x.org\n   more\n.. _a: https://y.org\n";

        // Then
        assert_eq!(malformed_lines(input), vec![1]);
        assert_eq!(
            targets(input),
            vec![("a".to_string(), Some(uri("https://y.org")))]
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
            super::target_destination_start(".. _é:x: other_\n   more"),
            Some(8)
        );
        assert_eq!(
            super::target_destination_start(".. _a\n   b: other_"),
            Some(11)
        );
        assert_eq!(super::target_destination_start(".. _foo"), None);
    }

    #[test]
    fn test_target_destination_start_is_past_an_anonymous_targets_marker() {
        // When / Then — the text after it, blanks included, is the destination
        assert_eq!(super::target_destination_start("..  __: other_"), Some(7));
        assert_eq!(super::target_destination_start("__ other_"), Some(2));
        assert_eq!(super::target_destination_start("__\n   other_"), Some(2));
        assert_eq!(super::target_destination_start("other__"), None);
    }

    // --- target_block ---

    #[test]
    fn test_target_block_takes_the_indented_lines_up_to_a_blank_one() {
        // When / Then
        assert_eq!(
            super::target_block(&["x", ".. _a  ", "   b: c ", "", "   d"], 1),
            (2, ".. _a\n   b: c".to_string())
        );
        assert_eq!(super::target_block(&["a", "b"], 0), (1, "a".to_string()));
        assert_eq!(
            super::target_block(&["a", " b"], 0),
            (2, "a\n b".to_string())
        );
    }

    // --- anonymous_destination_start ---

    #[test]
    fn test_anonymous_destination_start_stands_past_the_marker() {
        // When / Then
        assert_eq!(super::anonymous_destination_start(".. __: x"), Some(6));
        assert_eq!(super::anonymous_destination_start(".. __ : x"), Some(7));
        assert_eq!(super::anonymous_destination_start("__ x"), Some(2));
        assert_eq!(super::anonymous_destination_start("__"), Some(2));
        assert_eq!(super::anonymous_destination_start(".. __:x"), None);
        assert_eq!(super::anonymous_destination_start("__x"), None);
        assert_eq!(super::anonymous_destination_start(".. _a: x"), None);
    }

    // --- read_destination ---

    #[test]
    fn test_read_destination_is_none_when_nothing_is_written() {
        // When / Then — an escape at the end protects nothing
        assert_eq!(super::read_destination(" \n  "), None);
        assert_eq!(super::read_destination(" \\"), None);
        assert_eq!(super::read_destination(" x"), Some(uri("x")));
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
