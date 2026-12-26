//! The options that select a part of a file, and options that are refused.

use rinx_ast::DiagnosticCode;

use super::test_support::{codes, first_code_block, paragraphs, parse_document};

#[test]
fn test_a_marker_over_two_lines_is_searched_with_its_line_break() {
    // Given
    let files = [("m.txt", "one\ntwo\nKept.\nthree\nfour\n")];

    // When
    let document = parse_document(
        &files,
        ".. include:: m.txt\n   :start-after: one\n     two\n   :end-before:\n     three\n     four\n",
    );

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(paragraphs(&document.nodes), ["Kept."]);
}

#[test]
fn test_start_after_and_end_before_select_part_of_a_fragment() {
    // Given a fragment with markers around the part worth reusing
    let document = parse_document(
        &[("shared.rst", "skip\n\nBEGIN\n\nKeep me.\n\nEND\n")],
        ".. include:: shared.rst\n   :start-after: BEGIN\n   :end-before: END\n",
    );

    // Then
    assert_eq!(paragraphs(&document.nodes), vec!["Keep me.".to_string()]);
}

#[test]
fn test_the_end_marker_is_searched_below_the_start_marker() {
    // Given a file holding the same marker twice
    let document = parse_document(
        &[(
            "twice.rst",
            "intro\n.. MARK\n\nWanted.\n\n.. MARK\n\nrest\n",
        )],
        ".. include:: twice.rst\n   :start-after: MARK\n   :end-before: .. MARK\n",
    );

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(paragraphs(&document.nodes), vec!["Wanted.".to_string()]);
}

#[test]
fn test_markers_inside_a_line_keep_the_text_beside_them() {
    // Given markers with text on both sides
    let document = parse_document(
        &[("inline.rst", "skip (BEGIN)keep this(END) skip\n")],
        ".. include:: inline.rst\n   :start-after: (BEGIN)\n   :end-before: (END)\n",
    );

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(paragraphs(&document.nodes), vec!["keep this".to_string()]);
}

#[test]
fn test_a_diagnostic_beside_a_start_marker_reports_its_file_column() {
    // Given a warning on the marker's own line, behind a tab, and one below
    let document = parse_document(
        &[("inline.rst", "skip\n(BEGIN)a\t|no|\n|no|\n")],
        ".. include:: inline.rst\n   :start-after: (BEGIN)\n",
    );

    // When
    let positions: Vec<_> = document
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.span)
        .map(|span| (span.start.line, span.start.column))
        .collect();

    // Then
    assert_eq!(positions, vec![(2, 10), (3, 1)]);
}

#[test]
fn test_a_negative_line_counts_from_the_end() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "one\n\ntwo\n\nthree\n")],
        ".. include:: shared.rst\n   :start-line: -3\n   :end-line: -1\n",
    );

    // Then
    assert_eq!(codes(&document), vec![]);
    assert_eq!(paragraphs(&document.nodes), vec!["two".to_string()]);
}

#[test]
fn test_start_line_and_end_line_are_zero_based() {
    // Given docutils' 0-based, end-exclusive pair
    let document = parse_document(
        &[("shared.rst", "one\n\ntwo\n\nthree\n")],
        ".. include:: shared.rst\n   :start-line: 2\n   :end-line: 3\n",
    );

    // Then — index 2 is the third line, which holds `two`
    assert_eq!(paragraphs(&document.nodes), vec!["two".to_string()]);
}

#[test]
fn test_a_diagnostic_after_start_after_reports_its_line_in_the_file() {
    // Given a fragment whose unknown directive is on line 5 of the file
    let document = parse_document(
        &[("shared.rst", "skip\n\nBEGIN\n\n.. foo::\n")],
        ".. include:: shared.rst\n   :start-after: BEGIN\n",
    );

    // When
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");

    // Then — counted from the file's first line, not the selection's
    assert_eq!(span.start.line, 5);
}

#[test]
fn test_a_diagnostic_after_start_line_reports_its_line_in_the_file() {
    // Given a fragment whose unknown directive is on line 3 of the file
    let document = parse_document(
        &[("shared.rst", "skip\n\n.. foo::\n")],
        ".. include:: shared.rst\n   :start-line: 2\n",
    );

    // When
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");

    // Then
    assert_eq!(span.start.line, 3);
}

#[test]
fn test_an_unmatched_start_after_is_reported() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :start-after: nowhere\n",
    );

    // Then
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
}

#[test]
fn test_a_non_utf8_encoding_is_refused() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :encoding: latin-1\n",
    );

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::IncludeEncodingUnsupported]
    );
}

#[test]
fn test_a_marker_without_its_text_is_reported_and_ignored() {
    for option in ["start-after", "end-before"] {
        // Given / When
        let document = parse_document(
            &[("f.txt", "Text.\n")],
            &format!(".. include:: f.txt\n   :literal:\n   :{option}:\n"),
        );

        // Then
        assert_eq!(first_code_block(&document).content, "Text.");
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::DirectiveEmptyOptionValue]
        );
    }
}

#[test]
fn test_a_non_numeric_start_line_is_reported() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :start-line: top\n",
    );

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
}

#[test]
fn test_an_unknown_option_is_reported() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :nonsense: 1\n",
    );

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::DirectiveUnknownOption]
    );
}
