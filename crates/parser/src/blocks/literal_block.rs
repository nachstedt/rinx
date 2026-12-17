//! Literal blocks — what a paragraph ending in the `::` marker keeps of its
//! text, and the body the marker introduces, kept verbatim: either an
//! indented block or, ported from docutils' `QuotedLiteralBlock`, unindented
//! lines all starting with one quote character.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::indent::strip_common_indent;
use rinx_ast::{Diagnostic, DiagnosticCode};

/// The text a paragraph keeps when `text`, its trimmed lines joined by
/// newlines, ends in the literal-block marker `::`, or `None` when it does
/// not end in one.
///
/// Ported from docutils' `Body.paragraph`: a bare `::` keeps nothing (the
/// empty string), a `::` after a space or on a line of its own (the
/// "partially minimized" form) is dropped whole, and one directly after text
/// becomes `:`. A `::` after an odd number of backslashes is no marker: the
/// last backslash escapes its first colon (docutils matches
/// `(?<!\\)(\\\\)*::$`). The text kept is a prefix of `text`, so offsets
/// into it stay valid.
pub(super) fn paragraph_before_literal_marker(text: &str) -> Option<&str> {
    let before = text.strip_suffix("::")?;
    let backslashes = before.len() - before.trim_end_matches('\\').len();
    if backslashes % 2 == 1 {
        return None;
    }
    if before.is_empty() || before.ends_with([' ', '\n']) {
        Some(before.trim_end())
    } else {
        Some(&text[..text.len() - 1])
    }
}

