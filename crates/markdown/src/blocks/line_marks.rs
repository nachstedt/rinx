//! Where the content of each line starts, seen from the block being read.

use crate::characters::{is_space, tab_width};

/// One line as the block being read sees it.
///
/// Offsets are bytes of the source. Indentation is counted in columns, with
/// tabs reaching to the next multiple of 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LineMarks {
    /// Where the line starts: after the `>` of the quotes around the block
    /// (`bMarks`).
    pub(super) begin: usize,
    /// Where it ends, before its line ending (`eMarks`).
    pub(super) end: usize,
    /// Its first character that is neither indentation nor the marker of a
    /// list item around the block (`bMarks + tShift`).
    pub(super) content: usize,
    /// The columns up to `content` (`sCount`). `None` for a line without `>`
    /// below a quote, which can only continue a paragraph in there; it counts
    /// as less indented than any other line. markdown-it writes -1.
    pub(super) indent: Option<usize>,
    /// The column of `begin` that tabs are counted from (`bsCount`).
    pub(super) base: usize,
}

impl LineMarks {
    /// The line of `source` from `begin` to `end`, outside any block.
    pub(super) fn new(source: &str, begin: usize, end: usize) -> Self {
        let (content, indent) = skip_indentation(source, begin, end, 0, 0);
        Self {
            begin,
            end,
            content,
            indent: Some(indent),
            base: 0,
        }
    }

    /// Whether nothing but indentation is on the line.
    pub(super) const fn is_blank(&self) -> bool {
        self.content >= self.end
    }

    /// The line as the content of a quote sees it, given that its content is
    /// a `>`. One space after that belongs to the marker.
    pub(super) fn inside_quote(&self, source: &str) -> Self {
        let after_marker = self.indent.unwrap_or(0) + 1;
        let mut begin = self.content + 1;
        let mut first_column = after_marker;
        let next = source.as_bytes().get(begin);
        // A tab of one column is taken whole. A wider one stays, and counts
        // as if the space had been taken out of it.
        let tab_stays = next == Some(&b'\t') && (self.base + after_marker) % 4 != 3;
        let has_space = next.copied().is_some_and(is_space);
        if has_space && !tab_stays {
            begin += 1;
            first_column += 1;
        }
        let base = self.base + usize::from(tab_stays);
        let (content, column) = skip_indentation(source, begin, self.end, first_column, base);
        Self {
            begin,
            end: self.end,
            content,
            indent: Some(column - first_column),
            base: after_marker + usize::from(has_space),
        }
    }
}

/// Skips the spaces and tabs between bytes `from` and `end` of `source`, the
/// first standing at `column`. Gives the byte and the column after them; a tab
/// stop is counted from `base` columns further left.
pub(super) fn skip_indentation(
    source: &str,
    from: usize,
    end: usize,
    column: usize,
    base: usize,
) -> (usize, usize) {
    let mut at = from;
    let mut column = column;
    for &byte in &source.as_bytes()[from..end] {
        match byte {
            b' ' => column += 1,
            b'\t' => column += tab_width(column + base),
            _ => break,
        }
        at += 1;
    }
    (at, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(source: &str) -> LineMarks {
        LineMarks::new(source, 0, source.len())
    }

    #[test]
    fn test_new_counts_tabs_to_the_next_stop() {
        // Given / When
        let marks = line(" \t x");

        // Then
        assert_eq!((marks.content, marks.indent), (3, Some(5)));
        assert!(!marks.is_blank());
    }

    #[test]
    fn test_is_blank_for_indentation_alone() {
        // Given / When / Then
        assert!(line(" \t").is_blank());
        assert!(line("").is_blank());
    }

    #[test]
    fn test_a_lazy_line_is_less_indented_than_any_other() {
        // Given
        let lazy = LineMarks {
            indent: None,
            ..line("x")
        };

        // When / Then
        assert!(lazy.indent < line("x").indent);
    }

    #[test]
    fn test_inside_quote_takes_one_space() {
        // Given
        let source = " >   x";

        // When
        let inside = line(source).inside_quote(source);

        // Then
        assert_eq!((inside.begin, inside.content), (3, 5));
        assert_eq!((inside.indent, inside.base), (Some(2), 3));
    }

    #[test]
    fn test_inside_quote_without_a_space_or_content() {
        // Given / When
        let text = line(">x").inside_quote(">x");
        let nothing = line(">").inside_quote(">");

        // Then
        assert_eq!((text.begin, text.indent, text.base), (1, Some(0), 1));
        assert!(nothing.is_blank());
    }

    #[test]
    fn test_inside_quote_takes_one_column_of_a_tab() {
        // Given — the tab after `>` is three columns wide, then one
        let wide = ">\tx";
        let narrow = "  >\tx";

        // When
        let wide_inside = line(wide).inside_quote(wide);
        let narrow_inside = line(narrow).inside_quote(narrow);

        // Then
        assert_eq!((wide_inside.begin, wide_inside.indent), (1, Some(2)));
        assert_eq!((narrow_inside.begin, narrow_inside.indent), (4, Some(0)));
    }

    #[test]
    fn test_skip_indentation_counts_from_the_base() {
        // Given
        let source = "\t x";

        // When / Then
        assert_eq!(skip_indentation(source, 0, 3, 0, 0), (2, 5));
        assert_eq!(skip_indentation(source, 0, 3, 0, 2), (2, 3));
        assert_eq!(skip_indentation(source, 0, 1, 0, 0), (1, 4));
    }
}
