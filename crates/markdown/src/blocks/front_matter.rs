//! Metadata between lines of dashes at the start of a document (the plugin
//! `front_matter`).
//!
//! In a list item on the first line, markdown-it takes the first character of
//! the item for a dash whatever it is, so that `- a--` opens metadata. Here a
//! dash is one.

use super::state::State;
use crate::characters::is_space;
use crate::text::{Slice, Text, TextLine};
use crate::tree::{BlockKind, FrontMatter};

/// The fewest dashes above the metadata.
const SHORTEST: usize = 3;

/// Reads the metadata at line `start`, which must be the first of the text.
/// Without a line that ends it there is none: the dashes are something else.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    // The content of a list item may start on the first line as well, and
    // metadata in there. Only then does the text start with a dash and the
    // line with something else.
    if start != 0 || !state.source.starts_with('-') {
        return None;
    }
    let content = state.content(start);
    let dashes = run_of_dashes(content);
    if dashes < SHORTEST {
        return None;
    }
    let (content_end, closing) = find_end(state, start, end, dashes)?;
    let marks = state.marks(start);
    let opening_end = marks.content + dashes;
    let whole_line = |line| {
        let marks = state.marks(line);
        TextLine::from(state.slice(line, marks.begin, marks.end))
    };
    let front_matter = FrontMatter {
        opening: state.slice(start, marks.content, opening_end),
        after_opening: state.slice(start, opening_end, marks.end),
        content: Text::new((start + 1..content_end).map(whole_line).collect()),
        closing,
    };
    state.line = content_end + usize::from(closing.is_some());
    Some(BlockKind::FrontMatter(front_matter))
}

/// The line after the last one of the metadata that `dashes` dashes on line
/// `start` open, and what closes it there: nothing where a list item ends.
fn find_end<'a>(
    state: &State<'a>,
    start: usize,
    end: usize,
    dashes: usize,
) -> Option<(usize, Option<Slice<'a>>)> {
    for line in start + 1..end {
        let closing = closing_on(state, line, dashes);
        if closing.is_some() || !state.is_blank(line) && state.is_outdented(line) {
            return Some((line, closing));
        }
    }
    None
}

/// What closes the metadata on `line`: `...` without indentation, or at least
/// `dashes` dashes. Nothing else may stand on the line.
fn closing_on<'a>(state: &State<'a>, line: usize, dashes: usize) -> Option<Slice<'a>> {
    let content = state.content(line);
    let is_end_of_yaml = state.marks(line).indent == Some(0) && content.starts_with("...");
    let length = if is_end_of_yaml && content[3..].bytes().all(is_space) {
        3
    } else {
        let length = run_of_dashes(content);
        if length < dashes || state.is_outdented(line) || state.is_code(line) {
            return None;
        }
        length
    };
    let from = state.marks(line).content;
    let is_alone = content[length..].bytes().all(is_space);
    is_alone.then(|| state.slice(line, from, from + length))
}

/// How many dashes `text` starts with.
fn run_of_dashes(text: &str) -> usize {
    text.bytes().take_while(|&byte| byte == b'-').count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_read_takes_the_lines_between_the_dashes() {
        // Given
        let mut state = state("---- é\n a: 1\n---\n\n  -----  \nb");

        // When
        let found = read(&mut state, 0, 6);

        // Then
        let Some(BlockKind::FrontMatter(found)) = found else {
            panic!("front matter: {found:?}");
        };
        assert_eq!(found.opening, slice(0, 0, "----"));
        assert_eq!(found.after_opening, slice(0, 4, " é"));
        assert_eq!(found.content.joined(), " a: 1\n---\n");
        assert_eq!(found.closing, Some(slice(4, 2, "-----")));
        assert_eq!(state.line, 5);
    }

    #[test]
    fn test_read_needs_the_first_line_and_an_end() {
        // Given
        let cases = [
            ("---\n---", "front matter 0-2 \"\""),
            ("---\na\n...\nb", "front matter 0-3 \"a\""),
            ("---\na", "hr 0-1"),
            ("---\na\n--", "hr 0-1"),
            ("--\na\n---", "heading2 0-3 \"--\\na\""),
            ("\n---\na\n---", "hr 1-2"),
            (" ---\na\n---", "hr 0-1"),
            ("---\n    ---", "hr 0-1"),
        ];

        for (text, expected) in cases {
            // When
            let outline = outline(text);

            // Then
            assert_eq!(outline[0], expected, "{text}");
        }
    }

    #[test]
    fn test_read_in_a_list_item_on_the_first_line() {
        // Given
        let closed = "- --- x\n  a: 1\n  ---\n  b";
        let open = "- --- x\n  a: 1\nb";

        // When / Then
        assert_eq!(
            outline(closed),
            [
                "list - tight 0-4",
                " item 0-4",
                "  front matter 0-3 \"  a: 1\"",
                "  paragraph 3-4 \"b\"",
            ]
        );
        assert_eq!(
            outline(open),
            [
                "list - tight 0-2",
                " item 0-2",
                "  front matter 0-2 \"  a: 1\"",
                "paragraph 2-3 \"b\"",
            ]
        );
    }

    #[test]
    fn test_read_takes_no_other_character_for_a_dash() {
        // Given — in markdown-it these are front matter
        for text in ["- a--\n  b\n  ---", "- é--\n  b\n  ---"] {
            // When
            let outline = outline(text);

            // Then
            assert!(outline[2].starts_with("  heading2 0-3"), "{outline:?}");
        }
    }

    #[test]
    fn test_read_leaves_lines_of_dashes_below_a_list_alone() {
        // Given
        let text = "- x\n\n---\na: 1\n---\n";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline[3..], ["hr 2-3", "heading2 3-5 \"a: 1\""]);
    }

    #[test]
    fn test_find_end_goes_on_below_a_blank_line() {
        // Given
        let text = "- --- x\n\n  a\n  ---\n";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline[2..], ["  front matter 0-4 \"\\n  a\""]);
    }

    #[test]
    fn test_closing_on_leaves_dashes_outside_the_item() {
        // Given
        let text = "- --- x\n  a\n---\nb\n";

        // When
        let outline = outline(text);

        // Then
        let expected = [
            "  front matter 0-2 \"  a\"",
            "hr 2-3",
            "paragraph 3-4 \"b\"",
        ];
        assert_eq!(outline[2..], expected);
    }

    #[test]
    fn test_find_end_is_none_when_the_text_ends_first() {
        // Given
        let state = state("---\na\n---\n");

        // When / Then
        assert_eq!(find_end(&state, 0, 2, 3), None);
        assert_eq!(
            find_end(&state, 0, 3, 3),
            Some((2, Some(slice(2, 0, "---"))))
        );
    }

    #[test]
    fn test_closing_on_needs_as_many_dashes_or_three_dots() {
        // Given
        let lines = [
            ("---- ", Some("----")),
            ("---", None),
            ("---- a", None),
            ("    ----", None),
            ("...\t", Some("...")),
            ("....", None),
            (" ...", None),
        ];

        for (line, expected) in lines {
            // When
            let state = state(line);
            let found = closing_on(&state, 0, 4);

            // Then
            assert_eq!(found.map(|closing| closing.text), expected, "{line:?}");
        }
    }

    #[test]
    fn test_run_of_dashes_counts_from_the_start() {
        // Given / When / Then
        assert_eq!(run_of_dashes("--a-"), 2);
        assert_eq!(run_of_dashes("a-"), 0);
    }
}
