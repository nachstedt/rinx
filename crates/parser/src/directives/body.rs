//! A directive's content, for an interpreter to parse as blocks or, flattened
//! to plain text, to read as data — `.. csv-table::`'s inline rows. A body kept
//! to be shown back as *source* goes through
//! `crate::indent::strip_common_indent` instead, which preserves the relative
//! indentation the flattening does not.

use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::section_levels::SectionLevels;
use rinx_ast::Node;

/// A directive's content, unindented, with the context positioned on its
/// first line.
pub(in crate::directives) struct DirectiveContent<'c> {
    /// One entry per source line, blank lines included, so that a line's index
    /// is its offset from the content's first line.
    pub(in crate::directives) lines: Vec<String>,
    /// The context `lines[0]` is positioned by.
    pub(in crate::directives) ctx: ParseCtx<'c>,
}

impl DirectiveContent<'_> {
    /// Parses the content as body elements, under its own context.
    pub(in crate::directives) fn parse(
        &self,
        section_levels: &mut SectionLevels,
        diagnostics: &mut Diagnostics,
    ) -> Vec<Node> {
        let lines: Vec<&str> = self.lines.iter().map(String::as_str).collect();
        parse_blocks(&lines, section_levels, diagnostics, &self.ctx)
    }
}

/// Flattens a directive body back to plain text, one line per source line
/// with each line's own leading whitespace dropped.
pub(super) fn join_body_lines(body_lines: &[&str]) -> String {
    let mut body = String::new();
    for l in body_lines {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(l.trim_start());
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_join_body_lines_with_empty_input() {
        // Given
        let input: &[&str] = &[];
        // When
        let result = join_body_lines(input);
        // Then
        assert_eq!(result, "");
    }

    #[test]
    fn test_join_body_lines_with_single_line() {
        // Given
        let input = vec!["   hello"];
        // When
        let result = join_body_lines(&input);
        // Then
        assert_eq!(result, "hello");
    }

    #[test]
    fn test_join_body_lines_with_multiple_lines() {
        // Given
        let input = vec!["   line1", "  line2", "line3"];
        // When
        let result = join_body_lines(&input);
        // Then
        assert_eq!(result, "line1\nline2\nline3");
    }
}
