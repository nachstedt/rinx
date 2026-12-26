//! Building a value line by line, keeping where its pieces were written.

use super::stream::Place;
use crate::directives::options::{ValueJump, ValueLine};

/// The text of a scalar as it is read.
#[derive(Debug, Default)]
pub(super) struct ValueText {
    lines: Vec<ValueLine>,
    /// Where the next character stands if nothing was skipped before it.
    next: Place,
}

impl ValueText {
    /// Adds `text`, which holds no line ending and is written at `place`.
    pub(super) fn push(&mut self, text: &str, place: Place) {
        if text.is_empty() {
            return;
        }
        let (line_index, column) = place;
        let next = self.next;
        let line = self.last_line(place);
        if line.text.is_empty() {
            (line.line_index, line.column) = place;
        } else if next != place {
            line.jumps.push(ValueJump {
                offset: line.text.len(),
                line_index,
                column,
            });
        }
        line.text.push_str(text);
        self.next = (line_index, column + text.chars().count());
    }

    /// Adds `character`, for which an escape stands at `place`.
    ///
    /// The text behind the escape does not follow the character, for which one
    /// column is counted, so [`Self::push`] notes where it stands.
    pub(super) fn push_escape(&mut self, character: char, place: Place) {
        if character == '\n' {
            self.break_line(place);
        } else {
            self.push(character.encode_utf8(&mut [0; 4]), place);
        }
    }

    /// Ends a line of the value at `place`.
    pub(super) fn break_line(&mut self, place: Place) {
        self.last_line(place);
        self.lines.push(empty_line(place));
        self.next = place;
    }

    fn last_line(&mut self, place: Place) -> &mut ValueLine {
        if self.lines.is_empty() {
            self.lines.push(empty_line(place));
        }
        let last = self.lines.len() - 1;
        &mut self.lines[last]
    }

    /// The lines of the value; none when nothing was added.
    pub(super) fn into_lines(self) -> Vec<ValueLine> {
        self.lines
    }

    /// The value as one text.
    pub(super) fn joined(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).collect();
        lines.join("\n")
    }
}

/// A line of a value without text, at `place`.
const fn empty_line((line_index, column): Place) -> ValueLine {
    ValueLine {
        text: String::new(),
        line_index,
        column,
        jumps: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_notes_a_piece_that_does_not_follow_the_last() {
        // Given
        let mut value = ValueText::default();

        // When — "ab" as one, then a piece of the line below
        value.push("a", (1, 4));
        value.push("b", (1, 5));
        value.push("", (9, 9));
        value.push("c", (2, 3));

        // Then
        let lines = value.into_lines();
        assert_eq!(
            (lines[0].text.as_str(), lines[0].line_index, lines[0].column),
            ("abc", 1, 4)
        );
        assert_eq!(
            lines[0].jumps,
            [ValueJump {
                offset: 2,
                line_index: 2,
                column: 3
            }]
        );
    }

    #[test]
    fn test_push_escape_notes_where_the_text_behind_it_stands() {
        // Given
        let mut value = ValueText::default();

        // When — `\tb\nc` as written in a value
        value.push_escape('\t', (0, 0));
        value.push("b", (0, 2));
        value.push_escape('\n', (0, 3));
        value.push("c", (0, 5));

        // Then
        assert_eq!(value.joined(), "\tb\nc");
        let lines = value.into_lines();
        assert_eq!(
            lines[0].jumps,
            [ValueJump {
                offset: 1,
                line_index: 0,
                column: 2
            }]
        );
        assert_eq!((lines[1].column, lines[1].jumps.len()), (5, 0));
    }

    #[test]
    fn test_break_line_keeps_an_empty_line() {
        // Given
        let mut value = ValueText::default();

        // When
        value.break_line((0, 0));

        // Then
        assert_eq!(value.into_lines().len(), 2);
    }
}
