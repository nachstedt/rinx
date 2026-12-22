//! Tests for the `:encoding:` check.

use rinx_ast::DiagnosticCode;

use super::super::test_support::{a_span, codes};
use super::check_encoding;
use crate::diagnostics::Diagnostics;

#[test]
fn test_check_encoding_accepts_utf8_and_its_subsets() {
    // Given / When / Then
    for encoding in ["utf-8", "UTF-8", "utf8", "ascii", "us-ascii"] {
        let mut diagnostics = Diagnostics::default();
        assert!(
            check_encoding(Some(encoding), "include", &mut diagnostics, Some(a_span())),
            "{encoding} should be accepted"
        );
        assert!(diagnostics.is_empty());
    }
}

#[test]
fn test_check_encoding_accepts_an_absent_option() {
    // Given / When
    let mut diagnostics = Diagnostics::default();
    let accepted = check_encoding(None, "include", &mut diagnostics, Some(a_span()));

    // Then
    assert!(accepted);
    assert!(diagnostics.is_empty());
}

#[test]
fn test_check_encoding_reports_anything_else() {
    // Given
    let mut diagnostics = Diagnostics::default();

    // When
    let accepted = check_encoding(Some("latin-1"), "include", &mut diagnostics, Some(a_span()));

    // Then
    assert!(!accepted);
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::IncludeEncodingUnsupported]
    );
}
