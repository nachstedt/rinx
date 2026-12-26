//! Link definitions, `[label]: destination "title"`.
//!
//! Each part may go on in the next line, so the definition is read from its
//! lines joined, and a line is added only once everything before it is read.

use super::rule::Interrupted;
use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::definitions::{LinkDefinition, LinkLabel, LinkTitle};
use crate::link_syntax::{LinkDestination, TitleScan, parse_link_destination, parse_link_title};
use crate::text::{Slice, Text, ZeroBasedSpan};

/// The most characters of a label.
const LONGEST_LABEL: usize = 999;

/// Reads the definition at line `start` into the state's definitions, and
/// tells whether there is one.
pub(super) fn read(state: &mut State, start: usize) -> bool {
    if state.first_byte(start) != Some(b'[') || state.is_code(start) {
        return false;
    }
    let Some(definition) = definition_at(state, start) else {
        return false;
    };
    state.line = definition.lines.end;
    state.definitions.push(definition);
    true
}

/// The definition at line `start`.
fn definition_at(state: &State, start: usize) -> Option<LinkDefinition> {
    let mut lines = DefinitionLines::new(state, start);
    let label_end = lines.label_end()?;
    if lines.byte(label_end + 1) != Some(b':') {
        return None;
    }
    let label = LinkLabel::new(&lines.joined[1..label_end])?;
    let destination_start = lines.skip_spaces(label_end + 2);
    let LinkDestination { end, destination } =
        parse_link_destination(&lines.joined, destination_start)?;
    // markdown-it trims it while normalizing the URL.
    let destination = destination.trim_matches(is_stripped_by_python);
    if !is_allowed(destination) {
        return None;
    }

    let end_without_title = lines.next;
    let title_start = lines.skip_spaces(end);
    let title = (title_start > end)
        .then(|| lines.title(title_start))
        .flatten();
    let (title, end_line) = match title {
        Some((title, title_end)) if lines.is_blank_after(title_end) => {
            (Some((title, title_end)), lines.next)
        }
        // As in markdown-it, text after an empty title is not forgiven.
        Some((title, _)) if title.is_empty() => return None,
        _ if lines.is_blank_after(end) => (None, end_without_title),
        _ => return None,
    };

    let source = Text::new(lines.lines.into_iter().map(Into::into).collect());
    let positions = source.positions();
    let span = |start: usize, end: usize| {
        Some(ZeroBasedSpan {
            start: positions.at(start)?,
            end: positions.at(end)?,
        })
    };
    let title = match title {
        Some((text, title_end)) if !text.is_empty() => Some(LinkTitle {
            text,
            span: span(title_start, title_end)?,
        }),
        _ => None,
    };
    Some(LinkDefinition {
        lines: start..end_line,
        label,
        label_span: span(1, label_end)?,
        destination: destination.to_string(),
        destination_span: span(destination_start, end)?,
        title,
    })
}

/// Whether a link may lead to `destination`: not to a script, a local file or
/// data other than an image (markdown-it's `validateLink`).
fn is_allowed(destination: &str) -> bool {
    let destination = destination.to_lowercase();
    let is_among = |starts: &[&str]| starts.iter().any(|start| destination.starts_with(start));
    let images = [
        "data:image/gif;",
        "data:image/png;",
        "data:image/jpeg;",
        "data:image/webp;",
    ];
    !is_among(&["vbscript:", "javascript:", "file:", "data:"]) || is_among(&images)
}

/// The lines of a definition that have been looked at so far.
struct DefinitionLines<'s, 'a> {
    state: &'s State<'a>,
    /// The lines joined, each with its line ending.
    joined: String,
    lines: Vec<Slice<'a>>,
    /// The line after them.
    next: usize,
}

impl<'s, 'a> DefinitionLines<'s, 'a> {
    /// The line `start` alone.
    fn new(state: &'s State<'a>, start: usize) -> Self {
        let mut lines = Self {
            state,
            joined: String::new(),
            lines: Vec::new(),
            next: start,
        };
        lines.push_next();
        lines
    }

    /// Adds the next line, whatever it is.
    fn push_next(&mut self) {
        let marks = self.state.marks(self.next);
        let line = self.state.slice(self.next, marks.content, marks.end);
        self.joined.push_str(line.text);
        if marks.end < self.state.source.len() {
            self.joined.push('\n');
        }
        self.lines.push(line);
        self.next += 1;
    }

    /// Adds the next line unless the definition has to end before it, where a
    /// paragraph would (`getNextLine`).
    fn go_on(&mut self) {
        let state = self.state;
        let ends = self.next >= state.line_end
            || state.is_blank(self.next)
            || !state.is_lazy(self.next) && state.ends(Interrupted::Reference, self.next);
        if !ends {
            self.push_next();
        }
    }

