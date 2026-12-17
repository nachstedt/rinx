//! Tests for where an option list ends, and the warning when no blank line
//! ends it.

use super::*;
use crate::parse_document;

#[test]
fn test_parse_option_list_consecutive_items_without_blank_line() {
    // Given — blank lines between entries are optional.
    let input = "-h  Show help.\n-v  Show version.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].options[0].flag, "-h");
        assert_eq!(items[1].options[0].flag, "-v");
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_ends_before_dedented_paragraph() {
    // Given
    let input = "-h  Show help.\n\nNot part of the list.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 2);
    assert!(matches!(doc.nodes[0], Node::OptionList { .. }));
    assert!(matches!(doc.nodes[1], Node::Paragraph { .. }));
}

#[test]
fn test_parse_option_list_does_not_fire_on_plain_paragraph() {
    // Given — two ordinary lines, neither shaped like an option marker.
    let input = "Line one\nLine two";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert!(matches!(doc.nodes[0], Node::Paragraph { .. }));
}

#[test]
fn test_parse_option_list_does_not_misdetect_a_real_bullet_item() {
    // Given — a genuine bullet list, which must still parse as one.
    let input = "- Item 1\n- Item 2";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    assert!(matches!(doc.nodes[0], Node::BulletList { .. }));
}

/// The codes of every diagnostic parsing `input` reports, in order.
fn diagnostic_codes(input: &str) -> Vec<DiagnosticCode> {
    parse_document("test.rst", input)
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn test_diagnostic_codes_lists_every_reported_code() {
    // Given / When / Then
    assert_eq!(
        diagnostic_codes("-a  Desc\nPara."),
        [DiagnosticCode::ListOptionNoBlankLine]
    );
}

#[test]
fn test_parse_option_list_warns_when_an_unindent_ends_it_without_a_blank_line() {
    // Given
    let input = "-a  Description\nParagraph.";

    // When
    let doc = parse_document("test.rst", input);

    // Then — reported on the list's last line, as docutils words it
    assert_eq!(doc.diagnostics.len(), 1);
    let diagnostic = &doc.diagnostics[0];
    assert_eq!(diagnostic.code, DiagnosticCode::ListOptionNoBlankLine);
    assert_eq!(
        diagnostic.message,
        "Option list ends without a blank line; unexpected unindent."
    );
    assert_eq!(diagnostic.span.map(|span| span.start.line), Some(1));
    assert_eq!(doc.nodes.len(), 2);
    assert!(matches!(doc.nodes[1], Node::Paragraph { .. }));
}

#[test]
fn test_parse_option_list_warns_when_a_marker_without_description_ends_it() {
    // Given — `--long` has no description, so it is no item but text
    let input = "-a  Desc\n--long\nPara.";

    // When / Then
    assert_eq!(
        diagnostic_codes(input),
        [DiagnosticCode::ListOptionNoBlankLine]
    );
}

#[test]
fn test_parse_option_list_warns_after_a_later_item() {
    // Given / When / Then
    assert_eq!(
        diagnostic_codes("-a  A\n-b  B\nPara."),
        [DiagnosticCode::ListOptionNoBlankLine]
    );
}

#[test]
fn test_parse_option_list_does_not_warn_when_a_blank_line_ends_it() {
    // Given / When / Then
    assert_eq!(diagnostic_codes("-a  A\n-b  B\n\nPara."), []);
}

#[test]
fn test_parse_option_list_does_not_warn_at_the_end_of_input() {
    // Given / When / Then
    assert_eq!(diagnostic_codes("-a  A\n-b  B"), []);
}

#[test]
fn test_parse_option_list_warns_when_an_underline_ends_it() {
    // Given / When / Then
    assert_eq!(
        diagnostic_codes("-a  Description\n===============\n\nNext."),
        [DiagnosticCode::ListOptionNoBlankLine]
    );
}
