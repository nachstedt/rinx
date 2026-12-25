//! Splitting an option block into keys and values (`_tokenize`, `_to_tokens`),
//! and the plain ones among them.

use super::block_scalar::scan_block_scalar;
use super::quoted::scan_quoted;
use super::stream::{Place, Stream, YamlError, YamlLine};
use super::value::ValueText;
use crate::directives::options::ValueLine;

/// One option: its key and its value.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::directives::fence_block) struct YamlOption {
    pub(in crate::directives::fence_block) key: String,
    /// Where the key starts, its quote included.
    pub(in crate::directives::fence_block) start: Place,
    /// The place after the colon behind it.
    pub(in crate::directives::fence_block) key_end: Place,
    /// The lines of the value; none when nothing is written.
    pub(in crate::directives::fence_block) value: Vec<ValueLine>,
    /// The place after the value, or after the colon when there is none.
    pub(in crate::directives::fence_block) end: Place,
}

/// What an option block holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::directives::fence_block) struct YamlOptions {
    /// The options, in the order written.
    pub(in crate::directives::fence_block) options: Vec<YamlOption>,
    /// The lines of the directive's block a comment is on.
    pub(in crate::directives::fence_block) comments: Vec<usize>,
}

/// A key or value, and the place after it.
pub(super) type Scalar = (ValueText, Place);

/// The options written on `lines`.
///
/// # Errors
///
/// The first thing that is none of the YAML an option block may hold, for which
/// MyST-Parser refuses all of its options.
pub(in crate::directives::fence_block) fn read_options(
    lines: &[YamlLine<'_>],
) -> Result<YamlOptions, YamlError> {
    let mut stream = Stream::new(lines);
    let mut options = Vec::new();
    loop {
        skip_to_next_token(&mut stream);
        if stream.peek().is_none() {
            break;
        }
        options.push(read_option(&mut stream)?);
    }
    Ok(YamlOptions {
        options,
        comments: stream.into_comments(),
    })
}

/// The option that starts at the next character.
fn read_option(stream: &mut Stream<'_>) -> Result<YamlOption, YamlError> {
    if stream.column() != 0 {
        return Err(stream.error("expected key to start at column 0"));
    }
    let start = stream.place();
    let (key, _) = match stream.peek() {
        Some(quote @ ('\'' | '"')) => scan_quoted(stream, quote)?,
        _ => scan_plain(stream, Role::Key),
    };
    skip_to_next_token(stream);
    if stream.peek() != Some(':') {
        return Err(stream.error("expected ':' after key"));
    }
    stream.take(1);
    let key_end = stream.place();

    skip_to_next_token(stream);
    let (value, end) = match stream.peek() {
        // The next key, or a value that is not indented.
        None => (ValueText::default(), key_end),
        Some(_) if stream.column() == 0 => (ValueText::default(), key_end),
        Some(style @ ('|' | '>')) => scan_block_scalar(stream, style)?,
        Some(quote @ ('\'' | '"')) => scan_quoted(stream, quote)?,
        Some(_) => scan_plain(stream, Role::Value),
    };
    Ok(YamlOption {
        key: key.joined(),
        start,
        key_end,
        value: value.into_lines(),
        end,
    })
}

/// Skips spaces, line endings and comments.
fn skip_to_next_token(stream: &mut Stream<'_>) {
    loop {
        stream.take_while(|character| character == ' ');
        stream.skip_comment();
        if !stream.take_line_break() {
            return;
        }
    }
}

/// Which half of an option a scalar is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// One line, up to the colon.
    Key,
    /// Goes on over the indented lines below.
    Value,
}

/// Whether `character` ends a word: a blank or the end of the line.
fn ends_word(character: Option<char>) -> bool {
    matches!(character, None | Some(' ' | '\t' | '\n'))
}

/// A key or value without quotes (`_scan_plain_scalar`).
fn scan_plain(stream: &mut Stream<'_>, role: Role) -> Scalar {
    let least_column = usize::from(role == Role::Value);
    let mut text = ValueText::default();
    let mut end = stream.place();
    let mut spaces = Spaces::default();
    loop {
        if stream.peek() == Some('#') {
            stream.note_comment();
            break;
        }
        let length = word_length(stream, role);
        if length == 0 {
            break;
        }
        spaces.add_to(&mut text);
        let place = stream.place();
        text.push(&stream.take(length), place);
        end = stream.place();
        spaces = scan_plain_spaces(stream, role);
        if spaces == Spaces::default() || stream.column() < least_column {
            break;
        }
    }
    (text, end)
}

/// How many characters the word that starts here has. The colon ending a key is
/// no part of it.
fn word_length(stream: &Stream<'_>, role: Role) -> usize {
    let mut length = 0;
    while !ends_word(stream.peek_at(length)) {
        let ends_key = stream.peek_at(length) == Some(':') && ends_word(stream.peek_at(length + 1));
        if role == Role::Key && ends_key {
            break;
        }
        length += 1;
    }
    length
}

/// The blanks between two words of a plain scalar, and what they become.
#[derive(Debug, Default, PartialEq, Eq)]
struct Spaces {
    /// Spaces kept as they are, and where they stand.
    written: Option<(String, Place)>,
    /// The line endings kept, a single one having become a space.
    breaks: Vec<Place>,
}

impl Spaces {
    /// Adds what the blanks become to `text`.
    fn add_to(&self, text: &mut ValueText) {
        if let Some((spaces, place)) = &self.written {
            text.push(spaces, *place);
        }
        for &place in &self.breaks {
            text.break_line(place);
        }
    }
}