    /// The byte at `at`, unless that is past the end.
    fn byte(&self, at: usize) -> Option<u8> {
        self.joined.as_bytes().get(at).copied()
    }

    /// The byte of the `]` closing the label, which the lines start with.
    fn label_end(&mut self) -> Option<usize> {
        let mut at = 1;
        // How many characters of the label stand before `at`.
        let mut read = 0;
        while read <= LONGEST_LABEL {
            match self.byte(at)? {
                b'[' => return None,
                b']' => return Some(at),
                b'\n' => self.go_on(),
                b'\\' => {
                    at += 1;
                    read += 1;
                    if self.byte(at) == Some(b'\n') {
                        self.go_on();
                    }
                }
                _ => {}
            }
            at += self.joined[at..].chars().next()?.len_utf8();
            read += 1;
        }
        None
    }

    /// The first byte from `at` on that is neither a space nor a line ending.
    fn skip_spaces(&mut self, at: usize) -> usize {
        let mut at = at;
        while let Some(byte @ (b' ' | b'\t' | b'\n')) = self.byte(at) {
            if byte == b'\n' {
                self.go_on();
            }
            at += 1;
        }
        at
    }

    /// The title starting at byte `start`, and the byte after it.
    fn title(&mut self, start: usize) -> Option<(String, usize)> {
        let mut scan = parse_link_title(&self.joined, start);
        loop {
            match scan {
                TitleScan::None => return None,
                TitleScan::Closed { end, title } => return Some((title, end)),
                TitleScan::Open(open) => {
                    let read = self.joined.len();
                    self.go_on();
                    if self.joined.len() == read {
                        return None;
                    }
                    scan = open.resume(&self.joined, read);
                }
            }
        }
    }

    /// Whether nothing but spaces follows on the line of byte `at`.
    fn is_blank_after(&self, at: usize) -> bool {
        self.joined.as_bytes()[at..]
            .iter()
            .find(|byte| !matches!(byte, b' ' | b'\t'))
            .is_none_or(|&byte| byte == b'\n')
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};
    use crate::text::ZeroBasedPosition;

    /// The definition on the first line of `text`.
    fn definition(text: &str) -> Option<LinkDefinition> {
        definition_at(&state(text), 0)
    }

    /// The destination and title of the definition on the first line of
    /// `text`, and the line after it.
    fn parts(text: &str) -> Option<(String, Option<String>, usize)> {
        let found = definition(text)?;
        let title = found.title.map(|title| title.text);
        Some((found.destination, title, found.lines.end))
    }

    fn span(start: (usize, usize), end: (usize, usize)) -> ZeroBasedSpan {
        let position = |(line, column)| ZeroBasedPosition { line, column };
        ZeroBasedSpan {
            start: position(start),
            end: position(end),
        }
    }

