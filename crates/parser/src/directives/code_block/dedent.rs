//! `:dedent:` — how much leading whitespace comes off every line of a block.
//!
//! A source transform rather than a presentation option, which is why it is
//! applied here and never stored: the AST holds exactly what the reader will
//! see. Shared with `.. literalinclude::`, whose `:dedent:` means the same
//! thing over text read from a file.

use crate::context::ParseCtx;
use crate::directives::body::DirectiveContent;
use crate::directives::option_value::OptionValueType;
use crate::directives::options::OptionLine;
use crate::directives::spec::OptionValue;
use crate::indent::{indent_width, strip_common_indent, strip_indent};

/// What a `:dedent:` asked for.
///
/// A separate type rather than an `Option<usize>` because "dedent fully" and
/// "dedent by zero columns" are different instructions that an `Option` would
/// have to spell the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) enum Dedent {
    /// `:dedent:` with no value — strip whatever indent the lines share.
    Full,
    /// `:dedent: N` — remove exactly `N` columns from every line.
    Columns(usize),
}

/// A `:dedent:`: with no value, all shared indentation; with a number,
/// exactly that many columns.
impl OptionValueType for Dedent {
    const VALUE: OptionValue<'static> = OptionValue::Integer;

    fn read(line: &OptionLine, _ctx: &ParseCtx<'_>) -> Result<Self, String> {
        let trimmed = line.value.trim();
        if trimmed.is_empty() {
            return Ok(Dedent::Full);
        }
        trimmed
            .parse::<usize>()
            .map(Dedent::Columns)
            .map_err(|_| format!("needs a non-negative integer, found '{}'", line.value))
    }
}

/// Applies `:dedent:` to the already-unindented `content`.
///
/// With no option it is what every literal block shows. `Columns(n)` removes exactly `n` columns,
/// leaving a shorter line untouched rather than erroring — docutils' own
/// behaviour, and the only choice that keeps a blank line blank.
pub(in crate::directives) fn apply_dedent(
    content: &DirectiveContent<'_>,
    dedent: Option<Dedent>,
) -> String {
    let lines: Vec<&str> = content.lines.iter().map(String::as_str).collect();
    match dedent {
        None => content.literal_text(),
        Some(Dedent::Full) => strip_common_indent(&lines),
        Some(Dedent::Columns(columns)) => {
            trim_blank_edges(&strip_columns(&lines, columns)).join("\n")
        }
    }
}

/// Applies `:dedent:` to `text`, the lines a `.. literalinclude::` selected.
///
/// Unlike a block's body, they carry no indentation of the document's, so
/// without the option they keep theirs; and a blank line at either edge is one
/// that was selected, which `:lineno-match:` and `:emphasize-lines:` count.
pub(super) fn dedent_selected_lines(text: String, dedent: Option<Dedent>) -> String {
    let Some(dedent) = dedent else {
        return text;
    };
    let lines: Vec<&str> = text.split('\n').collect();
    match dedent {
        Dedent::Full => strip_common_indent(&lines),
        Dedent::Columns(columns) => strip_columns(&lines, columns).join("\n"),
    }
}

/// The lines without up to `columns` characters of their leading whitespace.
fn strip_columns<'t>(lines: &[&'t str], columns: usize) -> Vec<&'t str> {
    lines
        .iter()
        .map(|line| strip_indent(line, indent_width(line).min(columns)))
        .collect()
}

