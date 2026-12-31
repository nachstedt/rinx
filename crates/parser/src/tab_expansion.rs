//! Replacing each tab of a text with spaces up to the next tab stop, and
//! remembering where the tabs stood so a column of the expanded text can be
//! told back in the file's own characters.
//!
//! docutils expands the tabs of every text it parses before it reads a line of
//! it: a document's to stops of eight columns, an `.. include::`d fragment's to
//! its `:tab-width:`, eight unless written. The parser therefore measures every
//! column in the expanded line, and [`TabColumns`] is what
//! [`ParseCtx::position`](crate::context::ParseCtx::position) consults to
//! report it where the author wrote it.
//!
//! `rst_prolog` and `rst_epilog` keep their tabs, since Sphinx only splits
//! them into lines, and so does a file a directive reads as data. A
//! `.. literalinclude::` expands tabs only for a written `:tab-width:` and
//! keeps only the text, since nothing inside a code block is positioned.

use std::borrow::Cow;
use std::collections::BTreeMap;

/// How many columns apart the tab stops of a text are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TabWidth(u32);

impl TabWidth {
    /// docutils' `tab_width` setting, which Sphinx leaves at its default.
    pub(crate) const DEFAULT: Self = Self(8);

    /// The width a `:tab-width:` of `written` means where the reference passes
    /// it to Python's `str.expandtabs`: zero or less has no tab stops, so each
    /// tab is dropped.
    pub(crate) fn from_option(written: i32) -> Self {
        Self(u32::try_from(written).unwrap_or(0))
    }

    /// How many spaces a tab at the 0-based `column` becomes.
    fn spaces_at(self, column: u32) -> u32 {
        match self.0 {
            0 => 0,
            width => width - column % width,
        }
    }
}

/// A text with its tabs expanded, and where those tabs stood.
#[derive(Debug)]
pub(crate) struct TabExpansion<'t> {
    /// The text, each tab replaced by spaces up to the next tab stop.
    /// Borrowed when it holds no tab, which is almost always.
    pub(crate) text: Cow<'t, str>,
    /// Where each expanded tab stood, by line.
    pub(crate) columns: TabColumns,
}

impl<'t> TabExpansion<'t> {
    /// `text` with its tabs as they are.
    pub(crate) fn unchanged(text: &'t str) -> Self {
        Self {
            text: Cow::Borrowed(text),
            columns: TabColumns::default(),
        }
    }

    /// The same expansion, telling places in the file the text was taken from,
    /// where `lines_above` lines stand above it and `characters_before`
    /// characters before it on its first line.
    pub(crate) fn moved_to(self, lines_above: usize, characters_before: usize) -> Self {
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
                first_line: lines_above.saturating_add(1),
                characters_before: u32::try_from(characters_before).unwrap_or(u32::MAX),
            },
        }
    }
}

/// The span of expanded columns one tab became, 0-based and end-exclusive —
/// empty for a tab that was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpandedTab {
    start: u32,
    end: u32,
    /// How many columns the tabs before it on its line became.
    padding_before: u32,
}

/// Where the tabs of an expanded text stood, keyed by 1-based line — of the
/// text, or of the file it was selected from after [`TabExpansion::moved_to`].
///
/// Built only by [`expand_tabs`], so its spans always agree with the text it
/// expanded. A line with no tab has no entry and maps every column to itself,
/// but for what stands before the text on its first line.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct TabColumns {
    lines: BTreeMap<u32, Vec<ExpandedTab>>,
    /// The line the text starts on.
    first_line: u32,
    /// The characters of the file's `first_line` before the text.
    characters_before: u32,
}

impl TabColumns {
    /// The 1-based column, in the file's own characters, of the 1-based
    /// `column` of the expanded `line`.
    ///
    /// A column inside a tab's padding is the tab itself, since that is the
    /// character the author wrote there.
    pub(crate) fn file_column(&self, line: u32, column: u32) -> u32 {
        let before = if line == self.first_line {
            self.characters_before
        } else {
            0
        };
        self.text_column(line, column).saturating_add(before)
    }

    /// [`Self::file_column`], counted from where the text starts on its line.
    fn text_column(&self, line: u32, column: u32) -> u32 {
        let Some(tabs) = self.lines.get(&line) else {
            return column;
        };
        let expanded = column.saturating_sub(1);
        // The characters of the file before the column: the tabs passed, and
        // what is left of the expanded text without their padding. Searched by
        // halves, for a long line of many tabs asks once per construct.
        let passed = tabs.partition_point(|tab| tab.end <= expanded);
        let (up_to, padding) = match (tabs.get(passed), tabs.last()) {
            // At or before this tab: inside its padding means the tab.
            (Some(next), _) => (expanded.min(next.start), next.padding_before),
            (None, Some(last)) => (expanded, last.padding_before + last.end - last.start),
            (None, None) => (expanded, 0),
        };
        up_to - padding + u32::try_from(passed).unwrap_or(u32::MAX) + 1
    }

