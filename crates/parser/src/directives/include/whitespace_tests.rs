//! Tabs and form feeds of an included file.

use rinx_ast::{DiagnosticCode, Node};

use super::test_support::{codes, paragraphs, parse_document};

#[test]
fn test_tab_width_expands_tabs_before_the_text_is_parsed() {
    // Given a fragment indented with a tab, which would otherwise make a
    // block quote of an unpredictable depth
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :tab-width: 4\n",
    );

    // Then
    assert_eq!(paragraphs(&document.nodes), vec!["Text.".to_string()]);
}

#[test]
fn test_a_diagnostic_after_an_expanded_tab_reports_its_column_in_the_file() {
    // Given a fragment whose undefined substitution follows a tab, which
    // `:tab-width: 8` widens to eight spaces before parsing
    let document = parse_document(
        &[("tab.rst", "\t|nosub|\n")],
        ".. include:: tab.rst\n   :tab-width: 8\n",
    );

    // When
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");

    // Then — characters 2 to 8 of the file, not of the expanded text
    assert_eq!(
        (span.start.line, span.start.column, span.end.column),
        (1, 2, 9)
    );
}

#[test]
fn test_a_diagnostic_after_an_expanded_tab_in_a_selection_reports_its_file_column() {
    // Given a selection starting below a line that has a tab of its own
    let document = parse_document(
        &[("tab.rst", "skip\tthis\n\n\t|nosub|\n")],
        ".. include:: tab.rst\n   :tab-width: 4\n   :start-line: 2\n",
    );

    // When
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");

    // Then — the map is keyed by the file's own lines
    assert_eq!((span.start.line, span.start.column), (3, 2));
}

/// A fragment whose markers hold a tab, with a tabbed line on either side
/// of the warning `|nosub|` raises.
const TABBED_MARKERS: &str = "skip\tthis\nBE\tGIN\n\n\t|nosub|\n\nE\tND\nrest\n";

#[test]
fn test_a_marker_written_with_a_tab_is_not_found_in_a_tabbed_file() {
    // Given a marker whose tab is expanded with the document's others
    let document = parse_document(
        &[("tab.rst", TABBED_MARKERS)],
        ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: BE\tGIN\n",
    );

    // Then — the file is searched as it is written, as in docutils
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
}

#[test]
fn test_a_marker_spelling_the_expanded_tab_is_not_found() {
    // Given a marker with the spaces `:tab-width: 4` would leave
    let document = parse_document(
        &[("tab.rst", TABBED_MARKERS)],
        ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: BE  GIN\n",
    );

    // Then — the file does not hold it, as in docutils
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
}

#[test]
fn test_a_diagnostic_below_a_tabbed_marker_reports_its_file_position() {
    // Given a selection found by text, starting below two tabbed lines
    let document = parse_document(
        &[("tab.rst", TABBED_MARKERS)],
        ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: GIN\n   \
         :end-before: ND\n",
    );

    // When
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");

    // Then — line 4 of the file, characters 2 to 8
    assert_eq!(
        (span.start.line, span.start.column, span.end.column),
        (4, 2, 9)
    );
}

#[test]
fn test_a_fragments_tabs_reach_stops_of_eight_columns_without_a_tab_width() {
    // Given
    let document = parse_document(&[("tab.rst", "1.\t|nosub|\n")], ".. include:: tab.rst\n");

    // Then — a list, and the warning at characters 4 to 10 of the file
    assert!(matches!(document.nodes[0], Node::EnumeratedList { .. }));
    let span = document.diagnostics[0].span.expect("positioned");
    assert_eq!((span.start.column, span.end.column), (4, 11));
}

#[test]
fn test_a_parsed_fragment_loses_its_tabs_under_a_width_of_zero_or_less() {
    for width in ["0", "-1"] {
        // Given / When
        let document = parse_document(
            &[("tab.rst", "a\tb |nosub|\n")],
            &format!(".. include:: tab.rst\n   :tab-width: {width}\n"),
        );

        // Then — as in docutils, and columns are still the file's
        assert!(paragraphs(&document.nodes)[0].starts_with("ab "));
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!((span.start.column, span.end.column), (5, 12));
    }
}

#[test]
fn test_a_form_feed_in_a_fragment_is_parsed_as_a_space() {
    // Given / When
    let document = parse_document(
        &[("page.rst", "One\u{c}page.\n\n-\u{b}item\n")],
        ".. include:: page.rst\n",
    );

    // Then
    assert_eq!(paragraphs(&document.nodes[..1]), ["One page."]);
    assert!(matches!(document.nodes[1], Node::BulletList { .. }));
}

#[test]
fn test_a_marker_is_compared_with_the_files_own_form_feed() {
    // Given a marker spelling the space the form feed is parsed as
    let document = parse_document(
        &[("page.rst", "BE\u{c}GIN\n\nText.\n")],
        ".. include:: page.rst\n   :start-after: BE GIN\n",
    );

    // Then the file does not hold it, as in docutils
    assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
}

#[test]
fn test_a_non_numeric_tab_width_is_reported() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n   :tab-width: wide\n",
    );

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::IncludeInvalidTabWidth]
    );
}