/// `_scan_plain_spaces`: the blanks before the next word.
fn scan_plain_spaces(stream: &mut Stream<'_>, role: Role) -> Spaces {
    let place = stream.place();
    let written = stream.take_while(|character| character == ' ');
    if role == Role::Value && stream.peek() == Some('\n') {
        let folded_at = stream.place();
        stream.take_line_break();
        return folded(
            folded_at,
            take_empty_lines(stream, |character| character == ' '),
        );
    }
    Spaces {
        written: (!written.is_empty()).then_some((written, place)),
        breaks: Vec::new(),
    }
}

/// What the line ending at `place` becomes with the ones in `more` directly
/// behind it: a space when it is the only one, and nothing otherwise.
fn folded(place: Place, more: Vec<Place>) -> Spaces {
    Spaces {
        written: more.is_empty().then(|| (" ".to_string(), place)),
        breaks: more,
    }
}

/// Skips the characters `is_blank` holds for, over the ends of lines, giving
/// the place of each end.
pub(super) fn take_empty_lines(
    stream: &mut Stream<'_>,
    is_blank: impl Fn(char) -> bool + Copy,
) -> Vec<Place> {
    let mut breaks = Vec::new();
    loop {
        stream.take_while(is_blank);
        let place = stream.place();
        if !stream.take_line_break() {
            return breaks;
        }
        breaks.push(place);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::test_support::lines;
    use super::*;

    /// The keys and values of `text`, as `options_to_items` gives them.
    fn items(text: &str) -> Vec<(String, String)> {
        let options = read_options(&lines(text)).expect("an option block").options;
        options
            .into_iter()
            .map(|option| {
                let lines: Vec<String> = option.value.into_iter().map(|line| line.text).collect();
                (option.key, lines.join("\n"))
            })
            .collect()
    }

    /// The error of `text`: the problem, its line and column.
    fn error(text: &str) -> (String, usize, usize) {
        let error = read_options(&lines(text)).expect_err("a refused option block");
        (error.problem, error.line_index, error.column)
    }

    #[test]
    fn test_read_options_reads_plain_keys_and_values() {
        for (text, expected) in [
            ("", vec![]),
            ("a: b", vec![("a", "b")]),
            ("a:\nb: c d", vec![("a", ""), ("b", "c d")]),
            // Without a blank behind it, a colon is part of the key.
            ("a:b: c", vec![("a:b", "c")]),
            ("a b : c", vec![("a b", "c")]),
            // A value may start below its key and go on below itself.
            ("a:\n  b\nc: d", vec![("a", "b"), ("c", "d")]),
            ("a: b\n c\n  d", vec![("a", "b c d")]),
            ("a: b\n\n\n c", vec![("a", "b\n\nc")]),
            ("a: b: c", vec![("a", "b: c")]),
            ("'a' : 'b'", vec![("a", "b")]),
        ] {
            // Given / When
            let read = items(text);

            // Then
            let expected: Vec<(String, String)> = expected
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect();
            assert_eq!(read, expected, "{text:?}");
        }
    }

    #[test]
    fn test_read_options_leaves_comments_out() {
        // Given
        let text = "# x\na: b # y\nc: d#e\n";

        // When
        let read = read_options(&lines(text)).unwrap();

        // Then
        assert_eq!(read.comments, [0, 1]);
        assert_eq!(
            items(text),
            [("a", "b"), ("c", "d#e")].map(|(k, v)| (k.into(), v.into()))
        );
    }

    #[test]
    fn test_read_options_refuses_what_is_no_mapping() {
        for (text, problem, line, column) in [
            (" a: b", "expected key to start at column 0", 0, 1),
            ("a", "expected ':' after key", 0, 1),
            ("a: b\nc", "expected ':' after key", 1, 1),
            ("a: 'b' c", "expected key to start at column 0", 0, 7),
        ] {
            // Given / When
            let refused = error(text);

            // Then
            assert_eq!(refused, (problem.to_string(), line, column), "{text:?}");
        }
    }

    #[test]
    fn test_read_options_places_the_parts() {
        // Given
        let text = "key: a\n  b";

        // When
        let read = read_options(&lines(text)).unwrap();

        // Then
        let option = &read.options[0];
        assert_eq!(
            (option.start, option.key_end, option.end),
            ((0, 0), (0, 4), (1, 3))
        );
        assert_eq!((option.value[0].line_index, option.value[0].column), (0, 5));
        let jumps = &option.value[0].jumps;
        assert_eq!(
            (jumps[0].offset, jumps[0].line_index, jumps[0].column),
            (2, 1, 2)
        );
    }

    #[test]
    fn test_folded_makes_a_space_of_a_single_line_ending() {
        // Given / When / Then
        assert_eq!(
            folded((0, 1), vec![]).written,
            Some((" ".to_string(), (0, 1)))
        );
        assert_eq!(folded((0, 1), vec![(1, 0)]).written, None);
    }

    #[test]
    fn test_take_empty_lines_gives_the_ends_of_the_lines_it_skips() {
        // Given
        let lines = lines("  \n\n a");
        let mut stream = Stream::new(&lines);

        // When
        let breaks = take_empty_lines(&mut stream, |character| character == ' ');

        // Then
        assert_eq!(breaks, [(0, 2), (1, 0)]);
        assert_eq!(stream.peek(), Some('a'));
    }

    #[test]
    fn test_word_length_stops_at_the_colon_of_a_key() {
        // Given
        let lines = lines("a:b: c");
        let stream = Stream::new(&lines);

        // When / Then
        assert_eq!(word_length(&stream, Role::Key), 3);
        assert_eq!(word_length(&stream, Role::Value), 4);
    }

    #[test]
    fn test_ends_word_at_blanks_and_ends() {
        // Given / When / Then
        assert!(
            [None, Some(' '), Some('\t'), Some('\n')]
                .into_iter()
                .all(ends_word)
        );
        assert!(!ends_word(Some(':')));
    }
}
