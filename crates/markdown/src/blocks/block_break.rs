//! `+++`, which divides a document (`block_break` of the plugin
//! `myst_blocks`).

use super::state::State;
use crate::characters::{is_space, is_stripped_by_python};
use crate::tree::BlockKind;

/// The fewest `+` of a break.
const FEWEST: usize = 3;

/// Whether a break is on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    !state.is_code(line) && marker_length(state.content(line)).is_some()
}

/// Reads the break at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    if state.is_code(start) {
        return None;
    }
    let marks = state.marks(start);
    let from = marks.content + marker_length(state.content(start))?;
    state.line = start + 1;
    let written = state.slice(start, from, marks.end);
    let after = written.text.trim_start_matches(is_stripped_by_python);
    let (_, text) = written.split_at(written.text.len() - after.len());
    let length = text.text.trim_end_matches(is_stripped_by_python).len();
    Some(BlockKind::BlockBreak(text.split_at(length).0))
}

/// How many bytes the `+` that `content` starts with take, and the spaces
/// among and after them, if there are enough.
fn marker_length(content: &str) -> Option<usize> {
    if !content.starts_with('+') {
        return None;
    }
    let is_marker = |byte: &u8| *byte == b'+' || is_space(*byte);
    let length = content.bytes().take_while(is_marker).count();
    let signs = content[..length].matches('+').count();
    (signs >= FEWEST).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_starts_with_three_signs() {
        // Given
        let lines = [
            ("+++", true),
            ("  + +\t++ a", true),
            ("++ a +", false),
            ("+", false),
            ("    +++", false),
            ("a", false),
        ];

        for (line, expected) in lines {
            // When / Then
            assert_eq!(starts(&state(line), 0), expected, "{line}");
        }
    }

    #[test]
    fn test_read_gives_the_text_after_the_signs() {
        // Given
        let mut state = state(" +++ +\u{a0} {\"é\": 1} \nb");

        // When
        let found = read(&mut state, 0);

        // Then
        assert_eq!(
            found,
            Some(BlockKind::BlockBreak(slice(0, 8, "{\"é\": 1}")))
        );
        assert_eq!(state.line, 1);
    }

    #[test]
    fn test_read_ends_a_paragraph_and_starts_no_list() {
        // Given
        let text = "a\n+++\nb\n+ + + c\n+ + d";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline[..4],
            [
                "paragraph 0-1 \"a\"",
                "break 1-2 \"\"",
                "paragraph 2-3 \"b\"",
                "break 3-4 \"c\"",
            ]
        );
        assert_eq!(outline[4], "list + tight 4-5");
    }

    #[test]
    fn test_marker_length_counts_the_spaces_in_it() {
        // Given / When / Then
        assert_eq!(marker_length("+ ++\t a"), Some(6));
        assert_eq!(marker_length("++ "), None);
        assert_eq!(marker_length(" +++"), None);
    }
}
