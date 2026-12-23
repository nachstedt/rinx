//! Tests, through a whole parse, of what docutils reports where a block ends
//! without the blank line its end needs: a paragraph at an indented line,
//! explicit markup and a literal block at an unindented one.

use crate::parse_document;
use rinx_ast::{DiagnosticCode, Node};

/// The codes `input` reports, each with its line.
fn reported(input: &str) -> Vec<(DiagnosticCode, u32)> {
    parse_document("test.rst", input)
        .diagnostics
        .iter()
        .map(|d| (d.code, d.span.expect("positioned").start.line))
        .collect()
}

#[test]
fn test_paragraph_ends_at_an_indented_line() {
    // Given
    let input = "a\nb\n   - c\n\nd";

    // When
    let doc = parse_document("test.rst", input);

    // Then — the list keeps its structure
    let [
        Node::Paragraph { .. },
        Node::BlockQuote { content, .. },
        Node::Paragraph { .. },
    ] = &doc.nodes[..]
    else {
        panic!("expected a paragraph, quote and paragraph: {:?}", doc.nodes);
    };
    assert!(matches!(content[..], [Node::BulletList { .. }]));
    assert_eq!(
        reported(input),
        [(DiagnosticCode::ParagraphUnexpectedIndentation, 2)]
    );
}

#[test]
fn test_paragraph_at_an_indented_line_and_back_is_reported_twice() {
    // Given / When / Then
    assert_eq!(
        reported("a\nb\n   c\nd"),
        [
            (DiagnosticCode::ParagraphUnexpectedIndentation, 2),
            (DiagnosticCode::BlockQuoteUnindentNoBlankLine, 3),
        ]
    );
}

#[test]
fn test_paragraph_is_reported_in_every_nested_body() {
    // Given / When / Then
    for (input, line) in [
        ("- a\n  b\n    c", 2),
        (".. note::\n\n   a\n   b\n     c", 4),
        ("Term\n   a\n   b\n     c", 3),
    ] {
        assert_eq!(
            reported(input),
            [(DiagnosticCode::ParagraphUnexpectedIndentation, line)],
            "for {input:?}"
        );
    }
}

#[test]
fn test_literal_block_directly_below_its_paragraph_is_read_and_reported() {
    // Given
    let input = "a\nb::\n   c";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let [Node::Paragraph { .. }, Node::LiteralBlock { content, .. }] = &doc.nodes[..] else {
        panic!("expected a literal block, found {:?}", doc.nodes);
    };
    assert_eq!(content, "c");
    assert_eq!(
        reported(input),
        [(DiagnosticCode::ParagraphUnexpectedIndentation, 2)]
    );
}

#[test]
fn test_field_body_may_be_indented() {
    // Given — field lists are shown as text, but written correctly
    let input = "Text.\n\n:a: x\n:b: y\n    z\n:c: w";

    // When / Then
    assert_eq!(reported(input), []);
}

#[test]
fn test_explicit_markup_ending_without_a_blank_line_is_reported() {
    // Given / When / Then — on the block's last line, except for a comment
    let code = DiagnosticCode::ExplicitMarkupNoBlankLine;
    for (input, line) in [
        (".. note::\n\n   a\nb", 3),
        (".. image:: a.png\n   :alt: a\nb", 2),
        (".. _t:\nb", 1),
        ("__ https://example.org\nb", 1),
        (".. |s| replace:: x\nb", 1),
        (".. c\n   d\nb", 3),
        (".. c\n.. _t:\nb", 2),
        (".. c\n- b", 2),
        (".. note:: x\nTerm\n   b", 1),
    ] {
        assert_eq!(reported(input), [(code, line)], "for {input:?}");
    }
}

#[test]
fn test_explicit_markup_followed_by_more_or_a_blank_line_is_not_reported() {
    // Given / When / Then
    for input in [
        ".. c\n.. d\n__ https://example.org\n.. _t:\n\nb",
        ".. note::\n\n   a\n\nb",
        ".. note:: a",
        "..\n\nb",
    ] {
        assert_eq!(reported(input), [], "for {input:?}");
    }
}

#[test]
fn test_literal_block_ending_without_a_blank_line_is_reported() {
    // Given / When / Then
    assert_eq!(
        reported("::\n\n   a\nb"),
        [(DiagnosticCode::LiteralBlockNoBlankLine, 3)]
    );
    assert_eq!(reported("::\n\n   a\n\nb"), []);
    assert_eq!(reported("::\n\n   a\n"), []);
    assert_eq!(reported("::\n\n> a\n\nb"), []);
}

#[test]
fn test_every_report_can_be_suppressed_above_its_block() {
    // Given
    for (code, block) in [
        ("paragraph.unexpected-indentation", "a\nb\n   c"),
        ("explicit-markup.no-blank-line", ".. note::\n\n   a\nb"),
        ("explicit-markup.no-blank-line", ".. c\nb"),
        ("literal-block.no-blank-line", "::\n\n   a\nb"),
    ] {
        let input = format!(".. noqa: {code}\n\n{block}");

        // When
        let doc = parse_document("test.rst", &input);
        assert_eq!(doc.diagnostics.len(), 1, "for {block:?}");
        let left = rinx_ast::retain_reportable(&doc.diagnostics, &doc.suppressions).count();

        // Then
        assert_eq!(left, 0, "for {block:?}");
    }
}
