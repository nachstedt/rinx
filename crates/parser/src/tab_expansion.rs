//! docutils' `:tab-width:`: replacing each tab with spaces, and remembering
//! where the tabs stood so a column of the expanded text can be told back in
//! the file's own characters.
//!
//! `.. include::` parses the expanded text, so every column its parser
//! measures is one of the expanded line; [`TabColumns`] is what
//! [`ParseCtx::position`](crate::context::ParseCtx::position) consults to
//! report it where the author wrote it. `.. literalinclude::` keeps only the
//! text, since nothing inside a code block is positioned.

use std::collections::BTreeMap;

/// A text with its tabs expanded, and where those tabs stood.
pub(crate) struct TabExpansion {
    /// The text, each tab replaced by spaces up to the next tab stop.
    pub(crate) text: String,
    /// Where each expanded tab stood, by line.
    pub(crate) columns: TabColumns,
}

impl TabExpansion {
    /// `text` with its tabs left alone, so no column moves.
    pub(crate) fn unchanged(text: String) -> Self {
        Self {
            text,
            columns: TabColumns::default(),
        }
    }

    /// The same expansion, its tabs keyed by the lines of the file the text was
    /// taken from, where `lines_above` lines stand above it.
    pub(crate) fn moved_down(self, lines_above: usize) -> Self {
        let lines_above = u32::try_from(lines_above).unwrap_or(u32::MAX);
        Self {
            text: self.text,
            columns: TabColumns {
                lines: self
                    .columns
                    .lines
                    .into_iter()
                    .map(|(line, tabs)| (line.saturating_add(lines_above), tabs))
                    .collect(),
            },
        }
    }
}

/// The span of expanded columns one tab became, 0-based and end-exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpandedTab {
    start: u32,
    end: u32,
}

/// Where the tabs of an expanded text stood, keyed by 1-based line — of the
/// text, or of the file it was selected from after [`TabExpansion::moved_down`].
///
/// Built only by [`expand_tabs`], so its spans always agree with the text it
/// expanded. A line with no tab has no entry and maps every column to itself.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct TabColumns {
    lines: BTreeMap<u32, Vec<ExpandedTab>>,
}

impl TabColumns {
    /// The 1-based column, in the file's own characters, of the 1-based
    /// `column` of the expanded `line`.
    ///
    /// A column inside a tab's padding is the tab itself, since that is the
    /// character the author wrote there.
    pub(crate) fn file_column(&self, line: u32, column: u32) -> u32 {
        let Some(tabs) = self.lines.get(&line) else {
            return column;
        };
        let expanded = column.saturating_sub(1);
        let mut widened_by = 0;
        for tab in tabs {
            if expanded < tab.end {
                // At or before this tab: inside its padding means the tab.
                return expanded.min(tab.start) - widened_by + 1;
            }
            widened_by += tab.end - tab.start - 1;
        }
        expanded - widened_by + 1
    }
}