    #[test]
    fn test_read_takes_definitions_out_of_the_blocks() {
        // Given
        let text = "[a]: /1\n[b]: /2\ntext\n[c]: /3\n\n    [d]: /4";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "paragraph 2-4 \"text\\n[c]: /3\"",
                "code 5-6 \"[d]: /4\"",
                "definition A 0-1 \"/1\"",
                "definition B 1-2 \"/2\"",
            ]
        );
    }

    #[test]
    fn test_definition_at_knows_where_each_part_stands() {
        // Given — a tab and a character of two bytes before the parts
        let text = " [ä\n  b]:\n\t</u&amp;>\n 'ti\ntle'  \nmore";

        // When
        let found = definition(text).expect("a definition");

        // Then
        assert_eq!(found.lines, 0..5);
        assert_eq!(found.label.as_str(), "Ä B");
        assert_eq!(found.label_span, span((0, 2), (1, 3)));
        assert_eq!(found.destination, "/u&");
        assert_eq!(found.destination_span, span((2, 1), (2, 10)));
        let title = found.title.expect("a title");
        assert_eq!(title.text, "ti\ntle");
        assert_eq!(title.span, span((3, 1), (4, 4)));
    }

    #[test]
    fn test_definition_at_falls_back_to_one_without_a_title() {
        // Given / When / Then
        let plain = |lines| Some(("/u".to_string(), None, lines));
        assert_eq!(parts("[a]: /u\n'title' x"), plain(1));
        assert_eq!(parts("[a]: /u\n'title\nx"), plain(1));
        assert_eq!(parts("[a]: /u \n\n'title'"), plain(1));
        assert_eq!(parts("[a]: /u\n''\nx"), plain(2));
    }

    #[test]
    fn test_definition_at_refuses_what_is_none() {
        // Given
        let texts = [
            "[a] /u",
            "[a]:",
            "[a]:\n\n/u",
            "[ ]: /u",
            "[a]: /u x",
            "[a]: /u 'title' x",
            "[a]: <u>'title'",
            "[a]: /u\n'' x",
            "[a]: (",
            "[a]: javascript:x",
        ];

        for text in texts {
            // When
            let found = definition(text);

            // Then
            assert_eq!(found, None, "{text}");
        }
    }

    #[test]
    fn test_definition_at_trims_the_destination() {
        // Given / When / Then
        assert_eq!(parts("[a]: < u\u{1c}>").expect("one").0, "u");
        assert_eq!(parts("[a]: u\\\n").expect("one").0, "u\\");
    }

    #[test]
    fn test_is_allowed_refuses_scripts_files_and_data() {
        // Given
        let refused = [
            "JavaScript:x",
            "vbscript:x",
            "file:///x",
            "data:text/html,x",
        ];
        let allowed = ["/x", "http://x", "data:image/PNG;base64,x", "myfile:x"];

        // When / Then
        assert!(!refused.into_iter().any(is_allowed));
        assert!(allowed.into_iter().all(is_allowed));
    }

    #[test]
    fn test_push_next_joins_lines_with_their_endings() {
        // Given
        let state = state("[a\n  b\nc");
        let mut lines = DefinitionLines::new(&state, 0);

        // When
        lines.push_next();
        lines.push_next();

        // Then
        assert_eq!((lines.joined.as_str(), lines.next), ("[a\nb\nc", 3));
    }

    #[test]
    fn test_go_on_stops_where_a_paragraph_would() {
        // Given
        for (text, goes_on) in [
            ("[a\nb", true),
            ("[a\n     # b", true),
            ("[a\n# b", false),
            ("[a\n2. b", false),
            ("[a\n\nb", false),
            ("[a\n", false),
        ] {
            let state = state(text);
            let mut lines = DefinitionLines::new(&state, 0);

            // When
            lines.go_on();

            // Then
            assert_eq!(lines.next == 2, goes_on, "{text:?}");
        }
    }

    #[test]
    fn test_byte_past_the_end_is_none() {
        // Given
        let state = state("[a");
        let lines = DefinitionLines::new(&state, 0);

        // When / Then
        assert_eq!((lines.byte(1), lines.byte(2)), (Some(b'a'), None));
    }

    #[test]
    fn test_label_end_limits_the_label_to_999_characters() {
        // Given
        let end_of = |label: &str| {
            let text = format!("[{label}]");
            let state = state(&text);
            DefinitionLines::new(&state, 0).label_end()
        };

        // When / Then
        assert_eq!(end_of(&"ä".repeat(999)), Some(1999));
        assert_eq!(end_of(&"a".repeat(1000)), None);
        assert_eq!(end_of(&("\\]".repeat(499) + "a")), Some(1000));
        assert_eq!(end_of(&"\\]".repeat(500)), None);
        assert_eq!(end_of("a[b"), None);
        assert_eq!(end_of("a\\"), None);
        assert_eq!(end_of("a\\\nb"), Some(5));
    }

    #[test]
    fn test_skip_spaces_goes_on_in_the_next_line() {
        // Given
        let state = state("[a]: \t\n  b");
        let mut lines = DefinitionLines::new(&state, 0);

        // When
        let at = lines.skip_spaces(4);

        // Then
        assert_eq!(lines.byte(at), Some(b'b'));
    }

    #[test]
    fn test_title_reads_on_until_it_is_closed() {
        // Given
        let state = state("'a\n\\'b' c");
        let mut lines = DefinitionLines::new(&state, 0);

        // When
        let title = lines.title(0);

        // Then
        assert_eq!(title, Some(("a\n'b".to_string(), 7)));
    }

    #[test]
    fn test_is_blank_after_looks_at_one_line_only() {
        // Given
        let state = state("a \t\nb");
        let mut lines = DefinitionLines::new(&state, 0);
        lines.push_next();

        // When / Then
        assert!(lines.is_blank_after(1));
        assert!(!lines.is_blank_after(0));
        assert!(lines.is_blank_after(5), "the end of the text");
    }

    #[test]
    fn test_go_on_passes_a_line_without_the_bracket_of_the_quote() {
        // Given — the second line is code to the quote, not a list
        let text = "> [a\n    - b\n> ]: /u";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline, ["quote 0-3", "definition A - B 0-3 \"/u\""]);
    }
}
