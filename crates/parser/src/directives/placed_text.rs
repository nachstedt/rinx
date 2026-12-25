//! A piece of a line that still knows where it was written, for a directive
//! reading text off a line rather than a whole one.

/// A piece of a line, and the column it starts at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) struct PlacedText<'t> {
    /// The text; empty when nothing was written.
    pub(in crate::directives) text: &'t str,
    /// The character column, within its line, `text` starts at.
    pub(in crate::directives) column: usize,
}

impl<'t> PlacedText<'t> {
    /// What `line` holds from the byte `start` on, without the blanks around
    /// it.
    pub(in crate::directives) fn after(line: &'t str, start: usize) -> Self {
        let rest = &line[start..];
        let leading = rest.len() - rest.trim_start().len();
        Self {
            text: rest.trim(),
            column: line[..start + leading].chars().count(),
        }
    }

    /// The text from its first written character on.
    pub(in crate::directives) fn trim_start(&self) -> Self {
        let text = self.text.trim_start();
        let leading = &self.text[..self.text.len() - text.len()];
        Self {
            text,
            column: self.column + leading.chars().count(),
        }
    }

    /// Splits off the first whitespace-delimited word, returning it and the
    /// text after it — how a version change separates its version from the
    /// explanation Sphinx lets follow it on the same line.
    pub(in crate::directives) fn split_first_word(&self) -> (&'t str, Self) {
        let word_end = self
            .text
            .find(char::is_whitespace)
            .unwrap_or(self.text.len());
        let (word, rest) = self.text.split_at(word_end);
        let rest = Self {
            text: rest,
            column: self.column + word.chars().count(),
        }
        .trim_start();
        (word, rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text after the `::` of `line`.
    fn after_colons(line: &str) -> PlacedText<'_> {
        PlacedText::after(line, line.find("::").expect("a marker") + 2)
    }

    #[test]
    fn test_trim_start_moves_its_column() {
        // Given
        let text = PlacedText {
            text: "  é a",
            column: 3,
        };

        // When / Then
        assert_eq!(
            text.trim_start(),
            PlacedText {
                text: "é a",
                column: 5
            }
        );
    }

    #[test]
    fn test_after_finds_the_text_and_its_column() {
        // Given
        let line = "   .. seealso::  Plain text  ";

        // When
        let text = after_colons(line);

        // Then
        assert_eq!(text.text, "Plain text");
        assert_eq!(text.column, 17);
    }

    #[test]
    fn test_after_counts_characters_not_bytes() {
        // Given a marker line with a multi-byte character before the text
        let line = ".. é:: text";

        // When
        let text = after_colons(line);

        // Then
        assert_eq!(text.column, 7);
    }

    #[test]
    fn test_after_without_text_is_empty() {
        // Given / When
        let text = after_colons(".. seealso::");

        // Then
        assert_eq!(text.text, "");
    }

    #[test]
    fn test_split_first_word_moves_the_column_past_the_word() {
        // Given
        let text = after_colons(".. versionchanged:: 3.1   Some text");

        // When
        let (word, rest) = text.split_first_word();

        // Then
        assert_eq!(word, "3.1");
        assert_eq!(rest.text, "Some text");
        assert_eq!(rest.column, 26);
    }

    #[test]
    fn test_split_first_word_of_a_single_word_leaves_nothing() {
        // Given
        let text = after_colons(".. versionchanged:: 3.1");

        // When
        let (word, rest) = text.split_first_word();

        // Then
        assert_eq!(word, "3.1");
        assert_eq!(rest.text, "");
    }
}