/// Collects the literal block body following a `::`, starting at `start_index`.
///
/// - Skips every blank line before the body, as docutils' `get_indented` does.
/// - An indented body runs until indentation drops below its first line's,
///   and keeps its relative indentation once the common indent is stripped.
/// - An unindented body is a quoted literal block when its first line starts
///   with a [quote character](is_quote_character); see
///   [`collect_quoted_body`].
///
/// Consuming the whole indented run here is also what keeps a `>>>` inside a
/// literal block non-executable: [`super::doctest_block`] never re-examines
/// these lines.
///
/// Returns the lines consumed and the verbatim content, or `None` when no
/// body follows — then only the blank lines are consumed, and the caller
/// reports the missing block.
pub(super) fn collect_literal_block_body(
    lines: &[&str],
    start_index: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (usize, Option<String>) {
    let first = (start_index..lines.len())
        .find(|at| !lines[*at].trim().is_empty())
        .unwrap_or(lines.len());
    let Some(first_line) = lines.get(first) else {
        return (first - start_index, None);
    };
    let base_indent = first_line.chars().take_while(|c| c.is_whitespace()).count();

    let end = if base_indent == 0 {
        match collect_quoted_body(lines, first, diagnostics, ctx) {
            Some(end) => end,
            None => return (first - start_index, None),
        }
    } else {
        indented_body_end(lines, first, base_indent)
    };

    let body_lines = &lines[first..end];
    let content = if base_indent == 0 {
        body_lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        strip_common_indent(body_lines)
    };
    (end - start_index, Some(content))
}

/// The index past the last non-blank line indented at least `base_indent`
/// from `first` on; blank lines inside the run belong to it, trailing ones
/// do not.
fn indented_body_end(lines: &[&str], first: usize, base_indent: usize) -> usize {
    let mut end = first;
    for (at, line) in lines.iter().enumerate().skip(first) {
        if line.trim().is_empty() {
            continue;
        }
        if line.chars().take_while(|c| c.is_whitespace()).count() < base_indent {
            break;
        }
        end = at + 1;
    }
    end
}

/// The index past a quoted literal block opening at `first`, or `None` when
/// `lines[first]` does not start with a quote character.
///
/// Every following line must start with the same character; a blank line
/// ends the block silently, while an indented or differently started line
/// ends it with docutils' error and is left for the caller to parse.
fn collect_quoted_body(
    lines: &[&str],
    first: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<usize> {
    let quote = lines[first]
        .chars()
        .next()
        .filter(|c| is_quote_character(*c))?;
    let mut end = first + 1;
    while let Some(line) = lines.get(end) {
        if line.trim().is_empty() {
            break;
        }
        let ending = if line.starts_with(char::is_whitespace) {
            Some((
                DiagnosticCode::LiteralBlockUnexpectedIndentation,
                "Unexpected indentation.",
            ))
        } else if !line.starts_with(quote) {
            Some((
                DiagnosticCode::LiteralBlockInconsistentQuoting,
                "Inconsistent literal block quoting.",
            ))
        } else {
            None
        };
        if let Some((code, message)) = ending {
            diagnostics.push(Diagnostic::at(
                code,
                message,
                ctx.line_span(end, line.trim_end()),
            ));
            break;
        }
        end += 1;
    }
    Some(end)
}

/// Whether `c` can open a quoted literal block: 7-bit ASCII punctuation,
/// docutils' `nonalphanum7bit` character class.
fn is_quote_character(c: char) -> bool {
    matches!(c, '!'..='/' | ':'..='@' | '['..='`' | '{'..='~')
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{DiagnosticCode, Domain};

    fn collect(lines: &[&str]) -> (usize, Option<String>, Diagnostics) {
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let (consumed, content) = collect_literal_block_body(lines, 1, &mut diagnostics, &ctx);
        (consumed, content, diagnostics)
    }

    fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
        diagnostics.entries().iter().map(|d| d.code).collect()
    }

    #[test]
    fn test_paragraph_before_literal_marker_is_none_without_a_marker() {
        // Given / When / Then
        assert_eq!(paragraph_before_literal_marker("Text:"), None);
    }

    #[test]
    fn test_paragraph_before_literal_marker_reduces_a_marker_after_text_to_a_colon() {
        // Given / When / Then
        assert_eq!(paragraph_before_literal_marker("Text::"), Some("Text:"));
    }

    #[test]
    fn test_paragraph_before_literal_marker_drops_a_marker_after_a_space_whole() {
        // Given / When / Then — the partially minimized form
        assert_eq!(paragraph_before_literal_marker("Text  ::"), Some("Text"));
    }

    #[test]
    fn test_paragraph_before_literal_marker_drops_a_marker_on_its_own_line_whole() {
        // Given / When / Then
        assert_eq!(
            paragraph_before_literal_marker("Some\ntext\n::"),
            Some("Some\ntext")
        );
    }

    #[test]
    fn test_paragraph_before_literal_marker_is_none_for_an_escaped_marker() {
        // Given / When / Then — an odd count of backslashes escapes the marker
        assert_eq!(paragraph_before_literal_marker("Text\\::"), None);
        assert_eq!(paragraph_before_literal_marker("Text\\\\\\::"), None);
    }

    #[test]
    fn test_paragraph_before_literal_marker_keeps_a_marker_after_an_escaped_backslash() {
        // Given / When / Then — an even count escapes only backslashes
        assert_eq!(
            paragraph_before_literal_marker("Text\\\\::"),
            Some("Text\\\\:")
        );
    }

    #[test]
    fn test_paragraph_before_literal_marker_keeps_nothing_of_a_bare_marker() {
        // Given / When / Then
        assert_eq!(paragraph_before_literal_marker("::"), Some(""));
    }

    #[test]
    fn test_collect_literal_block_body_reads_an_indented_block() {
        // Given
        let lines = ["Text::", "", "    code", "      more", "", "Next"];

        // When
        let (consumed, content, diagnostics) = collect(&lines);

        // Then — the trailing blank line is left to the caller
        assert_eq!(content.as_deref(), Some("code\n  more"));
        assert_eq!(consumed, 3);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_collect_literal_block_body_skips_every_leading_blank_line() {
        // Given — docutils trims all blank lines before an indented block
        let lines = ["Text::", "", "", "    code"];

        // When
        let (consumed, content, _) = collect(&lines);

        // Then
        assert_eq!(content.as_deref(), Some("code"));
        assert_eq!(consumed, 3);
    }

    #[test]
    fn test_collect_literal_block_body_finds_none_before_an_unindented_word() {
        // Given
        let lines = ["Text::", "", "Next"];

        // When
        let (consumed, content, diagnostics) = collect(&lines);

        // Then — the blank line is consumed, "Next" is left for the caller
        assert_eq!(content, None);
        assert_eq!(consumed, 1);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_collect_literal_block_body_finds_none_at_end_of_input() {
        // Given
        let lines = ["Text::", ""];

        // When
        let (_, content, _) = collect(&lines);

        // Then
        assert_eq!(content, None);
    }

    #[test]
    fn test_collect_literal_block_body_reads_a_quoted_block_verbatim() {
        // Given
        let lines = ["Text::", "", "> quoted", "> more", "", "Next"];

        // When
        let (consumed, content, diagnostics) = collect(&lines);

        // Then — the quote characters are part of the content
        assert_eq!(content.as_deref(), Some("> quoted\n> more"));
        assert_eq!(consumed, 3);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_collect_literal_block_body_reads_a_quoted_block_after_several_blank_lines() {
        // Given
        let lines = ["Text::", "", "", "- item"];

        // When
        let (consumed, content, _) = collect(&lines);

        // Then
        assert_eq!(content.as_deref(), Some("- item"));
        assert_eq!(consumed, 3);
    }

    #[test]
    fn test_collect_literal_block_body_ends_a_quoted_block_at_another_quote_character() {
        // Given
        let lines = ["Text::", "", "> q", "# r"];

        // When
        let (consumed, content, diagnostics) = collect(&lines);

        // Then — "# r" is left for the caller to parse
        assert_eq!(content.as_deref(), Some("> q"));
        assert_eq!(consumed, 2);
        assert_eq!(
            codes(&diagnostics),
            [DiagnosticCode::LiteralBlockInconsistentQuoting]
        );
    }

    #[test]
    fn test_collect_literal_block_body_ends_a_quoted_block_at_an_unquoted_line() {
        // Given
        let lines = ["Text::", "", "> q", "r"];

        // When
        let (consumed, _, diagnostics) = collect(&lines);

        // Then
        assert_eq!(consumed, 2);
        assert_eq!(
            codes(&diagnostics),
            [DiagnosticCode::LiteralBlockInconsistentQuoting]
        );
    }

    #[test]
    fn test_collect_literal_block_body_ends_a_quoted_block_at_an_indented_line() {
        // Given
        let lines = ["Text::", "", "> q", "  r"];

        // When
        let (consumed, _, diagnostics) = collect(&lines);

        // Then
        assert_eq!(consumed, 2);
        assert_eq!(
            codes(&diagnostics),
            [DiagnosticCode::LiteralBlockUnexpectedIndentation]
        );
    }

    #[test]
    fn test_indented_body_end_keeps_inner_blank_lines_but_not_trailing_ones() {
        // Given
        let lines = ["    a", "", "      b", "", "c"];

        // When / Then
        assert_eq!(indented_body_end(&lines, 0, 4), 3);
    }

    #[test]
    fn test_collect_quoted_body_declines_a_line_opening_with_a_letter() {
        // Given
        let lines = ["Next"];
        let mut diagnostics = Diagnostics::default();

        // When
        let end = collect_quoted_body(&lines, 0, &mut diagnostics, &ParseCtx::default());

        // Then
        assert_eq!(end, None);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_is_quote_character_takes_7_bit_punctuation_only() {
        // Given / When / Then
        for quote in ['!', '/', ':', '@', '[', '`', '{', '~', '>', '\\'] {
            assert!(is_quote_character(quote), "{quote:?}");
        }
        for other in ['a', 'Z', '0', ' ', 'ä', '\u{2014}'] {
            assert!(!is_quote_character(other), "{other:?}");
        }
    }
}
