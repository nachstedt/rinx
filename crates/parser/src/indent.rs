//! Generic leading-whitespace helpers, used wherever a construct needs to
//! measure or strip indentation — enumerated lists deciding whether a line
//! continues an item, doctest blocks dedenting their content, directive
//! bodies deciding what belongs to them. Deliberately knows nothing about
//! any particular construct.

use crate::tab_expansion::{TabWidth, expand_tabs};

/// Counts the leading whitespace characters on a line, char-based (not
/// byte-based) so it doesn't panic on multi-byte characters near the
/// indentation boundary. Chars are the unit every indentation-sensitive
/// construct measures in.
pub(crate) fn indent_width(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// How far a line of a document is indented, in the columns the parser
/// measures: a tab reaches the next tab stop.
///
/// For an editor reading the lines around the cursor as they are written; the
/// parser's own lines have had their tabs expanded already.
#[must_use]
pub fn indent_columns(line: &str) -> usize {
    let indentation = &line[..line.len() - line.trim_start().len()];
    indent_width(&expand_tabs(indentation, TabWidth::DEFAULT).text)
}

/// Drops the first `indent_chars` *characters* of `s`, yielding `""` when the
/// line is shorter than that. Char-based for the same reason
/// [`indent_width`] is.
pub(crate) fn strip_indent(s: &str, indent_chars: usize) -> &str {
    let mut indices = s.char_indices();
    if let Some((idx, _)) = indices.nth(indent_chars) {
        &s[idx..]
    } else {
        ""
    }
}

/// The indentation every non-blank line of `lines` shares: the least any of
/// them has, or `0` when all are blank. docutils strips exactly this off a
/// block whose indentation it does not know, whichever line has it.
pub(crate) fn common_indent(lines: &[&str]) -> usize {
    lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| indent_width(line))
        .min()
        .unwrap_or(0)
}

/// Strips the indentation `body_lines` share off each of them, preserving the
/// relative indentation within the block (so nested Python source, for
/// instance, survives intact). A blank line becomes empty.
pub(crate) fn unindent_body_lines<'a>(body_lines: &[&'a str]) -> Vec<&'a str> {
    let indent = common_indent(body_lines);
    body_lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                ""
            } else {
                strip_indent(line, indent)
            }
        })
        .collect()
}

/// `body_lines` as one text, without the indentation they share. A blank line
/// becomes empty.
#[must_use]
pub fn strip_common_indent(body_lines: &[&str]) -> String {
    unindent_body_lines(body_lines).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_indent_columns_counts_a_tab_up_to_its_stop() {
        // Given / When / Then
        assert_eq!(indent_columns("   a\tb"), 3);
        assert_eq!(indent_columns("\ta"), 8);
        assert_eq!(indent_columns("  \t a"), 9);
        assert_eq!(indent_columns("a"), 0);
    }

    #[test]
    fn test_strip_common_indent_removes_the_shared_leading_whitespace() {
        // Given
        let lines = vec!["    first", "    second"];

        // When
        let content = strip_common_indent(&lines);

        // Then
        assert_eq!(content, "first\nsecond");
    }

    #[test]
    fn test_strip_common_indent_preserves_relative_indentation() {
        // Given — the property that makes this usable for Python source.
        let lines = vec!["    def f():", "        return 1"];

        // When
        let content = strip_common_indent(&lines);

        // Then — only the shared four spaces go; the inner four remain.
        assert_eq!(content, "def f():\n    return 1");
    }

    #[test]
    fn test_strip_common_indent_normalizes_blank_lines_to_empty_strings() {
        // Given — a blank line that is shorter than the common indent.
        let lines = vec!["    first", "", "    second"];

        // When
        let content = strip_common_indent(&lines);

        // Then — the blank line must not influence the minimum, and must not
        // become a run of stray spaces.
        assert_eq!(content, "first\n\nsecond");
    }

    #[test]
    fn test_strip_common_indent_uses_the_least_indented_line_as_the_baseline() {
        // Given — the first line is deeper than a later one.
        let lines = vec!["        deep", "    shallow"];

        // When
        let content = strip_common_indent(&lines);

        // Then
        assert_eq!(content, "    deep\nshallow");
    }

    #[test]
    fn test_strip_common_indent_leaves_unindented_lines_untouched() {
        // Given
        let lines = vec!["no indent", "still none"];

        // When
        let content = strip_common_indent(&lines);

        // Then
        assert_eq!(content, "no indent\nstill none");
    }

    #[test]
    fn test_strip_common_indent_returns_empty_string_for_no_lines() {
        // Given
        let lines: Vec<&str> = Vec::new();

        // When
        let content = strip_common_indent(&lines);

        // Then
        assert_eq!(content, "");
    }

    #[test]
    fn test_strip_common_indent_handles_only_blank_lines() {
        // Given — no non-blank line to derive a minimum indent from.
        let lines = vec!["", "   "];

        // When
        let content = strip_common_indent(&lines);

        // Then
        assert_eq!(content, "\n");
    }

    #[test]
    fn test_indent_width_counts_leading_whitespace() {
        // Given / When / Then
        assert_eq!(indent_width("   text"), 3);
        assert_eq!(indent_width("text"), 0);
        assert_eq!(indent_width("  "), 2);
    }

    #[test]
    fn test_indent_width_does_not_panic_on_multibyte_char_after_indent() {
        // Given — a multi-byte character immediately after the indentation,
        // exercising the char-based (not byte-based) counting
        let line = "  éfoo";
        // When
        let width = indent_width(line);
        // Then
        assert_eq!(width, 2);
    }

    #[test]
    fn test_unindent_body_lines_strips_common_indentation() {
        // Given a body whose lines share a 4-space common indent
        let body_lines = ["    First line.", "    Second line.", "", "    Third line."];

        // When unindenting the body
        let result = unindent_body_lines(&body_lines);

        // Then the common indent is stripped from every line
        assert_eq!(
            result,
            vec!["First line.", "Second line.", "", "Third line."]
        );
    }

    #[test]
    fn test_unindent_body_lines_empties_blank_lines() {
        // Given / When / Then
        assert_eq!(
            unindent_body_lines(&["    First line.", "  ", "      "]),
            ["First line.", "", ""]
        );
    }

    #[test]
    fn test_unindent_body_lines_keeps_the_text_of_a_line_left_of_the_first() {
        // Given — a multi-byte character where the first line's indentation
        // would reach into the second line's text
        let body_lines = ["   Deeper.", "  éfoo"];

        // When
        let result = unindent_body_lines(&body_lines);

        // Then
        assert_eq!(result, [" Deeper.", "éfoo"]);
    }

    #[test]
    fn test_common_indent_is_the_least_of_the_non_blank_lines() {
        // Given / When / Then
        assert_eq!(common_indent(&["", "    x", " ", "  y"]), 2);
        assert_eq!(common_indent(&[" "]), 0);
        assert_eq!(common_indent(&[]), 0);
    }
}
