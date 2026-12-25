//! `% noqa:` comments, and what the page has of any other comment.

use rinx_ast::{DiagnosticCode, Document, Node, Suppression, SuppressionCodes, retain_reportable};

use super::test_support::{parse_with, reported};
use crate::parse_document;

/// The first and last line a suppression covers, and whether it covers every
/// code.
type Suppressed = (u32, u32, bool);

/// The suppressions of `source`.
fn suppressed(source: &str) -> Vec<Suppressed> {
    suppressions_of(&parse_document("a.md", source))
}

/// The suppressions of `document`.
fn suppressions_of(document: &Document) -> Vec<Suppressed> {
    let is_blanket = |codes: &SuppressionCodes| matches!(codes, SuppressionCodes::All);
    document
        .suppressions
        .iter()
        .map(|at: &Suppression| (at.start_line, at.end_line, is_blanket(&at.codes)))
        .collect()
}

#[test]
fn test_a_noqa_covers_the_next_block() {
    // Given — what each comment covers
    let cases: &[(&str, &str, &[Suppressed])] = &[
        (
            "a paragraph",
            "% noqa: link.broken-ref\n\na\nb\n\nc",
            &[(3, 4, false)],
        ),
        ("no blank line", "%noqa\na\n\nc", &[(2, 2, true)]),
        (
            "two in a row",
            "% noqa: link.broken-ref\n% x\n% noqa\n\na",
            &[(5, 5, false), (5, 5, true)],
        ),
        (
            "over a comment and a block break",
            "% noqa\n\n% x\n\n+++\na",
            &[(6, 6, true)],
        ),
        ("a whole list", "% noqa\n- a\n- b\n\n  c\n", &[(2, 5, true)]),
        (
            "in a list item",
            "- % noqa\n  a\n\n  b\n- c",
            &[(2, 2, true)],
        ),
        ("in a quote", "> % noqa\n>\n> a\n>\n> b", &[(3, 3, true)]),
        (
            "a directive",
            "% noqa\n```{note}\na\n```\nb",
            &[(2, 4, true)],
        ),
        (
            "in a directive",
            "```{note}\n% noqa\n\na\n\nb\n```",
            &[(4, 4, true)],
        ),
        ("raw HTML", "% noqa\n<!-- a -->\n\nb", &[(2, 2, true)]),
        ("a heading", "# a\n\n% noqa\n### b\n\nc", &[(4, 4, true)]),
        ("nothing below", "a\n\n% noqa", &[]),
        ("nothing below in its item", "- % noqa\n\nb", &[]),
        ("no noqa", "% noqad\n% not noqa\n<!-- noqa -->\na", &[]),
        ("in code", "```\n% noqa\n```\na", &[]),
        ("in a paragraph", "a % noqa\n\nb", &[]),
    ];

    for (name, source, expected) in cases {
        // When / Then
        assert_eq!(suppressed(source), *expected, "{name}");
    }
}

#[test]
fn test_a_noqa_above_attributes_covers_them_and_their_block() {
    for (source, expected) in [
        ("% noqa\n{.a}\n\n{.b}\nc\nd\n\ne\n", vec![(2, 6, true)]),
        ("% noqa\n{.a}\n\n{.b}\n", vec![(2, 4, true)]),
        ("{.a}\n% noqa\nb\n", vec![(3, 3, true)]),
    ] {
        // Given / When
        let settings = "enable_extensions = [\"attrs_block\"]\n";
        let document = parse_with(settings, source).document;

        // Then
        assert_eq!(suppressions_of(&document), expected, "{source}");
    }
}

#[test]
fn test_a_noqa_covers_a_link_definition() {
    // Given
    let cases: &[(&str, &[Suppressed])] = &[
        (
            "% noqa\n[a]: https://a\n[b]: https://b\n\nc",
            &[(2, 2, true)],
        ),
        ("% noqa\n\n[a]: https://a\nc", &[(3, 3, true)]),
        ("- % noqa\n  [a]: https://a\n\nb", &[(2, 3, true)]),
        ("- % noqa\n\n[a]: https://a\n", &[]),
        ("% noqa\na\n\n[a]: https://a\n", &[(2, 2, true)]),
    ];

    for (source, expected) in cases {
        // When / Then
        assert_eq!(suppressed(source), *expected, "{source}");
    }
}

#[test]
fn test_a_noqa_silences_its_codes_as_in_rst() {
    // Given
    let source = "% noqa: interpreted.unknown-role\n{a}`b` [^c]\n\n{a}`b`";
    let document = parse_document("a.md", source);

    // When
    let kept = retain_reportable(&document.diagnostics, &document.suppressions);

    // Then
    let kept: Vec<_> = kept
        .map(|one| (one.code, one.span.map(|span| span.start.line)))
        .collect();
    assert_eq!(
        kept,
        [
            (DiagnosticCode::FootnoteUnsupported, Some(2)),
            (DiagnosticCode::InterpretedUnknownRole, Some(4)),
        ]
    );
}

#[test]
fn test_an_unknown_code_is_reported_at_its_line() {
    // Given
    let source = "> % a\n>   % noqa: nope, link.broken-ref\n> a";

    // When / Then
    assert_eq!(reported(source), [("noqa.unknown-code", 2, 5)]);
}

#[test]
fn test_a_comment_leaves_nothing_on_the_page() {
    // Given
    let source = "% a\n% noqa: link.broken-ref\n";

    // When / Then
    assert_eq!(parse_document("a.md", source).nodes, [Node::Comment]);
}
