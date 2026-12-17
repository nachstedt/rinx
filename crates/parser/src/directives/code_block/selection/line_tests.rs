//! Tests for the line-addressed options: `:lines:` and docutils'
//! `:start-line:`/`:end-line:`.

use std::num::NonZeroU32;

use rinx_ast::DiagnosticCode;

use super::Selection;
use super::test_support::{FILE, codes, select};

#[test]
fn test_an_empty_selection_is_recognized_as_such() {
    // Given / When
    let selection = Selection::default();

    // Then
    assert!(selection.is_empty());
}

#[test]
fn test_a_selection_with_any_option_is_not_empty() {
    // Given / When
    let selection = Selection {
        lines: Some("1".to_string()),
        ..Selection::default()
    };

    // Then
    assert!(!selection.is_empty());
}

#[test]
fn test_no_options_selects_the_whole_file() {
    // Given / When
    let (selected, diagnostics) = select(&Selection::default());

    // Then
    let selected = selected.expect("the whole file is a valid selection");
    assert_eq!(selected.text, FILE);
    assert_eq!(selected.first_line, NonZeroU32::new(1));
    assert!(diagnostics.is_empty());
}

#[test]
fn test_lines_selects_the_named_lines() {
    // Given
    let selection = Selection {
        lines: Some("2-3".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("1,3-4".to_string()),
        ..Selection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid list").text, "one\nthree\nfour");
}

#[test]
fn test_a_discontinuous_lines_selection_has_no_first_line() {
    // Given a list with a gap
    let selection = Selection {
        lines: Some("1,3".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("3-".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("-2".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("1, 4-".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("-".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("9-".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("9".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("4-2".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("two".to_string()),
        ..Selection::default()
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
    let selection = Selection {
        lines: Some("0".to_string()),
        ..Selection::default()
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
fn test_start_line_and_end_line_are_zero_based_and_end_exclusive() {
    // Given docutils' pair, which indexes from zero unlike everything else
    let selection = Selection {
        start_line: Some(1),
        end_line: Some(3),
        ..Selection::default()
    };

    // When
    let (selected, _) = select(&selection);

    // Then — indices 1 and 2, which an author reads as lines 2 and 3
    let selected = selected.expect("a valid range");
    assert_eq!(selected.text, "two\nthree");
    assert_eq!(selected.first_line, NonZeroU32::new(2));
}

#[test]
fn test_an_end_line_past_the_file_is_clamped_rather_than_reported() {
    // Given — docutils treats this as "to the end", not as a mistake
    let selection = Selection {
        start_line: Some(3),
        end_line: Some(99),
        ..Selection::default()
    };

    // When
    let (selected, diagnostics) = select(&selection);

    // Then
    assert_eq!(selected.expect("a valid range").text, "four\nfive");
    assert!(diagnostics.is_empty());
}

#[test]
fn test_a_start_line_past_the_file_is_reported() {
    // Given
    let selection = Selection {
        start_line: Some(99),
        ..Selection::default()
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
fn test_an_end_line_before_the_start_line_is_reported() {
    // Given
    let selection = Selection {
        start_line: Some(3),
        end_line: Some(1),
        ..Selection::default()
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
