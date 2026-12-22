//! Tests for `:lines:`, alone and within a marked region.

use std::num::NonZeroU32;

use rinx_ast::DiagnosticCode;

use super::super::test_support::{FILE, codes, select};
use super::{LineSelection, is_one_run, line_number};

#[test]
fn test_an_empty_selection_is_recognized_as_such() {
    // Given / When
    let selection = LineSelection::default();

    // Then
    assert!(selection.is_empty());
}

#[test]
fn test_a_selection_with_any_option_is_not_empty() {
    // Given / When
    let selection = LineSelection {
        lines: Some("1".to_string()),
        ..LineSelection::default()
    };

    // Then
    assert!(!selection.is_empty());
}

#[test]
fn test_no_options_selects_the_whole_file() {
    // Given / When
    let (selected, diagnostics) = select(&LineSelection::default());

    // Then
    let selected = selected.expect("the whole file is a valid selection");
    assert_eq!(selected.text, FILE);
    assert_eq!(selected.first_line, NonZeroU32::new(1));
    assert!(diagnostics.is_empty());
}

#[test]
fn test_lines_selects_the_named_lines() {
    // Given
    let selection = LineSelection {
        lines: Some("2-3".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    let selected = selected.expect("a valid range");
    assert_eq!(selected.text, "two\nthree");
    assert_eq!(selected.first_line, NonZeroU32::new(2));
}

#[test]
fn test_lines_accepts_a_mixed_list() {
    // Given
    let selection = LineSelection {
        lines: Some("1,3-4".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid list").text, "one\nthree\nfour");
}

#[test]
fn test_a_discontinuous_lines_selection_has_no_first_line() {
    // Given a list with a gap
    let selection = LineSelection {
        lines: Some("1,3".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then — `:lineno-match:` cannot number this, and says so rather than
    // picking one of the two runs.
    assert_eq!(selected.expect("a valid list").first_line, None);
}

#[test]
fn test_a_range_open_at_its_end_runs_to_the_last_line() {
    // Given Sphinx's right-open range
    let selection = LineSelection {
        lines: Some("3-".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    let selected = selected.expect("an open-ended range");
    assert_eq!(selected.text, "three\nfour\nfive");
    assert_eq!(selected.first_line, NonZeroU32::new(3));
    assert!(diagnostics.is_empty());
}

#[test]
fn test_a_range_open_at_its_start_runs_from_the_first_line() {
    // Given Sphinx's left-open range
    let selection = LineSelection {
        lines: Some("-2".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    let selected = selected.expect("an open-ended range");
    assert_eq!(selected.text, "one\ntwo");
    assert_eq!(selected.first_line, NonZeroU32::new(1));
    assert!(diagnostics.is_empty());
}

#[test]
fn test_an_open_ended_range_mixes_with_other_entries() {
    // Given
    let selection = LineSelection {
        lines: Some("1, 4-".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    let selected = selected.expect("a valid list");
    assert_eq!(selected.text, "one\nfour\nfive");
    assert_eq!(selected.first_line, None);
}

#[test]
fn test_a_range_open_at_both_ends_is_reported() {
    // Given a lone dash, which Sphinx refuses too
    let selection = LineSelection {
        lines: Some("-".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
}

#[test]
fn test_an_open_ended_range_starting_past_the_file_is_reported() {
    // Given — Sphinx reads `9-` as line 9 alone, which a 5-line file lacks
    let selection = LineSelection {
        lines: Some("9-".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
    assert!(
        diagnostics[0].message.contains("names line 9"),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn test_lines_past_the_end_of_the_file_is_reported() {
    // Given
    let selection = LineSelection {
        lines: Some("9".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
    assert!(
        diagnostics[0].message.contains("the file has 5"),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn test_a_backwards_lines_range_is_reported() {
    // Given
    let selection = LineSelection {
        lines: Some("4-2".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
}

#[test]
fn test_a_non_numeric_lines_entry_is_reported() {
    // Given
    let selection = LineSelection {
        lines: Some("two".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
}

#[test]
fn test_line_zero_is_reported_rather_than_accepted() {
    // Given — an author counting from zero, which reST never does
    let selection = LineSelection {
        lines: Some("0".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
}

#[test]
fn test_lines_past_the_end_leave_the_ones_there_are() {
    // Given
    let selection = LineSelection {
        lines: Some("4-4000000000".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    let selected = selected.expect("two lines are there");
    assert_eq!(selected.text, "four\nfive");
    assert_eq!(selected.first_line, NonZeroU32::new(4));
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
    assert!(
        diagnostics[0]
            .message
            .contains("names line 6, but the file")
    );
}

#[test]
fn test_lines_keep_their_written_order_and_repetitions() {
    // Given
    let selection = LineSelection {
        lines: Some("3,1-2,1".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    let selected = selected.expect("a valid list");
    assert_eq!(selected.text, "three\none\ntwo\none");
    assert_eq!(selected.first_line, None);
}

#[test]
fn test_lines_count_from_the_start_marker() {
    // Given a region of the lines two to four
    let selection = LineSelection {
        start_after: Some("one".to_string()),
        end_at: Some("four".to_string()),
        lines: Some("2-".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    let selected = selected.expect("lines of the region");
    assert_eq!(selected.text, "three\nfour");
    assert_eq!(selected.first_line, NonZeroU32::new(3));
    assert!(diagnostics.is_empty());
}

#[test]
fn test_lines_past_the_marked_region_are_reported() {
    // Given a line the file has, but the region does not
    let selection = LineSelection {
        start_after: Some("three".to_string()),
        lines: Some("3".to_string()),
        ..LineSelection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert!(selected.is_none());
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeInvalidLineRange]
    );
    assert!(diagnostics[0].message.contains("the markers select has 2"));
}

#[test]
fn test_is_one_run_only_without_gaps_and_repetitions() {
    // Given / When / Then
    assert!(is_one_run(&[2..=3, 4..=4, 5..=9]));
    assert!(!is_one_run(&[2..=3, 5..=5]));
    assert!(!is_one_run(&[2..=3, 3..=4]));
    assert!(!is_one_run(&[1..=usize::MAX, 1..=2]));
}

#[test]
fn test_line_number_counts_from_one() {
    // Given / When / Then
    assert_eq!(line_number(0), NonZeroU32::new(1));
}
