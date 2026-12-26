//! Paragraphs, which take what no other rule does.

use super::rule::Interrupted;
use super::state::State;
use crate::tree::BlockKind;

/// Reads the paragraph at line `start`, which a blank line or another block
/// ends.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> BlockKind<'a> {
    let end = (start + 1..state.line_end)
        .find(|&line| {
            state.is_blank(line) || !state.is_lazy(line) && state.ends(Interrupted::Paragraph, line)
        })
        .unwrap_or_else(|| state.line_end.max(start + 1));
    state.line = end;
    BlockKind::Paragraph(state.trimmed_text(start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    #[test]
    fn test_read_keeps_the_whitespace_between_lines() {
        // Given
        let mut state = state("  a  \n     # b\nc  \n\nd");

        // When
        let paragraph = read(&mut state, 0);

        // Then
        let BlockKind::Paragraph(text) = paragraph else {
            panic!("a paragraph: {paragraph:?}");
        };
        assert_eq!(text.joined(), "a  \n     # b\nc");
        assert_eq!(state.line, 3);
    }

    #[test]
    fn test_read_ends_where_another_block_starts() {
        // Given
        let ending = &[
            "# x", "> x", "- x", "1. x", "***", "```", "<div>", "% x", "+++", "(x)=", "[^x]: y",
            "x|y\n-|-",
        ];
        let continuing = &[
            "#x", "2. x", "-", "1.", "    > x", "<a>", "[x]: y", "    % x", "++", "x|y", "(x)",
        ];

        for (lines, ends) in [(&ending[..], true), (&continuing[..], false)] {
            for line in lines {
                // When
                let text = format!("a\n{line}\nb");
                let mut state = state(&text);
                read(&mut state, 0);

                // Then
                assert_eq!(state.line == 1, ends, "{line}");
            }
        }
    }

    #[test]
    fn test_read_goes_on_with_a_line_outside_the_quote() {
        // Given
        let text = "> a\nb\n> c\n\nd";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "quote 0-3",
                " paragraph 0-3 \"a\\nb\\nc\"",
                "paragraph 4-5 \"d\"",
            ]
        );
    }
}
