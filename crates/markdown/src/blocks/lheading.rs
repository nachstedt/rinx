//! Headings underlined with `=` or `-`.

use super::rule::Interrupted;
use super::state::State;
use crate::characters::is_space;
use crate::tree::{BlockKind, HeadingLevel};

/// Reads the heading whose text starts at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if state.is_code(start) {
        return None;
    }
    let (underline, level) = find_underline(state, start, end)?;
    state.line = underline + 1;
    Some(BlockKind::Heading {
        level,
        text: state.trimmed_text(start, underline),
    })
}

/// The line underlining the text that starts at line `start`, and the level
/// it gives the heading.
fn find_underline(state: &State, start: usize, end: usize) -> Option<(usize, HeadingLevel)> {
    for line in start + 1..end {
        if state.is_blank(line) {
            return None;
        }
        if state.is_lazy(line) {
            continue;
        }
        if let Some(level) = underline_level(state, line) {
            return Some((line, level));
        }
        if state.ends(Interrupted::Paragraph, line) {
            return None;
        }
    }
    None
}

/// The level of a heading underlined by `line`, if that can be an underline:
/// `=` or `-` alone, not outside the block the text is in.
fn underline_level(state: &State, line: usize) -> Option<HeadingLevel> {
    let (level, sign) = match state.first_byte(line)? {
        b'=' => (HeadingLevel::One, '='),
        b'-' => (HeadingLevel::Two, '-'),
        _ => return None,
    };
    let content = state.content(line);
    let after = content.trim_start_matches(sign);
    (after.bytes().all(is_space) && !state.is_outdented(line)).then_some(level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    #[test]
    fn test_read_takes_several_lines_of_text() {
        // Given
        let text = "a\n    # b\n  c  \n ==\nd\n--- \ne";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "heading1 0-4 \"a\\n    # b\\n  c\"",
                "heading2 4-6 \"d\"",
                "paragraph 6-7 \"e\"",
            ]
        );
    }

    #[test]
    fn test_find_underline_stops_where_the_paragraph_ends() {
        // Given
        let cases = [
            ("a\nb\n=", Some((2, HeadingLevel::One))),
            ("a\n\n=", None),
            ("a\n# b\n=", None),
            ("a\n    =", None),
            ("a\nb", None),
        ];

        for (text, expected) in cases {
            // When
            let state = state(text);
            let found = find_underline(&state, 0, state.line_end);

            // Then
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn test_underline_level_needs_one_character_alone() {
        // Given
        let state = state("===\n-  \n= =\n-=\na");

        // When
        let levels = [0, 1, 2, 3, 4].map(|line| underline_level(&state, line));

        // Then
        let [one, two] = [HeadingLevel::One, HeadingLevel::Two].map(Some);
        assert_eq!(levels, [one, two, None, None, None]);
    }

    #[test]
    fn test_an_underline_outside_the_item_is_none() {
        // Given
        let text = "- a\n===";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-2",
                " item 0-2",
                "  paragraph 0-2 \"a\\n===\"",
            ]
        );
    }

    #[test]
    fn test_find_underline_passes_a_line_without_the_bracket_of_the_quote() {
        // Given — the second line is code to the quote, not a list
        let text = "> a\n    - b\n> ===";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline, ["quote 0-3", " heading1 0-3 \"a\\n    - b\""]);
    }
}
