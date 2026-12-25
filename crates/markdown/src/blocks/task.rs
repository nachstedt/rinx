//! The box to check off at the start of a list's item (the option `tasklists`).

use crate::characters::is_space;
use crate::text::Slice;
use crate::tree::{Block, BlockKind, Task};

/// How many characters a box takes.
const LENGTH: usize = 3;

/// The box that `content`, the first line of an item, starts with, if there is
/// one and a space behind it.
pub(super) fn opening(content: Slice<'_>) -> Option<Task<'_>> {
    let is_done = match content.text.as_bytes() {
        [b'[', inner, b']', space, ..] if is_space(*space) => match inner {
            b' ' => false,
            b'x' | b'X' => true,
            _ => return None,
        },
        _ => return None,
    };
    let (marker, _) = content.split_at(LENGTH);
    Some(Task { marker, is_done })
}

/// Takes the box `task` off `blocks`, those of its item. `None` when they do not
/// start with a paragraph: then it belongs to something else.
pub(super) fn detach<'a>(task: Task<'a>, blocks: &mut [Block<'a>]) -> Option<Task<'a>> {
    let BlockKind::Paragraph(text) = &mut blocks.first_mut()?.kind else {
        return None;
    };
    *text = std::mem::take(text).without_start(LENGTH);
    Some(task)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, outline_with, slice};
    use crate::options::{Feature, Syntax};
    use crate::text::Text;

    /// The outline of `text` read with task lists.
    fn tasks(text: &str) -> Vec<String> {
        outline_with(text, Syntax::MYST.with(Feature::TaskList))
    }

    #[test]
    fn test_opening_takes_three_boxes() {
        // Given
        let read = |text| opening(slice(2, 4, text)).map(|task| (task.marker.text, task.is_done));

        // When / Then
        assert_eq!(read("[ ] a"), Some(("[ ]", false)));
        assert_eq!(read("[x]\ta"), Some(("[x]", true)));
        assert_eq!(read("[X] "), Some(("[X]", true)));
        for text in ["[ ]", "[x]a", "[] a", "[é] a", "[y] a", "x", ""] {
            assert_eq!(read(text), None, "{text}");
        }
        let task = opening(slice(2, 4, "[ ] a")).expect("a box");
        assert_eq!(task.marker, slice(2, 4, "[ ]"));
    }

    #[test]
    fn test_an_item_is_a_task_if_it_starts_with_a_paragraph() {
        // Given
        let text = "- [ ]  a\n- [x] # b\n  c\n- [X] \n  d\n- [ ] \n- [x] e\n  ===\n- f";

        // When
        let outline = tasks(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-9",
                " item 0-1 [ ]",
                "  paragraph 0-1 \"a\"",
                " item 1-3 [x]",
                "  paragraph 1-3 \"# b\\nc\"",
                " item 3-5 [X]",
                "  paragraph 3-5 \"d\"",
                " item 5-6 [ ]",
                "  paragraph 5-6 \"\"",
                " item 6-8",
                "  heading1 6-8 \"[x] e\"",
                " item 8-9",
                "  paragraph 8-9 \"f\"",
            ]
        );
        assert!(!self::outline(text).concat().contains("[ ]\n"));
    }

    #[test]
    fn test_detach_leaves_a_box_in_another_block() {
        // Given
        let task = opening(slice(0, 2, "[ ] a")).expect("a box");
        let block = |kind| Block {
            lines: 0..1,
            column: 2,
            kind,
        };

        // When
        let mut quote = [block(BlockKind::BlockQuote(Vec::new()))];
        let mut paragraph = [block(BlockKind::Paragraph(Text::of("[ ]  a")))];

        // Then
        assert_eq!(detach(task, &mut quote), None);
        assert_eq!(detach(task, &mut []), None);
        assert_eq!(detach(task, &mut paragraph), Some(task));
        let BlockKind::Paragraph(text) = &paragraph[0].kind else {
            panic!("still a paragraph");
        };
        assert_eq!(text.joined(), "a");
    }
}
