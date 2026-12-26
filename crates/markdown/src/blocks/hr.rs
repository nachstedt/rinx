//! Thematic breaks.

use super::state::State;
use crate::characters::is_space;
use crate::tree::BlockKind;

/// Whether `line` is a thematic break: at least three `*`, `-` or `_`, with
/// nothing but spaces between them.
pub(super) fn starts(state: &State, line: usize) -> bool {
    let Some(marker @ (b'*' | b'-' | b'_')) = state.first_byte(line) else {
        return false;
    };
    let mut count = 0;
    for byte in state.content(line).bytes() {
        if byte == marker {
            count += 1;
        } else if !is_space(byte) {
            return false;
        }
    }
    count >= 3 && !state.is_code(line)
}

/// Reads the thematic break at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    starts(state, start).then(|| {
        state.line = start + 1;
        BlockKind::ThematicBreak
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    #[test]
    fn test_starts_for_three_of_one_character() {
        // Given
        let lines = [
            ("***", true),
            (" - -\t- -  ", true),
            ("__", false),
            ("--*", false),
            ("--- a", false),
            ("+++", false),
            ("    ---", false),
            ("", false),
        ];

        for (line, expected) in lines {
            // When
            let found = starts(&state(&format!("{line}\nx")), 0);

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_read_takes_one_line() {
        // Given
        let text = "a\n***\nb";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            ["paragraph 0-1 \"a\"", "hr 1-2", "paragraph 2-3 \"b\""]
        );
    }
}
