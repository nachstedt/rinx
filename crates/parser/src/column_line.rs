//! A source line addressed by *display column*, which is how the borders of a
//! table are drawn: an East Asian wide character takes two columns and a
//! combining character none.

use unicode_normalization::char::canonical_combining_class;
use unicode_width::UnicodeWidthChar;

/// Stands in the second column of a wide character. Neither a space nor a
/// border character, so a column boundary drawn through the middle of a wide
/// character is noticed.
const SECOND_HALF: char = '\0';

/// One line of a table, whose columns are counted as docutils' table parsers
/// count them (`pad_double_width` and `strip_combining_chars`).
///
/// Deliberately not [`crate::width::column_width`], which is the smaller of
/// two plausible widths where docutils' differs from a terminal's. A border
/// must line up exactly, so a table that lines up for docutils has to here:
/// a character outside those two classes takes one column, even one with no
/// width of its own such as a joiner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ColumnLine {
    chars: Vec<char>,
    /// The character drawn in each column.
    columns: Vec<char>,
    /// For each column, the index in `chars` at which text cut there starts:
    /// a combining character belongs to the column before it.
    starts: Vec<usize>,
}

impl ColumnLine {
    pub(crate) fn new(line: &str) -> Self {
        let chars: Vec<char> = line.chars().collect();
        let mut columns = Vec::with_capacity(chars.len());
        let mut starts = Vec::with_capacity(chars.len());
        for (index, &c) in chars.iter().enumerate() {
            if canonical_combining_class(c) == 0 {
                columns.push(c);
                starts.push(index);
            }
            if is_wide(c) {
                columns.push(SECOND_HALF);
                starts.push(index + 1);
            }
        }
        Self {
            chars,
            columns,
            starts,
        }
    }

    /// How many columns the line is wide.
    pub(crate) const fn width(&self) -> usize {
        self.columns.len()
    }

    /// How many characters the line is written with.
    pub(crate) const fn char_count(&self) -> usize {
        self.chars.len()
    }

    /// The character drawn in each column.
    pub(crate) fn columns(&self) -> &[char] {
        &self.columns
    }

    /// Whether nothing is drawn in the columns `[from, to)`. Those past the
    /// end of the line are blank.
    pub(crate) fn is_blank(&self, from: usize, to: usize) -> bool {
        let to = to.min(self.width());
        self.columns[from.min(to)..to]
            .iter()
            .all(|c| c.is_whitespace())
    }

    /// The text in the columns `[from, to)`, as far as the line reaches.
    pub(crate) fn text(&self, from: usize, to: usize) -> String {
        let to = self.char_index(to).min(self.chars.len());
        let from = self.char_index(from).min(to);
        self.chars[from..to].iter().collect()
    }

    /// The index of the character that starts at `column`, as if the line went
    /// on with spaces past its end.
    pub(crate) fn char_index(&self, column: usize) -> usize {
        self.starts
            .get(column)
            .copied()
            .unwrap_or_else(|| self.char_count() + (column - self.width()))
    }
}

/// Whether docutils pads `c` to two columns: its `East_Asian_Width` is `W` or
/// `F`.
///
/// The marks listed here combine and are wide at once. docutils drops the mark
/// but keeps its padding, so a decomposed `が` takes three columns; a table
/// drawn for docutils allows for that.
fn is_wide(c: char) -> bool {
    c.width() == Some(2)
        || matches!(
            c,
            '\u{302a}'..='\u{302f}' | '\u{3099}' | '\u{309a}' | '\u{16ff0}' | '\u{16ff1}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_wide_for_wide_full_width_and_kana_marks_only() {
        // Given / When / Then
        assert!(['漢', 'Ａ', '🚀', '\u{3099}'].into_iter().all(is_wide));
        assert!(!['a', 'é', 'ｱ', '…', '\u{301}'].into_iter().any(is_wide));
    }

    #[test]
    fn test_ascii_columns_are_characters() {
        // Given
        let line = ColumnLine::new("| a |");

        // When / Then
        assert_eq!(line.width(), 5);
        assert_eq!(line.columns(), ['|', ' ', 'a', ' ', '|']);
        assert_eq!(line.char_index(4), 4);
        assert_eq!(line.text(1, 4), " a ");
    }

    #[test]
    fn test_a_wide_character_takes_two_columns() {
        // Given
        let line = ColumnLine::new("|漢b|");

        // When / Then
        assert_eq!(line.width(), 5);
        assert_eq!(line.char_count(), 4);
        assert_eq!(line.columns(), ['|', '漢', SECOND_HALF, 'b', '|']);
        assert_eq!(line.char_index(3), 2);
        assert_eq!(line.text(1, 3), "漢");
        assert_eq!(line.text(3, 4), "b");
    }

    #[test]
    fn test_a_combining_character_belongs_to_the_column_before_it() {
        // Given
        let line = ColumnLine::new("|e\u{301}b|");

        // When / Then
        assert_eq!(line.width(), 4);
        assert_eq!(line.char_count(), 5);
        assert_eq!(line.char_index(2), 3);
        assert_eq!(line.text(1, 2), "e\u{301}");
        assert_eq!(line.text(2, 3), "b");
    }

    #[test]
    fn test_other_characters_take_one_column_as_in_docutils() {
        // Given a zero-width joiner, a variation selector, a Devanagari vowel
        // sign of combining class 0, and the wide *and* combining kana mark
        let lines = ["\u{200d}", "\u{fe0f}", "\u{941}", "\u{3099}"];

        // When
        let widths = lines.map(|line| ColumnLine::new(line).width());

        // Then
        assert_eq!(widths, [1; 4]);
    }

    #[test]
    fn test_is_blank_sees_the_second_half_of_a_wide_character() {
        // Given
        let line = ColumnLine::new("a漢 b");

        // When / Then
        assert!(!line.is_blank(2, 4));
        assert!(line.is_blank(3, 4));
        assert!(line.is_blank(5, 9));
        assert!(line.is_blank(7, 9));
    }

    #[test]
    fn test_text_and_char_index_past_the_end_of_the_line() {
        // Given
        let line = ColumnLine::new("漢");

        // When / Then
        assert_eq!(line.text(0, 9), "漢");
        assert_eq!(line.text(5, 9), "");
        assert_eq!(line.char_index(2), 1);
        assert_eq!(line.char_index(4), 3);
    }
}
