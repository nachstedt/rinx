//! Code indented by four columns.

use super::state::State;
use crate::text::Text;
use crate::tree::BlockKind;

/// Reads the code at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if !state.is_code(start) {
        return None;
    }
    let mut last = start;
    for line in start + 1..end {
        if state.is_blank(line) {
            continue;
        }
        if !state.is_code(line) {
            break;
        }
        last = line;
    }
    state.line = last + 1;
    let lines = state.unindented_lines(start, last + 1, state.block_indent + 4);
    Some(BlockKind::IndentedCode(Text::new(lines)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_read_keeps_blank_lines_and_deeper_indentation() {
        // Given
        let text = "    a\n\n      \n\t  b\n\n\nc";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            ["code 0-4 \"a\\n\\n  \\n  b\"", "paragraph 6-7 \"c\""]
        );
    }

    #[test]
    fn test_read_splits_a_tab_the_indentation_ends_in() {
        // Given — in the item, two columns of the first tab are indentation
        let mut state = state("-\t\ta");

        // When
        let Some(BlockKind::List(list)) = super::super::list::read(&mut state, 0, 1) else {
            panic!("a list");
        };

        // Then
        let BlockKind::IndentedCode(text) = &list.items[0].blocks[0].kind else {
            panic!("code: {list:?}");
        };
        let line = text.lines()[0];
        assert_eq!((line.padding, line.slice), (2, slice(0, 3, "a")));
    }

    #[test]
    fn test_read_nothing_with_less_indentation() {
        // Given
        let mut state = state("   a");

        // When
        let found = read(&mut state, 0, 1);

        // Then
        assert_eq!(found, None);
    }
}
