//! Tests, through a whole parse, of a section title written directly below
//! paragraph text: docutils reads it as text, which is reported here.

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

/// Which blocks `input` holds: `h` for a heading, `p` for a paragraph, `l`
/// for a literal block and `?` for any other.
fn shape(input: &str) -> String {
    parse_document("test.rst", input)
        .nodes
        .iter()
        .map(|node| match node {
            Node::Heading { .. } => 'h',
            Node::Paragraph { .. } => 'p',
            Node::LiteralBlock { .. } => 'l',
            _ => '?',
        })
        .collect()
}

#[test]
fn test_title_below_paragraph_text_is_text_and_reported() {
    // Given — each title form, with the line the report points at
    for (input, line) in [
        ("First line\nof text\nsecond\n------\n\nEnd.", 3),
        ("First line\nFAQ\n---\n\nEnd.", 2),
        ("First line\na long title\n-----\n\nEnd.", 2),
        ("First line\nof text\n=====\nTitle\n=====\n\nEnd.", 3),
        ("First line of text\n===\nFAQ\n===\n\nEnd.", 2),
        ("First line\nTitle\n-----\nmore\n\nEnd.", 2),
    ] {
        // When / Then
        assert_eq!(shape(input), "pp", "for {input:?}");
        assert_eq!(
            reported(input),
            [(DiagnosticCode::HeadingNoBlankLine, line)],
            "for {input:?}"
        );
    }
}

#[test]
fn test_several_titles_in_one_paragraph_are_reported_once() {
    // Given — a blank line above the first makes headings of them all
    let input = "First line\nOne\n---\nTwo\n---";

    // When / Then
    assert_eq!(reported(input), [(DiagnosticCode::HeadingNoBlankLine, 2)]);
    assert_eq!(shape("First line\n\nOne\n---\nTwo\n---"), "phh");
}

#[test]
fn test_overlined_title_with_an_inset_text_is_reported_at_its_overline() {
    // Given / When / Then — the inset line ends the paragraph as well
    assert_eq!(
        reported("a\nb\n=======\n Title\n=======\n\nEnd.")[..2],
        [
            (DiagnosticCode::ParagraphUnexpectedIndentation, 3),
            (DiagnosticCode::HeadingNoBlankLine, 3),
        ]
    );
}

#[test]
fn test_title_in_a_nested_paragraph_is_text_and_reported() {
    // Given / When
    let doc = parse_document("test.rst", "- a\n  b\n  ---");

    // Then — without advice that would only lead to `heading.unexpected`
    assert_eq!(doc.diagnostics.len(), 1);
    assert_eq!(doc.diagnostics[0].code, DiagnosticCode::HeadingNoBlankLine);
    assert!(!doc.diagnostics[0].message.contains("blank line"));
}

#[test]
fn test_marker_or_ellipsis_below_paragraph_text_is_not_reported() {
    // Given / When / Then
    assert_eq!(shape("a\nbb\n::\n\n   c"), "pl");
    for input in [
        "a\nbb\n::\n\n   c",
        "a\nbb\n..\n\nc",
        "a\nand\n...\nso on",
        "a\n- b\n-----",
        "a\n.. b\n-----",
        "a\na long line\n---",
    ] {
        assert_eq!(reported(input), [], "for {input:?}");
    }
}

#[test]
fn test_title_directly_below_another_block_stays_a_title() {
    // Given / When / Then — docutils starts a new block at each of these
    for (input, expected) in [
        ("T.\n\n:a: x\nTitle\n-----", "pph"),
        ("T.\n\n:a: x\n:b: y\n    z\nTitle\n-----", "pph"),
        ("T.\n\n:a: x\n:b: y\n    z\n===\nFAQ\n===", "pph"),
        ("=====\nfoo\nbar\nTitle\n-----", "ph"),
        ("=====\n-----\nTitle\n-----", "ph"),
        ("Title\n=====\nTitle\n-----", "hh"),
        ("- a\nTitle\n-----", "?h"),
    ] {
        assert_eq!(shape(input), expected, "for {input:?}");
        assert!(
            !reported(input)
                .iter()
                .any(|(code, _)| *code == DiagnosticCode::HeadingNoBlankLine),
            "for {input:?}"
        );
    }
}

#[test]
fn test_title_like_lines_of_a_refused_table_are_not_reported_again() {
    // Given — a simple table whose bottom border lacks its second column
    let input = "===  ===\na    b\nccc\n===\n\nEnd.";

    // When / Then
    assert!(
        !reported(input)
            .iter()
            .any(|(code, _)| *code == DiagnosticCode::HeadingNoBlankLine)
    );
}

#[test]
fn test_report_can_be_suppressed_above_the_paragraph() {
    // Given
    let doc = parse_document(
        "test.rst",
        ".. noqa: heading.no-blank-line\n\na\nb\n=====\nTitle\n=====",
    );
    assert_eq!(doc.diagnostics.len(), 1);

    // When
    let left = rinx_ast::retain_reportable(&doc.diagnostics, &doc.suppressions).count();

    // Then
    assert_eq!(left, 0);
}
