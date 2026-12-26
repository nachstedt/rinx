//! Collecting the lines below a directive's marker that belong to it.
//!
//! Also reached from `crate::blocks::comment`, since an RST comment is the
//! same `.. ` explicit-markup construct and its body is delimited by exactly
//! the same rule.

use crate::indent::indent_width;

/// The lines of an explicit-markup block below its intro line.
pub(crate) struct DirectiveBody<'a> {
    /// Source lines consumed, including the blank ones trimmed off either end.
    pub(crate) consumed: usize,
    /// The body proper, with leading and trailing blank lines removed.
    pub(crate) lines: Vec<&'a str>,
    /// How many lines below `start_index` `lines[0]` actually sits — the
    /// leading blank lines that were trimmed.
    ///
    /// Recorded rather than discarded so a caller can rebase a
    /// [`ParseCtx`](crate::ParseCtx) onto the body: without it, every
    /// diagnostic raised inside a directive whose body starts after a blank
    /// line would point one line too high.
    pub(crate) first_line_offset: usize,
}

/// Collects the indented body belonging to a directive/comment whose own
/// intro line has `min_indent` leading whitespace characters.
///
/// Only lines indented *more* than `min_indent` (plus blank lines) are part
/// of the body; a line indented at or below `min_indent` ends it. This
/// distinguishes true nested body content from a sibling block at the same
/// indentation — e.g. a bodyless `.. index:: single: x` immediately followed
/// by a paragraph at the same indent level (common inside glossary entries,
/// list items, and other indented containers) must not swallow that
/// paragraph as if it were the directive's own body.
pub(crate) fn collect_directive_body<'a>(
    lines: &[&'a str],
    start_index: usize,
    min_indent: usize,
) -> DirectiveBody<'a> {
    let mut body_lines = Vec::new();
    let mut current = start_index;
    while current < lines.len() {
        let next_line = lines[current].trim_end();
        if next_line.trim().is_empty() || indent_width(next_line) > min_indent {
            body_lines.push(next_line);
        } else {
            break;
        }
        current += 1;
    }

    let consumed = current - start_index;

    // Remove trailing empty lines
    while body_lines.last().is_some_and(|l| l.trim().is_empty()) {
        body_lines.pop();
    }

    let mut start = 0;
    while start < body_lines.len() && body_lines[start].trim().is_empty() {
        start += 1;
    }

    DirectiveBody {
        consumed,
        lines: body_lines[start..].to_vec(),
        first_line_offset: start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_collect_directive_body_collects_indented_lines() {
        // Given
        let lines = vec![".. note::", "   body1", "   body2"];
        // When
        let body_result = collect_directive_body(&lines, 1, 0);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then
        assert_eq!(consumed, 2);
        assert_eq!(body, vec!["   body1", "   body2"]);
    }

    #[test]
    fn test_collect_directive_body_stops_at_unindented_line() {
        // Given
        let lines = vec![".. note::", "   body1", "unindented", "   body2"];
        // When
        let body_result = collect_directive_body(&lines, 1, 0);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then
        assert_eq!(consumed, 1);
        assert_eq!(body, vec!["   body1"]);
    }

    #[test]
    fn test_collect_directive_body_strips_leading_and_trailing_blank_lines() {
        // Given
        let lines = vec![".. note::", "  ", "   body1", "  ", "   body2", "   ", ""];
        // When
        let body_result = collect_directive_body(&lines, 1, 0);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then
        assert_eq!(consumed, 6);
        assert_eq!(body, vec!["   body1", "", "   body2"]);
    }

    #[test]
    fn test_collect_directive_body_returns_empty_when_no_body() {
        // Given
        let lines = vec![".. note::", "unindented"];
        // When
        let body_result = collect_directive_body(&lines, 1, 0);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then
        assert_eq!(consumed, 0);
        assert!(body.is_empty());
    }

    #[test]
    fn test_collect_directive_body_returns_correct_consumed_count() {
        // Given
        let lines = vec![".. note::", "   body", "  "];
        // When
        let body_result = collect_directive_body(&lines, 1, 0);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then
        assert_eq!(consumed, 2);
        assert_eq!(body, vec!["   body"]);
    }

    #[test]
    fn test_collect_directive_body_stops_at_sibling_indented_at_same_level_as_directive() {
        // Given — a bodyless directive nested at 3-space indent (e.g. inside
        // a glossary entry), immediately followed by a sibling paragraph at
        // the SAME 3-space indent, not a deeper one. Real Sphinx docs do
        // this constantly (CPython's glossary.rst: `.. index:: pair: magic;
        // method` followed by a plain paragraph at the same indent).
        let lines = vec![
            "   .. index:: pair: magic; method",
            "",
            "   An informal synonym for something.",
        ];
        // When — min_indent is the directive's own 3-space indentation
        let body_result = collect_directive_body(&lines, 1, 3);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then — the body is empty and only the blank line is consumed;
        // critically, the sibling paragraph itself is NOT swallowed, so the
        // caller will parse it as its own paragraph node afterwards.
        assert_eq!(consumed, 1);
        assert!(body.is_empty());
    }

    #[test]
    fn test_collect_directive_body_includes_lines_indented_deeper_than_directive() {
        // Given — true nested body content, indented deeper than the
        // directive's own 3-space indent
        let lines = vec!["   .. note::", "", "      Actual body.", "   Sibling."];
        // When
        let body_result = collect_directive_body(&lines, 1, 3);
        let (consumed, body) = (body_result.consumed, body_result.lines);
        // Then — only the deeper-indented line is included
        assert_eq!(consumed, 2);
        assert_eq!(body, vec!["      Actual body."]);
    }
}
