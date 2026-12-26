use crate::context::ParseCtx;
use crate::directives::collect_directive_body;
use crate::directives::opens_directive;
use crate::indent::indent_width;
use rinx_ast::{DiagnosticCode, Node, SourceFormat, SuppressionCodes};

use super::explicit_markup::explicit_markup_text;
use super::target::opens_target;

/// Tries to parse an RST comment starting at line `i`.
///
/// A comment is any RST explicit markup block that is not a directive, target, or
/// substitution definition. The **explicit markup start** is strictly either:
///
/// - Exactly `..` (bare, nothing after), or
/// - `.. ` (two dots followed by at least one space, then optional inline text)
///
/// This means `...` or `....` or `... text` are **not** explicit markup starts and
/// must not be matched — they are ordinary text (e.g. heading text or paragraph text).
///
/// Three comment forms are recognised:
///
/// - `.. inline text` — optional indented continuation body may follow
/// - `..` (bare) directly followed by an indented body
/// - `..` (bare) with no body at all, see [`is_empty_comment`]
///
/// The comment body is consumed but discarded; only [`Node::Comment`] is returned.
pub(super) fn try_parse_comment(
    lines: &[&str],
    i: usize,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    if !opens_comment(lines[i], ctx) {
        return None;
    }

    let body_lines = if is_empty_comment(lines, i) {
        0
    } else {
        collect_directive_body(lines, i + 1, indent_width(lines[i])).consumed
    };
    Some((1 + body_lines, Node::Comment))
}

/// Whether `line` opens a comment: explicit markup that is no directive,
/// target or substitution definition, well-formed or not.
pub(crate) fn opens_comment(line: &str, ctx: &ParseCtx<'_>) -> bool {
    let trimmed = line.trim();
    // RST explicit markup start: exactly ".." or ".. " (dot dot space).
    // Three or more dots (e.g. "...") are NOT an explicit markup start.
    (trimmed == ".." || trimmed.starts_with(".. "))
        && !opens_directive(line.trim_end(), ctx)
        && !opens_target(trimmed)
}

/// Whether `lines[i]` is a comment without any text: a `..` alone on its line,
/// with no indented line directly below it.
///
/// An indented block after a blank line is not its text but a block of its
/// own, docutils' "tiny but practical wart" (`Body.comment`): an author ends a
/// list with an empty comment to start a block quote after it.
pub(crate) fn is_empty_comment(lines: &[&str], i: usize) -> bool {
    let is_text =
        |below: &&str| !below.trim().is_empty() && indent_width(below) > indent_width(lines[i]);
    lines[i].trim() == ".." && !lines.get(i + 1).is_some_and(is_text)
}

/// Whether the first of `lines`, a text in the format of `ctx`, is a comment
/// without any text: `..` in reStructuredText ([`is_empty_comment`]), and a `%`
/// in Markdown, where one directly below goes on with the same comment.
pub(crate) fn starts_with_empty_comment(lines: &[&str], ctx: &ParseCtx<'_>) -> bool {
    match ctx.format() {
        SourceFormat::Rst => is_empty_comment(lines, 0),
        SourceFormat::Markdown => {
            let mut lines = lines.iter().map(|line| line.trim());
            lines.next() == Some("%") && !lines.next().is_some_and(|line| line.starts_with('%'))
        }
    }
}

/// The `.. noqa:` prefix, written as an RST comment so that real Sphinx —
/// which knows nothing about it — ignores the line instead of erroring on an
/// unknown directive. A document stays buildable by both tools.
const NOQA: &str = "noqa";

/// Reads a `.. noqa` / `.. noqa: code, code` comment's payload.
///
/// Returns the codes it names, plus any id that is not a diagnostic code —
/// those are reported rather than dropped, because a typo'd suppression that
/// silently matches nothing is precisely the "silently degrades valid-looking
/// input" case this project diagnoses on principle.
///
/// Returns `None` when the line is an ordinary comment. Note the deliberate
/// narrowness: `.. noqa-ish` and `.. noqad` are *not* suppressions, so an
/// author's prose comment cannot become one by accident.
pub(super) fn parse_noqa_comment(line: &str) -> Option<NoqaComment> {
    parse_noqa_text(explicit_markup_text(line.trim())?)
}

