//! The characters of an option block, and where each stands.

/// One line of an option block: its text without what the directive's syntax
/// writes in front of it, and where that starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives::fence_block) struct YamlLine<'a> {
    pub(in crate::directives::fence_block) text: &'a str,
    /// The line of the directive's block it is written on.
    pub(in crate::directives::fence_block) line_index: usize,
    /// The column of that line `text` starts at.
    pub(in crate::directives::fence_block) column: usize,
}

/// A line of the directive's block and a column of it.
pub(super) type Place = (usize, usize);

/// Why an option block cannot be read, in `options.py`'s words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::directives::fence_block) struct YamlError {
    pub(in crate::directives::fence_block) problem: String,
    /// The line of the directive's block the problem is on.
    pub(in crate::directives::fence_block) line_index: usize,
    /// The column of that line it is at.
    pub(in crate::directives::fence_block) column: usize,
}

/// `options.py`'s `StreamBuffer`: reads the lines from front to back.
#[derive(Debug)]
pub(super) struct Stream<'a> {
    lines: &'a [YamlLine<'a>],
    /// The characters of the line being read.
    characters: Vec<char>,
    line: usize,
    column: usize,
    /// The lines of the block a comment is on, in order.
    comments: Vec<usize>,
}

impl<'a> Stream<'a> {
    pub(super) fn new(lines: &'a [YamlLine<'a>]) -> Self {
        let mut stream = Self {
            lines,
            characters: Vec::new(),
            line: 0,
            column: 0,
            comments: Vec::new(),
        };
        stream.load_line();
        stream
    }

    fn load_line(&mut self) {
        self.characters = self
            .lines
            .get(self.line)
            .map_or_else(Vec::new, |line| line.text.chars().collect());
    }

    /// The character `ahead` places further on, `\n` at the end of a line and
    /// `None` at that of the text. Not for a look past the end of the line.
    pub(super) fn peek_at(&self, ahead: usize) -> Option<char> {
        let at = self.column + ahead;
        match self.characters.get(at) {
            Some(&character) => Some(character),
            None if at == self.characters.len() && self.line + 1 < self.lines.len() => Some('\n'),
            None => None,
        }
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.peek_at(0)
    }

    /// The column being read, of the line's own text.
    pub(super) const fn column(&self) -> usize {
        self.column
    }

    /// Where the next character stands in the directive's block.
    pub(super) fn place(&self) -> Place {
        self.lines
            .get(self.line)
            .map_or((0, 0), |line| (line.line_index, line.column + self.column))
    }

    /// Takes the next `count` characters of the line.
    pub(super) fn take(&mut self, count: usize) -> String {
        let end = (self.column + count).min(self.characters.len());
        let taken = self.characters[self.column..end].iter().collect();
        self.column = end;
        taken
    }

    /// Takes the characters of the line for which `is_wanted` holds.
    pub(super) fn take_while(&mut self, is_wanted: impl Fn(char) -> bool) -> String {
        let count = self.characters[self.column..]
            .iter()
            .take_while(|&&character| is_wanted(character))
            .count();
        self.take(count)
    }

    /// Goes on to the next line, when this one is read to its end and there is
    /// one.
    pub(super) fn take_line_break(&mut self) -> bool {
        // No line holds a `\n`, so this is its end.
        let at_break = self.peek() == Some('\n');
        if at_break {
            self.line += 1;
            self.column = 0;
            self.load_line();
        }
        at_break
    }

    /// Skips the comment that starts here, when one does.
    pub(super) fn skip_comment(&mut self) {
        if self.peek() == Some('#') {
            self.note_comment();
            self.column = self.characters.len();
        }
    }

    /// Notes that a comment starts here.
    pub(super) fn note_comment(&mut self) {
        let line = self.place().0;
        // A comment behind a plain value is met twice.
        if self.comments.last() != Some(&line) {
            self.comments.push(line);
        }
    }

    /// The lines of the block a comment is on.
    pub(super) fn into_comments(self) -> Vec<usize> {
        self.comments
    }

    /// The error `problem` at the next character.
    pub(super) fn error(&self, problem: impl Into<String>) -> YamlError {
        let (line_index, column) = self.place();
        YamlError {
            problem: problem.into(),
            line_index,
            column,
        }
    }
}

/// `character` as `options.py` shows it in a message: as Python's `repr`
/// gives it, but for control characters, which are shown as they are. The end of
/// the text is a NUL there.
pub(super) fn shown(character: Option<char>) -> String {
    match character {
        None => "end of the options".to_string(),
        Some('\n') => "'\\n'".to_string(),
        Some('\t') => "'\\t'".to_string(),
        Some('\'') => "\"'\"".to_string(),
        Some('\\') => "'\\\\'".to_string(),
        Some(character) => format!("'{character}'"),
    }
}

#[cfg(test)]
pub(super) mod test_support {
    use super::YamlLine;

    /// The lines of `text`, each at column 0 of the block line of its number.
    pub(in crate::directives::fence_block::yaml) fn lines(text: &str) -> Vec<YamlLine<'_>> {
        let numbered = text.split('\n').enumerate();
        numbered
            .map(|(line_index, text)| YamlLine {
                text,
                line_index,
                column: 0,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::lines;
    use super::*;

    #[test]
    fn test_a_stream_gives_the_characters_and_the_line_endings() {
        // Given
        let lines = lines("aé\n\nb");
        let mut stream = Stream::new(&lines);

        // When / Then
        assert_eq!(
            [0, 1, 2].map(|at| stream.peek_at(at)),
            [Some('a'), Some('é'), Some('\n')]
        );
        assert_eq!(stream.peek_at(3), None);
        assert!(!stream.take_line_break());
        assert_eq!(stream.take(9), "aé");
        assert!(stream.take_line_break() && stream.take_line_break());
        assert_eq!((stream.peek(), stream.column()), (Some('b'), 0));
        assert_eq!(stream.take_while(|character| character == 'b'), "b");
        assert_eq!(stream.peek(), None);
        assert!(!stream.take_line_break());
    }

    #[test]
    fn test_a_stream_of_no_lines_is_at_its_end() {
        // Given
        let stream = Stream::new(&[]);

        // When / Then
        assert_eq!((stream.peek(), stream.place()), (None, (0, 0)));
    }

    #[test]
    fn test_place_and_error_count_in_the_block() {
        // Given a line whose text starts at column 3 of the block's line 7
        let lines = [YamlLine {
            text: "ab",
            line_index: 7,
            column: 3,
        }];
        let mut stream = Stream::new(&lines);
        stream.take(1);

        // When
        let error = stream.error("bad");

        // Then
        assert_eq!(stream.place(), (7, 4));
        assert_eq!(
            (error.problem.as_str(), error.line_index, error.column),
            ("bad", 7, 4)
        );
    }

    #[test]
    fn test_skip_comment_notes_each_line_once() {
        // Given
        let lines = lines("# a\nb");
        let mut stream = Stream::new(&lines);

        // When
        stream.note_comment();
        stream.skip_comment();
        stream.take_line_break();
        stream.skip_comment();

        // Then
        assert_eq!(stream.peek(), Some('b'));
        assert_eq!(stream.into_comments(), [0]);
    }

    #[test]
    fn test_shown_quotes_a_character() {
        // Given / When / Then
        assert_eq!(
            [
                Some('a'),
                Some('\n'),
                Some('\t'),
                Some('\''),
                Some('\\'),
                None
            ]
            .map(shown),
            [
                "'a'",
                "'\\n'",
                "'\\t'",
                "\"'\"",
                "'\\\\'",
                "end of the options"
            ]
        );
    }
}