    /// `text`, which starts at the 1-based `column` of the expanded `line`,
    /// with the padding of each tab standing in it written as that tab again:
    /// a part up to and with each tab, and the rest, each with how many columns
    /// of the expanded text are before it.
    ///
    /// What is left of a tab the text starts inside of stays spaces: the tab
    /// itself is part of what was stripped before it.
    pub(crate) fn parts_with_tabs(
        &self,
        line: u32,
        column: u32,
        text: &str,
    ) -> Vec<(usize, String)> {
        let Some(tabs) = self.lines.get(&line) else {
            return vec![(0, text.to_string())];
        };
        let start = column.saturating_sub(1);
        let first = tabs.partition_point(|tab| tab.start < start);
        let mut tabs = tabs[first..].iter().peekable();
        let mut parts = Vec::new();
        let mut part = (0, String::new());
        let mut skip_to = start;
        for (at, character) in (start..).zip(text.chars()) {
            if let Some(tab) = tabs.next_if(|tab| tab.start == at) {
                part.1.push('\t');
                skip_to = tab.end;
                let behind = usize::try_from(skip_to - start).unwrap_or(usize::MAX);
                parts.push(std::mem::replace(&mut part, (behind, String::new())));
            }
            if at >= skip_to {
                part.1.push(character);
            }
        }
        parts.push(part);
        parts
    }
}