/// [`parse_noqa_comment`] for the `text` of a comment, without the markup that
/// opens it.
pub(super) fn parse_noqa_text(text: &str) -> Option<NoqaComment> {
    let payload = match text.trim().strip_prefix(NOQA)? {
        // `.. noqa` on its own.
        "" => "",
        // `.. noqa: a, b` — the colon is required before a list.
        rest => rest.strip_prefix(':')?,
    };

    let mut codes = Vec::new();
    let mut unknown = Vec::new();
    for token in payload
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        match token.parse::<DiagnosticCode>() {
            Ok(code) => codes.push(code),
            Err(_) => unknown.push(token.to_string()),
        }
    }

    Some(NoqaComment {
        // A bare `.. noqa`, or one whose every id was a typo, silences
        // everything in the next block — the author's evident intent, with the
        // typo reported alongside so it can be fixed.
        codes: if codes.is_empty() && unknown.is_empty() {
            SuppressionCodes::All
        } else {
            SuppressionCodes::Only(codes)
        },
        unknown,
    })
}

/// A parsed `.. noqa:` comment.
pub(super) struct NoqaComment {
    pub(super) codes: SuppressionCodes,
    /// Ids that name no diagnostic code, kept so each can be reported.
    pub(super) unknown: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;

    // --- try_parse_comment unit tests ---

    #[test]
    fn test_starts_with_empty_comment_reads_the_marker_of_the_format() {
        // Given — lines, and whether each format sees an empty comment first
        let cases: [(&[&str], bool, bool); 5] = [
            (&["..", "", "a"], true, false),
            (&[".. a"], false, false),
            (&["%", "", "a"], false, true),
            (&[" % ", "a"], false, true),
            (&["%", "% a"], false, false),
        ];
        let rst = ParseCtx::default();
        let markdown = rst.for_document("a.md");

        for (lines, in_rst, in_markdown) in cases {
            // When / Then
            assert_eq!(starts_with_empty_comment(lines, &rst), in_rst, "{lines:?}");
            let found = starts_with_empty_comment(lines, &markdown);
            assert_eq!(found, in_markdown, "{lines:?}");
        }
    }

    #[test]
    fn test_opens_comment_leaves_other_markup_and_text_alone() {
        // Given / When / Then
        let ctx = ParseCtx::default();
        for line in ["..", ".. ", ".. text", "  .. text", ".. noqa: a"] {
            assert!(opens_comment(line, &ctx), "{line:?}");
        }
        for line in ["...", "..text", "text", ".. note::", ".. _a:", ".. |a| b"] {
            assert!(!opens_comment(line, &ctx), "{line:?}");
        }
    }

