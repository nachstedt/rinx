//! Tests for the markers: `:start-after:`, `:start-at:`,
//! `:end-before:` and `:end-at:`.

use std::num::NonZeroU32;

use rinx_ast::DiagnosticCode;

use super::super::test_support::{a_span, codes, select};
use super::{LineSelection, SelectedLines};
use crate::diagnostics::Diagnostics;

#[test]
fn test_start_after_begins_below_the_matching_line() {
    // Given
    let selection = LineSelection {
        start_after: Some("two".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then — the marker line itself stays out
    let selected = selected.expect("a valid selection");
    assert_eq!(selected.text, "three\nfour\nfive");
    assert_eq!(selected.first_line, NonZeroU32::new(3));
}

#[test]
fn test_start_at_begins_on_the_matching_line() {
    // Given
    let selection = LineSelection {
        start_at: Some("two".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then — unlike `:start-after:`, the marker is kept
    assert_eq!(
        selected.expect("a valid selection").text,
        "two\nthree\nfour\nfive"
    );
}

#[test]
fn test_end_before_stops_above_the_matching_line() {
    // Given
    let selection = LineSelection {
        end_before: Some("four".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid selection").text, "one\ntwo\nthree");
}

#[test]
fn test_end_at_stops_below_the_matching_line() {
    // Given
    let selection = LineSelection {
        end_at: Some("four".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(
        selected.expect("a valid selection").text,
        "one\ntwo\nthree\nfour"
    );
}

#[test]
fn test_start_after_and_end_before_bracket_a_region() {
    // Given the shape a marked-up example file is written for
    let selection = LineSelection {
        start_after: Some("one".to_string()),
        end_before: Some("five".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid region").text, "two\nthree\nfour");
}

#[test]
fn test_unmatched_start_after_text_is_reported() {
    // Given a marker that is not in the file — usually a typo
    let selection = LineSelection {
        start_after: Some("nowhere".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then — reported, not silently answered with nothing
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeTextNotFound]
    );
    assert!(
        diagnostics[0].message.contains("nowhere"),
        "{}",
        diagnostics[0].message
    );
    assert!(
        diagnostics[0].message.contains(":start-after:"),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn test_unmatched_end_before_text_is_reported() {
    // Given
    let selection = LineSelection {
        end_before: Some("nowhere".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeTextNotFound]
    );
}

/// Applies `selection` to `file`, which must report nothing.
fn select_from(file: &str, selection: &LineSelection) -> SelectedLines {
    let mut diagnostics = Diagnostics::default();
    let selected = selection.apply(file, "literalinclude", &mut diagnostics, Some(a_span()));
    assert_eq!(codes(&diagnostics), vec![]);
    selected.expect("a valid selection")
}

/// A file whose region is bracketed by one marker written twice.
const TWICE: &str = "intro\nMARK\nWanted.\nMARK\nrest\n";

#[test]
fn test_the_end_marker_is_searched_below_the_start_marker() {
    // Given one marker for both ends
    let marker = || Some("MARK".to_string());
    let after_before = LineSelection {
        start_after: marker(),
        end_before: marker(),
        ..LineSelection::default()
    };
    let after_at = LineSelection {
        start_after: marker(),
        end_at: marker(),
        ..LineSelection::default()
    };

    // When / Then
    assert_eq!(select_from(TWICE, &after_before).text, "Wanted.");
    assert_eq!(select_from(TWICE, &after_at).text, "Wanted.\nMARK");
}

#[test]
fn test_end_before_passes_over_the_first_line() {
    // Given a start marker that is kept and matches the end marker too
    let selection = LineSelection {
        start_at: Some("MARK".to_string()),
        end_before: Some("MARK".to_string()),
        ..LineSelection::default()
    };

    // When
    let selected = select_from(TWICE, &selection);

    // Then
    assert_eq!(selected.text, "MARK\nWanted.");
    assert_eq!(selected.first_line, NonZeroU32::new(2));
}

#[test]
fn test_end_at_accepts_the_first_line() {
    // Given
    let selection = LineSelection {
        start_at: Some("MARK".to_string()),
        end_at: Some("MARK".to_string()),
        ..LineSelection::default()
    };

    // When / Then
    assert_eq!(select_from(TWICE, &selection).text, "MARK");
}

#[test]
fn test_an_end_marker_only_above_the_start_marker_is_reported() {
    // Given
    let selection = LineSelection {
        start_after: Some("four".to_string()),
        end_before: Some("two".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then — as Sphinx, which looks for it below the start marker only
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeTextNotFound]
    );
    assert!(diagnostics[0].message.contains("is in the file, but"));
}

#[test]
fn test_start_after_on_the_last_line_selects_nothing_and_is_reported() {
    // Given a marker with no lines below it
    let selection = LineSelection {
        start_after: Some("five".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeEmptySelection]
    );
    assert!(
        diagnostics[0].message.contains("which has 5"),
        "{}",
        diagnostics[0].message
    );
}