/// `lines` without the blank ones at either edge.
fn trim_blank_edges<'a, 't>(lines: &'a [&'t str]) -> &'a [&'t str] {
    let is_written = |line: &&str| !line.trim().is_empty();
    match (
        lines.iter().position(is_written),
        lines.iter().rposition(is_written),
    ) {
        (Some(first), Some(last)) => &lines[first..=last],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{codes, parse};
    use super::*;
    use rinx_ast::DiagnosticCode;

    /// `body` as the content of a directive.
    fn content_of(body: &[&str]) -> DirectiveContent<'static> {
        DirectiveContent {
            lines: body.iter().map(ToString::to_string).collect(),
            ctx: ParseCtx::default(),
        }
    }

    #[test]
    fn test_trim_blank_edges_keeps_blank_lines_between() {
        // Given / When / Then
        assert_eq!(trim_blank_edges(&["", "a", " ", "b", ""]), ["a", " ", "b"]);
        assert!(trim_blank_edges(&["", " "]).is_empty());
    }

    #[test]
    fn test_parse_code_block_dedents_by_an_explicit_column_count() {
        // Given — a body whose author wants two columns removed
        let body = ["   :dedent: 2", "", "     x = 1", "       y = 2"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then — relative indentation survives, two columns lighter
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(block.content, "x = 1\n  y = 2");
    }

    #[test]
    fn test_parse_code_block_dedent_without_a_value_strips_all_shared_indent() {
        // Given
        let body = ["   :dedent:", "", "     x = 1", "       y = 2"];

        // When
        let (block, _) = parse("python", &body);

        // Then
        assert_eq!(block.content, "x = 1\n  y = 2");
    }

    #[test]
    fn test_apply_dedent_leaves_a_shorter_line_alone() {
        // Given — a line with less indent than the dedent asks to remove.
        // Tested against `apply_dedent` directly rather than through a
        // document: a directive body line indented less than its own option
        // lines would have ended the directive, so this shape only reaches
        // here from an explicit `:dedent:` wider than some line's indent.
        let body = ["    x = 1", "  y = 2"];

        // When
        let content = apply_dedent(&content_of(&body), Some(Dedent::Columns(4)));

        // Then — it loses its indent, and no content is cut off with it
        assert_eq!(content, "x = 1\ny = 2");
    }

    #[test]
    fn test_apply_dedent_keeps_a_blank_line_blank() {
        // Given — a blank line has no indent to remove
        let body = ["    x = 1", "", "    y = 2"];

        // When
        let content = apply_dedent(&content_of(&body), Some(Dedent::Columns(4)));

        // Then
        assert_eq!(content, "x = 1\n\ny = 2");
    }

    #[test]
    fn test_parse_code_block_reports_a_non_numeric_dedent() {
        // Given
        let body = ["   :dedent: lots", "", "   x = 1"];

        // When
        let (_, diagnostics) = parse("python", &body);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CodeBlockInvalidInteger]
        );
    }

    #[test]
    fn test_apply_dedent_returns_an_empty_string_for_a_blank_body() {
        // Given — a directive with nothing but blank lines under it
        let body = ["   ", "   "];

        // When
        let content = apply_dedent(&content_of(&body), Some(Dedent::Columns(2)));

        // Then
        assert_eq!(content, "");
    }

    #[test]
    fn test_dedent_selected_lines_keeps_them_as_they_are_without_the_option() {
        // Given
        let text = "\n    a\n\n".to_string();

        // When / Then
        assert_eq!(dedent_selected_lines(text.clone(), None), text);
    }

    #[test]
    fn test_dedent_selected_lines_keeps_blank_edges() {
        // Given
        let text = "\n    a\n      b\n\n";

        // When / Then
        for (dedent, expected) in [
            (Dedent::Full, "\na\n  b\n\n"),
            (Dedent::Columns(2), "\n  a\n    b\n\n"),
            (Dedent::Columns(0), text),
        ] {
            assert_eq!(
                dedent_selected_lines(text.to_string(), Some(dedent)),
                expected
            );
        }
    }

    #[test]
    fn test_strip_columns_takes_whitespace_only() {
        // Given / When / Then
        assert_eq!(strip_columns(&["   a", " b", ""], 2), vec![" a", "b", ""]);
    }

    #[test]
    fn test_trim_blank_edges_keeps_the_blank_lines_between() {
        // Given / When / Then
        assert_eq!(trim_blank_edges(&["", "a", " ", "b", " "]), ["a", " ", "b"]);
        assert!(trim_blank_edges(&["", " "]).is_empty());
    }
}