/// Replaces each tab with enough spaces to reach the next multiple of `width`,
/// as Python's `str.expandtabs` does, recording where each tab stood.
pub(crate) fn expand_tabs(text: &str, width: TabWidth) -> TabExpansion<'_> {
    if !text.contains('\t') {
        return TabExpansion::unchanged(text);
    }
    let mut columns = TabColumns::default();
    let mut out = String::with_capacity(text.len());
    for (line, content) in (1..).zip(text.lines()) {
        let mut column = 0;
        let mut padding_before = 0;
        for character in content.chars() {
            if character == '\t' {
                let spaces = width.spaces_at(column);
                out.extend(std::iter::repeat_n(' ', spaces as usize));
                columns.lines.entry(line).or_default().push(ExpandedTab {
                    start: column,
                    end: column + spaces,
                    padding_before,
                });
                padding_before += spaces;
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
    TabExpansion {
        text: Cow::Owned(out),
        columns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unchanged_keeps_tabs_and_columns() {
        // Given / When
        let expansion = TabExpansion::unchanged("a\tb");

        // Then
        assert_eq!(expansion.text, "a\tb");
        assert_eq!(expansion.columns, TabColumns::default());
    }

    #[test]
    fn test_expand_tabs_pads_to_the_next_tab_stop() {
        // Given / When — not a fixed number of spaces, but to the next stop
        let expanded = expand_tabs("a\tb", TabWidth(4));

        // Then
        assert_eq!(expanded.text, "a   b");
    }

    #[test]
    fn test_expand_tabs_restarts_the_column_count_each_line() {
        // Given / When
        let expanded = expand_tabs("ab\tc\nabc\td", TabWidth(4));

        // Then
        assert_eq!(expanded.text, "ab  c\nabc d");
    }

    #[test]
    fn test_expand_tabs_without_stops_drops_each_tab() {
        // Given / When — as Python's `"a\tb".expandtabs(0)`
        let expanded = expand_tabs("a\tb\tc", TabWidth::from_option(0));

        // Then — and "b" and "c" are still the file's third and fifth
        // characters
        assert_eq!(expanded.text, "abc");
        assert_eq!(expanded.columns.file_column(1, 1), 1);
        assert_eq!(expanded.columns.file_column(1, 2), 3);
        assert_eq!(expanded.columns.file_column(1, 3), 5);
    }

    #[test]
    fn test_expand_tabs_borrows_a_text_without_tabs() {
        // Given / When
        let expanded = expand_tabs("one\ntwo\n", TabWidth::DEFAULT);

        // Then — and no column moves
        assert!(matches!(expanded.text, Cow::Borrowed("one\ntwo\n")));
        assert_eq!(expanded.columns, TabColumns::default());
    }

    #[test]
    fn test_from_option_reads_a_negative_width_as_no_stops() {
        // Given / When / Then
        assert_eq!(TabWidth::from_option(-1), TabWidth(0));
        assert_eq!(TabWidth::from_option(4), TabWidth(4));
    }

    #[test]
    fn test_spaces_at_reaches_the_next_stop() {
        // Given / When / Then
        assert_eq!(TabWidth(4).spaces_at(0), 4);
        assert_eq!(TabWidth(4).spaces_at(3), 1);
        assert_eq!(TabWidth(4).spaces_at(4), 4);
        assert_eq!(TabWidth(0).spaces_at(3), 0);
    }

    #[test]
    fn test_file_column_finds_each_of_several_tabs_and_what_follows() {
        // Given tabs at the columns 2, 6 and 9 of the expanded "a   b       c"
        let columns = expand_tabs("a\tb\t\tc", TabWidth(4)).columns;

        // When — every column, up to the end of the line
        let written: Vec<u32> = (1..=14)
            .map(|column| columns.file_column(1, column))
            .collect();

        // Then
        assert_eq!(written, [1, 2, 2, 2, 3, 4, 4, 4, 5, 5, 5, 5, 6, 7]);
    }

    #[test]
    fn test_file_column_is_found_as_fast_behind_many_tabs() {
        // Given — a line with tabs, and one with 64 times as many
        let lines =
            [100, 6400].map(|tabs| expand_tabs(&"\t".repeat(tabs), TabWidth::DEFAULT).columns);
        let mut shortest = [std::time::Duration::MAX; 2];

        // When — many lookups at the end of each, in turn, so that a load on the
        // machine meets both. There are more rounds while a load may be to blame.
        for round in 0..50 {
            if round >= 3 && shortest[1] < shortest[0] * 16 {
                break;
            }
            for (line, shortest) in lines.iter().zip(&mut shortest) {
                let start = std::time::Instant::now();
                for _ in 0..500 {
                    std::hint::black_box(line.file_column(1, u32::MAX));
                }
                *shortest = start.elapsed().min(*shortest);
            }
        }

        // Then — searching by halves takes about twice as long, and going through
        // all of them 64 times
        let [few, many] = shortest;
        assert!(many < few * 16, "{few:?} and {many:?}");
    }

    #[test]
    fn test_parts_with_tabs_writes_each_padding_as_its_tab() {
        // Given
        let columns = expand_tabs("  a\t\tb c\n", TabWidth::DEFAULT).columns;

        // When — the line without its indentation
        let written = columns.parts_with_tabs(1, 3, "a             b c");

        // Then
        assert_eq!(
            written,
            [(0, "a\t"), (6, "\t"), (14, "b c")].map(|(at, part)| (at, part.to_string()))
        );
    }

    #[test]
    fn test_parts_with_tabs_keeps_what_is_left_of_a_tab_begun_before_the_text() {
        // Given a tab whose first three columns were stripped as indentation
        let columns = expand_tabs("\ta\tb\n", TabWidth::DEFAULT).columns;

        // When / Then
        let parts = columns.parts_with_tabs(1, 4, "     a       b");
        assert_eq!(
            parts,
            [(0, "     a\t"), (13, "b")].map(|(at, part)| (at, part.to_string()))
        );
    }

    #[test]
    fn test_parts_with_tabs_leaves_a_line_without_tabs_as_it_is() {
        // Given
        let columns = expand_tabs("\ta\nb   c\n", TabWidth::DEFAULT).columns;

        // When / Then
        assert_eq!(
            columns.parts_with_tabs(2, 1, "b   c"),
            [(0, "b   c".to_string())]
        );
    }

    #[test]
    fn test_expand_tabs_keeps_a_trailing_newline() {
        // Given / When
        let expanded = expand_tabs("a\tb\n", TabWidth(4));

        // Then
        assert_eq!(expanded.text, "a   b\n");
    }

    #[test]
    fn test_expand_tabs_does_not_add_a_trailing_newline() {
        // Given / When
        let expanded = expand_tabs("a\tb", TabWidth(4));

        // Then
        assert!(!expanded.text.ends_with('\n'));
    }

    #[test]
    fn test_moved_to_keys_the_tabs_by_the_files_lines() {
        // Given a text taken from below two lines of its file
        let expansion = expand_tabs("\tx", TabWidth(8)).moved_to(2, 0);

        // When / Then — its first line is the file's third, and only that one
        // holds a tab
        assert_eq!(expansion.text, "        x");
        assert_eq!(expansion.columns.file_column(3, 9), 2);
        assert_eq!(expansion.columns.file_column(1, 9), 9);
    }

    #[test]
    fn test_moved_to_counts_the_characters_before_the_first_line_only() {
        // Given a text taken from behind four characters of its file's line 3
        let columns = expand_tabs("a\tb\nc", TabWidth(8)).moved_to(2, 4).columns;

        // When / Then
        assert_eq!(columns.file_column(3, 1), 5);
        assert_eq!(columns.file_column(3, 9), 7);
        assert_eq!(columns.file_column(4, 1), 1);
    }

    #[test]
    fn test_file_column_after_a_tab_is_the_files_column() {
        // Given "\tx" expanded to eight spaces and "x"
        let columns = expand_tabs("\tx", TabWidth(8)).columns;

        // When / Then — expanded column 9 is the file's second character
        assert_eq!(columns.file_column(1, 9), 2);
    }

    #[test]
    fn test_file_column_inside_a_tabs_padding_is_the_tab() {
        // Given
        let columns = expand_tabs("a\tb", TabWidth(4)).columns;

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
        let columns = expand_tabs("ab\tc", TabWidth(4)).columns;

        // When / Then
        assert_eq!(columns.file_column(1, 1), 1);
    }

    #[test]
    fn test_file_column_after_two_tabs_subtracts_both_paddings() {
        // Given "\t\tx": two tabs, eight expanded columns
        let columns = expand_tabs("\t\tx", TabWidth(4)).columns;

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
        let columns = expand_tabs("\tx\nplain\n", TabWidth(8)).columns;

        // When / Then
        assert_eq!(columns.file_column(2, 4), 4);
    }
}
