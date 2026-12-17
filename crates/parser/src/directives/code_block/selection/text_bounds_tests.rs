//! Tests for the text-addressed bounds: `:start-after:`, `:start-at:`,
//! `:end-before:` and `:end-at:`.

use std::num::NonZeroU32;

use rinx_ast::DiagnosticCode;

use super::Selection;
use super::test_support::{codes, select};

#[test]
fn test_start_after_begins_below_the_matching_line() {
    // Given
    let selection = Selection {
        start_after: Some("two".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        start_at: Some("two".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        end_before: Some("four".to_string()),
        ..Selection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid selection").text, "one\ntwo\nthree");
}

#[test]
fn test_end_at_stops_below_the_matching_line() {
    // Given
    let selection = Selection {
        end_at: Some("four".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        start_after: Some("one".to_string()),
        end_before: Some("five".to_string()),
        ..Selection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid region").text, "two\nthree\nfour");
}

#[test]
fn test_unmatched_start_after_text_is_reported() {
    // Given a marker that is not in the file — usually a typo
    let selection = Selection {
        start_after: Some("nowhere".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        end_before: Some("nowhere".to_string()),
        ..Selection::default()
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

#[test]
fn test_text_bounds_search_only_what_the_line_options_kept() {
    // Given a marker that exists in the file but not in the kept range
    let selection = Selection {
        lines: Some("1-2".to_string()),
        start_after: Some("four".to_string()),
        ..Selection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then — the narrowing happens first, so this is honestly not found
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeTextNotFound]
    );
}

#[test]
fn test_bounds_that_cross_select_nothing_and_are_reported() {
    // Given an end above the start
    let selection = Selection {
        start_after: Some("four".to_string()),
        end_before: Some("two".to_string()),
        ..Selection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeEmptySelection]
    );
}

#[test]
fn test_start_after_on_the_last_line_selects_nothing_and_is_reported() {
    // Given a marker with no lines below it
    let selection = Selection {
        start_after: Some("five".to_string()),
        ..Selection::default()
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