/// Replaces each tab with enough spaces to reach the next multiple of `width`,
/// recording where each tab stood.
///
/// docutils' `:tab-width:`. A negative width means "leave tabs alone", which is
/// how docutils spells the opt-out, so it is a signed value rather than a
/// `usize` that would have to invent a sentinel.
pub(crate) fn expand_tabs(text: &str, width: i32) -> TabExpansion {
    // A non-positive width is docutils' "leave tabs alone", so the conversion
    // below cannot fail — but it is written fallibly rather than cast, since a
    // silent wrap here would pad every line to four billion columns.
    let Ok(width) = u32::try_from(width) else {
        return TabExpansion::unchanged(text.to_string());
    };
    if width == 0 {
        return TabExpansion::unchanged(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut columns = TabColumns::default();
    for (line, content) in (1..).zip(text.lines()) {
        let mut column = 0;
        for character in content.chars() {
            if character == '\t' {
                let spaces = width - (column % width);
                out.extend(std::iter::repeat_n(' ', spaces as usize));
                columns.lines.entry(line).or_default().push(ExpandedTab {
                    start: column,
                    end: column + spaces,
                });
                column += spaces;
            } else {
                out.push(character);
                column += 1;
            }
        }
        out.push('\n');
    }
    // `lines()` dropped the final newline; restore only what was there.
    if !text.ends_with('\n') {
        out.pop();
    }
    TabExpansion { text: out, columns }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_tabs_pads_to_the_next_tab_stop() {
        // Given / When — not a fixed number of spaces, but to the next stop
        let expanded = expand_tabs("a\tb", 4);

        // Then
        assert_eq!(expanded.text, "a   b");
    }

    #[test]
    fn test_expand_tabs_restarts_the_column_count_each_line() {
        // Given / When
        let expanded = expand_tabs("ab\tc\nabc\td", 4);

        // Then
        assert_eq!(expanded.text, "ab  c\nabc d");
    }

    #[test]
    fn test_expand_tabs_of_a_negative_width_leaves_tabs_alone() {
        // Given — docutils' opt-out spelling
        let expanded = expand_tabs("a\tb", -1);

        // Then — and no column moves
        assert_eq!(expanded.text, "a\tb");
        assert_eq!(expanded.columns, TabColumns::default());
    }

    #[test]
    fn test_expand_tabs_of_a_zero_width_leaves_tabs_alone() {
        // Given / When
        let expanded = expand_tabs("a\tb", 0);

        // Then
        assert_eq!(expanded.text, "a\tb");
        assert_eq!(expanded.columns, TabColumns::default());
    }

    #[test]
    fn test_expand_tabs_keeps_a_trailing_newline() {
        // Given / When
        let expanded = expand_tabs("a\tb\n", 4);

        // Then
        assert_eq!(expanded.text, "a   b\n");
    }

    #[test]
    fn test_expand_tabs_does_not_add_a_trailing_newline() {
        // Given / When
        let expanded = expand_tabs("a\tb", 4);

        // Then
        assert!(!expanded.text.ends_with('\n'));
    }

    #[test]
    fn test_unchanged_keeps_the_tabs_and_moves_no_column() {
        // Given / When
        let expansion = TabExpansion::unchanged("a\tb".to_string());

        // Then
        assert_eq!(expansion.text, "a\tb");
        assert_eq!(expansion.columns, TabColumns::default());
    }

    #[test]
    fn test_moved_down_keys_the_tabs_by_the_files_lines() {
        // Given a text taken from below two lines of its file
        let expansion = expand_tabs("\tx", 8).moved_down(2);

        // When / Then — its first line is the file's third, and only that one
        // holds a tab
        assert_eq!(expansion.text, "        x");
        assert_eq!(expansion.columns.file_column(3, 9), 2);
        assert_eq!(expansion.columns.file_column(1, 9), 9);
    }

    #[test]
    fn test_file_column_after_a_tab_is_the_files_column() {
        // Given "\tx" expanded to eight spaces and "x"
        let columns = expand_tabs("\tx", 8).columns;

        // When / Then — expanded column 9 is the file's second character
        assert_eq!(columns.file_column(1, 9), 2);
    }

    #[test]
    fn test_file_column_inside_a_tabs_padding_is_the_tab() {
        // Given
        let columns = expand_tabs("a\tb", 4).columns;

        // When / Then — every padding column is the tab, at file column 2
        assert_eq!(
            (2..=4)
                .map(|column| columns.file_column(1, column))
                .collect::<Vec<_>>(),
            vec![2, 2, 2]
        );
    }

    #[test]
    fn test_file_column_before_a_tab_is_unchanged() {
        // Given
        let columns = expand_tabs("ab\tc", 4).columns;

        // When / Then
        assert_eq!(columns.file_column(1, 1), 1);
    }

    #[test]
    fn test_file_column_after_two_tabs_subtracts_both_paddings() {
        // Given "\t\tx": two tabs, eight expanded columns
        let columns = expand_tabs("\t\tx", 4).columns;

        // When / Then — "x" at expanded 9 is the file's third character, and
        // the end of the line follows it
        assert_eq!(
            (columns.file_column(1, 9), columns.file_column(1, 10)),
            (3, 4)
        );
    }

    #[test]
    fn test_file_column_on_a_line_without_tabs_is_unchanged() {
        // Given a tab on line 1 only
        let columns = expand_tabs("\tx\nplain\n", 8).columns;

        // When / Then
        assert_eq!(columns.file_column(2, 4), 4);
    }
}
