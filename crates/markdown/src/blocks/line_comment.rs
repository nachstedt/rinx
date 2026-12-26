//! Lines starting with `%` (`line_comment` of the plugin `myst_blocks`).

use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::text::{Slice, Text};
use crate::tree::BlockKind;

/// Whether a comment starts on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    !state.is_code(line) && state.first_byte(line) == Some(b'%')
}

/// Reads the comment at line `start` and those on the lines directly below. As
/// in markdown-it, it does not matter how far these are indented.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if !starts(state, start) {
        return None;
    }
    let comments = (start..end).map_while(|line| comment_on(state, line));
    let lines: Vec<_> = comments.map(Into::into).collect();
    state.line = start + lines.len();
    Some(BlockKind::Comment(Text::new(lines)))
}

/// What stands behind the `%` that `line` starts with.
fn comment_on<'a>(state: &State<'a>, line: usize) -> Option<Slice<'a>> {
    let written = state.content(line);
    let comment = written
        .strip_prefix('%')?
        .trim_end_matches(is_stripped_by_python);
    let from = state.marks(line).content + 1;
    Some(state.slice(line, from, from + comment.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_starts_with_a_percent_sign() {
        // Given
        let state = state("  %a\n%\n    %a\na%");

        // When
        let starting = [0, 1, 2, 3].map(|line| starts(&state, line));

        // Then
        assert_eq!(starting, [true, true, false, false]);
    }

    #[test]
    fn test_read_joins_the_comments_below() {
        // Given
        let text = "a\n% b  \n     %c\n%\nd\n\n% e\n\n% f";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "paragraph 0-1 \"a\"",
                "comment 1-4 \" b\\nc\\n\"",
                "paragraph 4-5 \"d\"",
                "comment 6-7 \" e\"",
                "comment 8-9 \" f\"",
            ]
        );
    }

    #[test]
    fn test_read_goes_on_below_a_list_item() {
        // Given
        let text = "- % a\n% b";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            ["list - tight 0-2", " item 0-2", "  comment 0-2 \" a\\n b\"",]
        );
    }

    #[test]
    fn test_comment_on_knows_its_place() {
        // Given
        let state = state(" % é\u{a0} \nb");

        // When / Then
        assert_eq!(comment_on(&state, 0), Some(slice(0, 2, " é")));
        assert_eq!(comment_on(&state, 1), None);
    }
}
