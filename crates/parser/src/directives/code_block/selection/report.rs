//! The problems both ways of selecting part of a file can have.

use rinx_ast::{Diagnostic, DiagnosticCode, Span};

use crate::diagnostics::Diagnostics;

/// Reports that the selection leaves nothing of a file of `total` lines.
pub(super) fn report_empty_selection(
    total: usize,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) {
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeEmptySelection,
        format!("{directive}: the selection options match no lines of the file, which has {total}"),
        span,
    ));
}

/// Reports that the text of the marker `option` was not found where it was
/// searched, telling a marker `file` does not hold from one it holds only
/// outside of what the options applied before left to search.
pub(super) fn report_missing_marker(
    file: &str,
    needle: &str,
    option: &str,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) {
    let place = if file.contains(needle) {
        "is in the file, but not where the other selection options leave it to be found"
    } else {
        "appears nowhere in the file"
    };
    // A marker may span lines; the message stays on one.
    let needle = needle.replace('\n', "\\n");
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeTextNotFound,
        format!("{directive}: {option} text '{needle}' {place}"),
        span,
    ));
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{FILE, a_span, codes};
    use super::*;

    #[test]
    fn test_report_empty_selection_names_the_files_size() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        report_empty_selection(5, "include", &mut diagnostics, Some(a_span()));

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeEmptySelection]
        );
        assert!(diagnostics[0].message.contains("which has 5"));
    }

    #[test]
    fn test_report_missing_marker_keeps_a_marker_over_two_lines_on_one() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        report_missing_marker(
            FILE,
            "a\nb",
            ":start-after:",
            "include",
            &mut diagnostics,
            None,
        );

        // Then
        assert!(diagnostics[0].message.contains("'a\\nb'"));
    }

    #[test]
    fn test_report_missing_marker_tells_absent_from_out_of_reach() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        for needle in ["nowhere", "two"] {
            report_missing_marker(
                FILE,
                needle,
                ":end-at:",
                "literalinclude",
                &mut diagnostics,
                Some(a_span()),
            );
        }

        // Then
        assert!(diagnostics[0].message.contains("nowhere in the file"));
        assert!(diagnostics[1].message.contains("'two' is in the file, but"));
    }
}