    #[test]
    fn test_try_parse_comment_returns_none_for_plain_text() {
        // Given
        let lines = vec!["Hello world"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_single_line() {
        // Given
        let lines = vec![".. a comment"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert_eq!(result, Some((1, Node::Comment)));
    }

    #[test]
    fn test_try_parse_comment_bare_dots() {
        // Given
        let lines = vec![".."];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert_eq!(result, Some((1, Node::Comment)));
    }

    #[test]
    fn test_try_parse_comment_with_inline_text_and_body() {
        // Given
        let lines = vec![".. comment text", "   continuation line"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert_eq!(result, Some((2, Node::Comment)));
    }

    #[test]
    fn test_try_parse_comment_bare_dots_with_body() {
        // Given
        let lines = vec!["..", "   indented body"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert_eq!(result, Some((2, Node::Comment)));
    }

    #[test]
    fn test_try_parse_comment_returns_none_for_three_dots() {
        // Given — "..." is not an RST explicit markup start
        let lines = vec!["..."];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_returns_none_for_ellipsis_text() {
        // Given — "... some text" starts with two dots but the third char is not a space
        let lines = vec!["... some text"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_returns_none_for_ellipsis_heading_text() {
        // Given — the exact reported regression: heading text beginning with "..."
        let lines = vec!["... install scientific Python packages?"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_does_not_match_directive() {
        // Given — directive lines are handled by try_parse_directive
        let lines = vec![".. note::"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_takes_a_line_whose_colons_follow_no_directive_name() {
        // Given / When / Then — as docutils, which asks for a simple name
        for line in [
            ".. this comment names std::vector",
            ".. std::vector",
            ".. For example::",
        ] {
            let found = try_parse_comment(&[line], 0, &ParseCtx::with_domain(Domain::Py));
            assert_eq!(found, Some((1, Node::Comment)), "{line}");
        }
    }

    #[test]
    fn test_try_parse_comment_does_not_match_named_target() {
        // Given — named targets start with ".. _"
        let lines = vec![".. _label:"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_does_not_match_anonymous_target() {
        // Given — anonymous targets start with ".. __:"
        let lines = vec![".. __: https://example.com"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert!(result.is_none());
    }

    #[test]
    fn test_try_parse_comment_multiline_body_consumes_all_indented_lines() {
        // Given
        let lines = vec!["..", "   line one", "   line two", "Not part of comment"];
        // When
        let result = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
        // Then
        assert_eq!(result, Some((3, Node::Comment)));
    }

    #[test]
    fn test_is_empty_comment_needs_a_bare_marker_and_no_indented_line_below() {
        // Given / When / Then
        for lines in [
            &[".."][..],
            &["..", "", "   a"],
            &["..", "a"],
            &["  ..", "  a"],
        ] {
            assert!(is_empty_comment(lines, 0), "{lines:?}");
        }
        for lines in [&["..", "   a"][..], &[".. a"], &["..."], &["a"]] {
            assert!(!is_empty_comment(lines, 0), "{lines:?}");
        }
    }

    #[test]
    fn test_try_parse_comment_leaves_the_block_below_an_empty_comment_alone() {
        // Given / When / Then — docutils looks only at the next line
        for (lines, expected) in [
            (["..", "", "   Quoted."], 1),
            (["..  ", "   ", "   Quoted."], 1),
            (["   ..", "", "      Quoted."], 1),
            ([".. text", "", "   more text"], 3),
            (["..", "   text", "   more text"], 3),
        ] {
            let found = try_parse_comment(&lines, 0, &ParseCtx::with_domain(Domain::Py));
            assert_eq!(found, Some((expected, Node::Comment)), "{lines:?}");
        }
    }
}

#[cfg(test)]
mod integration_tests {
    use crate::parse_document;
    use rinx_ast::{Child, InlineNode, Node, Position, Span, for_each_child};

    // --- Comment integration tests ---

    #[test]
    fn test_parse_comment_produces_single_comment_node() {
        // Given
        let input = ".. This is a comment";
        // When
        let doc = parse_document("test.rst", input);
        // Then — the document contains exactly one Comment node
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(doc.nodes[0], Node::Comment);
    }

    #[test]
    fn test_parse_bare_comment_marker_produces_comment_node() {
        // Given — bare `..` with no following text or body
        let input = "..";
        // When
        let doc = parse_document("test.rst", input);
        // Then
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(doc.nodes[0], Node::Comment);
    }

    #[test]
    fn test_parse_multiline_comment_produces_single_comment_node() {
        // Given — bare `..` directly followed by an indented body
        let input = "..\n   This is a multi-line\n   comment body.";
        // When
        let doc = parse_document("test.rst", input);
        // Then — still just one Comment node; body is discarded
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(doc.nodes[0], Node::Comment);
    }

    /// Whether `nodes` are an empty comment and a block quote of one
    /// paragraph reading `Quoted.`.
    fn are_comment_and_quote(nodes: &[Node]) -> bool {
        matches!(nodes, [Node::Comment, Node::BlockQuote { content, .. }]
            if matches!(&content[..], [Node::Paragraph { content, .. }]
                if content[..] == [InlineNode::Text("Quoted.".to_string())]))
    }

    #[test]
    fn test_parse_block_quote_after_an_empty_comment() {
        // Given / When
        let doc = parse_document("test.rst", "..\n\n   Quoted.\n");

        // Then
        assert!(are_comment_and_quote(&doc.nodes), "{:?}", doc.nodes);
        assert_eq!(doc.diagnostics, []);
    }

    #[test]
    fn test_parse_empty_comment_separates_a_list_from_a_block_quote() {
        // Given / When
        let doc = parse_document("test.rst", "- item\n\n..\n\n  Quoted.\n");

        // Then
        assert!(are_comment_and_quote(&doc.nodes[1..]), "{:?}", doc.nodes);
    }

    #[test]
    fn test_parse_block_quote_after_an_empty_comment_in_a_list_item() {
        // Given — below the item's text, and beside its marker
        for input in ["- item\n\n  ..\n\n     Quoted.\n", "- ..\n\n     Quoted.\n"] {
            // When
            let doc = parse_document("test.rst", input);

            // Then
            let [Node::BulletList { items, .. }] = &doc.nodes[..] else {
                panic!("expected one list, got {:?}", doc.nodes);
            };
            let content = &items[0].nodes;
            let from_comment = &content[content.len() - 2..];
            assert!(are_comment_and_quote(from_comment), "{content:?}");
        }
    }

    #[test]
    fn test_parse_block_quote_after_an_empty_comment_in_a_directive() {
        // Given / When
        let doc = parse_document("test.rst", ".. note::\n\n   ..\n\n      Quoted.\n");

        // Then
        let mut found = false;
        for_each_child(&doc.nodes[0], &mut |child| {
            found |= matches!(child, Child::Nodes(body) if are_comment_and_quote(body));
        });
        assert!(found, "{:?}", doc.nodes);
    }

    #[test]
    fn test_parse_comment_before_paragraph_yields_only_paragraph() {
        // Given
        let input = ".. A comment\n\nA paragraph.";
        // When
        let doc = parse_document("test.rst", input);
        // Then — comment is discarded; only the paragraph survives
        assert_eq!(doc.nodes.len(), 2);
        assert_eq!(doc.nodes[0], Node::Comment);
        assert_eq!(
            doc.nodes[1],
            Node::paragraph(vec![InlineNode::Text("A paragraph.".to_string())])
        );
    }

    #[test]
    fn test_parse_comment_between_heading_and_paragraph() {
        // Given
        let input = "Title\n=====\n\n.. A comment\n\nSome text.";
        // When
        let (doc, map) = crate::parse_placed("test.rst", input);
        // Then
        assert_eq!(doc.nodes.len(), 3);
        assert_eq!(
            crate::placed_heading(&doc.nodes[0], &map),
            (
                1,
                vec![InlineNode::Text("Title".to_string())],
                Some(Span::new(Position::new(1, 1), Position::new(1, 6)))
            )
        );
        assert_eq!(doc.nodes[1], Node::Comment);
        assert_eq!(
            crate::unplaced_node(&doc.nodes[2]),
            Node::paragraph(vec![InlineNode::Text("Some text.".to_string())])
        );
    }

    #[test]
    fn test_parse_comment_with_double_colon_in_body_is_not_a_directive() {
        // Given — the `::` is only in the indented body, not on the `..` intro line
        let input = ".. some text\n   contains:: stuff";
        // When
        let doc = parse_document("test.rst", input);
        // Then — still parsed as a comment (body discarded)
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(doc.nodes[0], Node::Comment);
    }

    #[test]
    fn test_parse_heading_starting_with_ellipsis_is_not_a_comment() {
        // Given — heading text that begins with "..." (three dots)
        let input =
            "... install scientific Python packages?\n---------------------------------------";
        // When
        let (doc, map) = crate::parse_placed("test.rst", input);
        // Then — must be a Heading, not a Comment
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(
            crate::placed_heading(&doc.nodes[0], &map),
            (
                1,
                vec![InlineNode::Text(
                    "\u{2026} install scientific Python packages?".to_string()
                )],
                Some(Span::new(Position::new(1, 1), Position::new(1, 40)))
            )
        );
    }

    #[test]
    fn test_parse_paragraph_starting_with_ellipsis_is_not_a_comment() {
        // Given — a plain paragraph whose text begins with "..."
        let input = "...continued from above.";
        // When
        let doc = parse_document("test.rst", input);
        // Then — must be a Paragraph, not a Comment
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(
            doc.nodes[0],
            Node::paragraph(vec![InlineNode::Text(
                "\u{2026}continued from above.".to_string()
            )])
        );
    }

    #[test]
    fn test_parse_directive_is_not_misidentified_as_comment() {
        // Given — a real directive must not be swallowed by try_parse_comment
        let input = ".. note::\n\n   Body text.";
        // When
        let doc = parse_document("test.rst", input);
        // Then — directive is parsed, not a Comment
        assert_eq!(doc.nodes.len(), 1);
        assert!(
            matches!(&doc.nodes[0], Node::Directive { .. }),
            "Expected Directive, got {:?}",
            doc.nodes[0]
        );
    }

    #[test]
    fn test_parse_target_is_not_misidentified_as_comment() {
        // Given — a named target must not be swallowed by try_parse_comment
        let input = ".. _my-target:";
        // When
        let doc = parse_document("test.rst", input);
        // Then — target is parsed, not a Comment
        assert_eq!(doc.nodes.len(), 1);
        assert!(
            matches!(&doc.nodes[0], Node::Target { .. }),
            "Expected Target, got {:?}",
            doc.nodes[0]
        );
    }
}

#[cfg(test)]
mod noqa_tests {
    use super::*;
    use crate::parse_document;
    use rinx_ast::{Suppression, SuppressionCodes};

    /// The suppressions `input` yields, for the scope-resolution tests.
    fn suppressions(input: &str) -> Vec<Suppression> {
        parse_document("test.rst", input).suppressions
    }

    /// Each block `input` records a `.. noqa:` could be written before, as
    /// its first line and column, last line, and the line of the comment a
    /// code may be added to.
    fn sites(input: &str) -> Vec<(u32, u32, u32, Option<u32>)> {
        crate::blocks::parse_source_map("test.rst", input)
            .suppression_sites()
            .iter()
            .map(|site| {
                (
                    site.block.start.line,
                    site.block.start.column,
                    site.block.end.line,
                    site.comment.map(|comment| comment.start.line),
                )
            })
            .collect()
    }

    // --- parse_noqa_comment ---

    #[test]
    fn test_parses_a_single_named_code() {
        // Given
        let noqa = parse_noqa_comment(".. noqa: link.broken-ref").expect("a noqa comment");

        // Then
        assert_eq!(
            noqa.codes,
            SuppressionCodes::Only(vec![DiagnosticCode::LinkBrokenRef])
        );
        assert!(noqa.unknown.is_empty());
    }

    #[test]
    fn test_parses_several_codes_separated_by_commas_or_spaces() {
        // Given both separators, which authors mix in practice
        for line in [
            ".. noqa: link.broken-ref, link.broken-term",
            ".. noqa: link.broken-ref link.broken-term",
            ".. noqa: link.broken-ref,link.broken-term",
        ] {
            // When
            let noqa = parse_noqa_comment(line).expect("a noqa comment");

            // Then
            assert_eq!(
                noqa.codes,
                SuppressionCodes::Only(vec![
                    DiagnosticCode::LinkBrokenRef,
                    DiagnosticCode::LinkBrokenTerm
                ]),
                "{line}"
            );
        }
    }

    #[test]
    fn test_a_bare_noqa_suppresses_everything() {
        // Given
        let noqa = parse_noqa_comment(".. noqa").expect("a noqa comment");

        // Then
        assert_eq!(noqa.codes, SuppressionCodes::All);
    }

    #[test]
    fn test_reports_an_unknown_code_and_keeps_the_known_ones() {
        // Given a list with one typo in it
        let noqa =
            parse_noqa_comment(".. noqa: link.broken-ref, link.brokenref").expect("a noqa comment");

        // Then — the good one still applies, and the typo is handed back to be
        // reported rather than silently ignored
        assert_eq!(
            noqa.codes,
            SuppressionCodes::Only(vec![DiagnosticCode::LinkBrokenRef])
        );
        assert_eq!(noqa.unknown, ["link.brokenref"]);
    }

    #[test]
    fn test_an_all_typo_list_suppresses_nothing_but_is_reported() {
        // Given a list whose every id is a typo
        let noqa = parse_noqa_comment(".. noqa: nope").expect("a noqa comment");

        // Then — an empty `Only`, so nothing is silenced; the author is told
        assert_eq!(noqa.codes, SuppressionCodes::Only(Vec::new()));
        assert_eq!(noqa.unknown, ["nope"]);
    }

    #[test]
    fn test_an_ordinary_comment_is_not_a_noqa() {
        // Given / When / Then
        for line in [
            ".. just a comment",
            ".. note about noqa",
            ".. noqad: x",
            ".. noqa-ish",
            "..",
            "not a comment at all",
        ] {
            assert!(parse_noqa_comment(line).is_none(), "{line}");
        }
    }

    #[test]
    fn test_an_indented_noqa_is_recognised() {
        // Given a suppression written inside an indented container
        let noqa = parse_noqa_comment("      .. noqa: link.broken-ref").expect("a noqa comment");

        // Then
        assert_eq!(
            noqa.codes,
            SuppressionCodes::Only(vec![DiagnosticCode::LinkBrokenRef])
        );
    }

    // --- scope resolution, through a whole parse ---

    #[test]
    fn test_a_suppression_covers_the_block_that_follows_it() {
        // Given a comment on line 1 and a paragraph on line 3
        let found = suppressions(".. noqa: link.broken-ref\n\nA paragraph.\n");

        // Then — the range is the *paragraph's*, not the comment's
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start_line, 3);
        assert_eq!(found[0].end_line, 3);
    }

    #[test]
    fn test_a_suppression_covers_a_multi_line_block_entirely() {
        // Given a paragraph spanning three lines
        let found = suppressions(".. noqa\n\nline one\nline two\nline three\n");

        // Then
        assert_eq!(found[0].start_line, 3);
        assert_eq!(found[0].end_line, 5);
    }

    #[test]
    fn test_a_suppression_covers_everything_nested_in_the_block() {
        // Given a suppression before a directive whose body holds the role
        let found = suppressions(".. noqa\n\n.. note::\n\n   Nested text.\n");

        // Then — the whole directive, body included, is covered
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start_line, 3);
        assert!(found[0].end_line >= 5, "{:?}", found[0]);
    }

    #[test]
    fn test_a_suppression_reaches_a_block_quote_over_an_empty_comment() {
        // Given — the suppression alone would take the quote for its own text
        let found = suppressions(".. noqa: link.broken-ref\n\n..\n\n   Quoted.\n");

        // Then
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start_line, found[0].end_line), (5, 5));
    }

    #[test]
    fn test_two_suppressions_in_a_row_both_apply_to_the_next_block() {
        // Given two comments before one paragraph
        let found =
            suppressions(".. noqa: link.broken-ref\n\n.. noqa: link.broken-term\n\nA paragraph.\n");

        // Then — neither is lost, and both name the paragraph
        assert_eq!(found.len(), 2);
        for suppression in &found {
            assert_eq!(suppression.start_line, 5);
        }
    }

    #[test]
    fn test_a_suppression_at_the_end_of_a_document_covers_nothing() {
        // Given a comment with no block after it
        let found = suppressions("A paragraph.\n\n.. noqa: link.broken-ref\n");

        // Then — nothing is suppressed rather than something arbitrary
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_a_suppression_inside_a_directive_body_resolves_against_that_body() {
        // Given a suppression written inside a note, before its second
        // paragraph
        let input = ".. note::\n\n   .. noqa: link.broken-ref\n\n   Suppressed.\n\n   Reported.\n";

        // When
        let found = suppressions(input);

        // Then — it names the nested paragraph's real document lines, so the
        // offsets composed through the directive rebase
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start_line, 5);
        assert_eq!(found[0].end_line, 5);
    }

    #[test]
    fn test_a_suppression_inside_a_list_item_resolves_against_that_item() {
        // Given a suppression inside a bullet item
        let input = "* item one\n\n* .. noqa\n\n  Suppressed text.\n";

        // When
        let found = suppressions(input);

        // Then
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start_line, 5);
    }

    #[test]
    fn test_a_document_without_noqa_has_no_suppressions() {
        // Given / When / Then
        assert!(suppressions("Just a paragraph.\n").is_empty());
    }

    #[test]
    fn test_an_unknown_code_is_reported_at_the_comments_own_line() {
        // Given a typo on the third line
        let doc = parse_document("test.rst", "A paragraph.\n\n.. noqa: nope\n\nAnother.\n");

        // When
        let reported: Vec<_> = doc
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagnosticCode::NoqaUnknownCode)
            .collect();

        // Then — the comment's line, since that is what needs correcting
        assert_eq!(reported.len(), 1);
        assert_eq!(
            reported[0]
                .span
                .expect("a document-rooted parse always yields a span")
                .start
                .line,
            3
        );
        assert!(reported[0].message.contains("nope"));
    }

    // --- the sites an editor writes a suppression at ---

    #[test]
    fn test_every_top_level_block_is_a_site_but_a_comment() {
        // Given / When
        let found = sites("Title\n=====\n\n.. a comment\n\nA paragraph\nof two lines.\n");

        // Then
        assert_eq!(found, [(1, 1, 2, None), (6, 1, 7, None)]);
    }

    #[test]
    fn test_a_directive_bodys_blocks_are_sites_at_the_bodys_column() {
        // Given / When
        let found = sites(".. note::\n\n   Inside.\n");

        // Then — the body's paragraph first, then the directive holding it
        assert_eq!(found, [(3, 4, 3, None), (1, 1, 3, None)]);
    }

    #[test]
    fn test_a_list_items_first_block_is_a_site_after_its_marker() {
        // Given / When
        let found = sites("- First.\n\n  Second.\n");

        // Then — the first paragraph shares its line with the marker
        assert!(found.contains(&(1, 3, 1, None)), "{found:?}");
        assert!(found.contains(&(3, 3, 3, None)), "{found:?}");
        assert!(found.contains(&(1, 1, 3, None)), "{found:?}");
    }

    #[test]
    fn test_a_block_quotes_blocks_are_sites_at_its_indentation() {
        // Given / When
        let found = sites("Text.\n\n   Quoted.\n");

        // Then — the quote itself starts at the outer level's column
        assert!(found.contains(&(3, 4, 3, None)), "{found:?}");
        assert!(found.contains(&(3, 1, 3, None)), "{found:?}");
    }

    #[test]
    fn test_a_tables_cells_are_no_sites() {
        // Given / When
        let found = sites("=====  =====\nA      B\n=====  =====\n");

        // Then — only the table itself takes a comment
        assert_eq!(found, [(1, 1, 3, None)]);
    }

    #[test]
    fn test_a_grid_tables_cells_are_no_sites() {
        // Given / When
        let found = sites("+---+\n| A |\n+---+\n");

        // Then
        assert_eq!(found, [(1, 1, 3, None)]);
    }

    #[test]
    fn test_a_site_names_the_last_listed_noqa_written_before_it() {
        // Given / When
        let found = sites(".. noqa: link.broken-ref\n\n.. noqa\n\nA paragraph.\n");

        // Then — the bare one takes no further code
        assert_eq!(found, [(5, 1, 5, Some(1))]);
    }

    #[test]
    fn test_a_site_with_only_a_bare_noqa_names_no_comment() {
        // Given / When
        let found = sites(".. noqa\n\nA paragraph.\n");

        // Then
        assert_eq!(found, [(3, 1, 3, None)]);
    }

    #[test]
    fn test_a_sites_suppression_is_the_one_the_parser_records() {
        // Given
        let input = ".. noqa: link.broken-ref\n\nA paragraph.\n";

        // When
        let map = crate::blocks::parse_source_map("test.rst", input);
        let recorded = suppressions(input);

        // Then
        assert_eq!(
            [map.suppression_sites()[0]
                .suppression(SuppressionCodes::Only(vec![DiagnosticCode::LinkBrokenRef]))],
            recorded.as_slice()
        );
    }
}
