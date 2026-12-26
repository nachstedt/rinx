//! `:emphasize-lines:` — which of a block's own lines are called out.
//!
//! Validated against the block's line count while parsing, so an out-of-range
//! line is reported where it was written rather than silently dropped by the
//! renderer. Shared with `.. literalinclude::`, whose emphasized lines are
//! counted over the text it selected from the file.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use rinx_ast::{Diagnostic, DiagnosticCode};

use crate::diagnostics::Diagnostics;
use crate::directives::option_value::Located;

use super::line_range::parse_line_range;

/// Expands an `:emphasize-lines:` value into sorted, deduplicated line
/// numbers, dropping and reporting any that the block does not have.
pub(in crate::directives) fn resolve_emphasize_lines(
    raw: Option<&Located<String>>,
    line_count: usize,
    directive: &str,
    diagnostics: &mut Diagnostics,
) -> Vec<NonZeroU32> {
    let Some(written) = raw else {
        return Vec::new();
    };
    emphasized_lines(&written.value, line_count, |message| {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CodeBlockEmphasizeLinesInvalid,
            format!("{directive}: :emphasize-lines: {message}"),
            written.span(),
        ));
    })
}

/// The lines of a block of `line_count` that `value` names, sorted and each
/// once. What is wrong with an entry goes to `report`.
pub(crate) fn emphasized_lines(
    value: &str,
    line_count: usize,
    mut report: impl FnMut(String),
) -> Vec<NonZeroU32> {
    let mut lines = BTreeSet::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Ok(range) = parse_line_range(part, line_count) else {
            report(format!("could not read '{part}'"));
            continue;
        };
        if *range.end() > line_count {
            let line = (*range.start()).max(line_count + 1);
            report(format!(
                "line {line} is past the end of a {line_count}-line block"
            ));
        }
        lines.extend(*range.start()..=(*range.end()).min(line_count));
    }
    lines
        .into_iter()
        .filter_map(|line| NonZeroU32::new(u32::try_from(line).ok()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{codes, parse};
    use rinx_ast::DiagnosticCode;

    #[test]
    fn test_parse_code_block_expands_an_emphasize_lines_range() {
        // Given
        let body = [
            "   :emphasize-lines: 1,3-5",
            "",
            "   a",
            "   b",
            "   c",
            "   d",
            "   e",
        ];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![1, 3, 4, 5]);
    }

    #[test]
    fn test_parse_code_block_sorts_and_deduplicates_emphasized_lines() {
        // Given — written out of order, with an overlap
        let body = ["   :emphasize-lines: 3,1,2-3", "", "   a", "   b", "   c"];

        // When
        let (block, _) = parse("python", &body);

        // Then
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![1, 2, 3]);
    }

    #[test]
    fn test_parse_code_block_reports_an_emphasized_line_past_the_end() {
        // Given — a two-line block asked to emphasize line nine
        let body = ["   :emphasize-lines: 1,9", "", "   a", "   b"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then — the valid one survives, the impossible one is reported
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CodeBlockEmphasizeLinesInvalid]
        );
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![1]);
    }

    #[test]
    fn test_parse_code_block_reports_an_unreadable_emphasize_lines_entry() {
        // Given
        let body = ["   :emphasize-lines: 1,two", "", "   a", "   b"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CodeBlockEmphasizeLinesInvalid]
        );
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![1]);
    }

    #[test]
    fn test_parse_code_block_rejects_a_backwards_emphasize_range() {
        // Given — `5-3` names no lines at all
        let body = ["   :emphasize-lines: 5-3", "", "   a", "   b", "   c"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CodeBlockEmphasizeLinesInvalid]
        );
        assert!(block.emphasize_lines.is_empty());
    }

    #[test]
    fn test_parse_code_block_fills_in_an_open_emphasize_range() {
        // Given Sphinx's ranges open at either end
        let body = [
            "   :emphasize-lines: -1,3-",
            "",
            "   a",
            "   b",
            "   c",
            "   d",
        ];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![1, 3, 4]);
    }

    #[test]
    fn test_parse_code_block_reports_a_range_past_the_end_once() {
        // Given a range far longer than the block
        let body = ["   :emphasize-lines: 2-4000000000", "", "   a", "   b"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CodeBlockEmphasizeLinesInvalid]
        );
        assert!(diagnostics[0].message.contains("line 3 is past the end"));
        let emphasized: Vec<u32> = block.emphasize_lines.iter().map(|l| l.get()).collect();
        assert_eq!(emphasized, vec![2]);
    }
}
