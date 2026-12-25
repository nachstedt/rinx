//! Headings written with `#`.

use super::state::{State, trailing_run};
use crate::characters::is_space;
use crate::text::Text;
use crate::tree::{BlockKind, HeadingLevel};

/// Whether a heading is on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    level(state, line).is_some()
}

/// Reads the heading at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    let level = level(state, start)?;
    let text_start = state.marks(start).content + usize::from(level.number());
    let after = &state.source[text_start..state.marks(start).end];
    // A run of `#` at the end belongs to the markup if a space is before it.
    let (end, run_start) = trailing_run(after, b'#');
    let closes = after[..run_start].bytes().next_back().is_some_and(is_space);
    let length = if closes { run_start } else { end };
    let text = state
        .slice(start, text_start, text_start + length)
        .trimmed();
    state.line = start + 1;
    Some(BlockKind::Heading {
        level,
        text: Text::new(vec![text.into()]),
    })
}

/// The level of the heading on `line`: how many `#` stand before a space or
/// the end of the line.
fn level(state: &State, line: usize) -> Option<HeadingLevel> {
    if state.first_byte(line) != Some(b'#') || state.is_code(line) {
        return None;
    }
    let content = state.content(line);
    let after = content.trim_start_matches('#');
    let is_separated = after.bytes().next().is_none_or(is_space);
    is_separated
        .then(|| HeadingLevel::from_signs(content.len() - after.len()))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    #[test]
    fn test_starts_with_up_to_six_signs_and_a_space() {
        // Given
        let lines = [
            ("# a", true),
            ("######\ta", true),
            ("#", true),
            ("####### a", false),
            ("#a", false),
            ("    # a", false),
        ];

        for (line, expected) in lines {
            // When
            let found = starts(&state(line), 0);

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_read_drops_the_closing_signs() {
        // Given
        let cases = [
            ("# a #  ", "a"),
            ("# a#", "a#"),
            ("# a \\#", "a \\#"),
            ("# a # b", "a # b"),
            ("# #", ""),
            ("#  ", ""),
            ("#", ""),
        ];

        for (text, expected) in cases {
            // When
            let outline = outline(text);

            // Then
            assert_eq!(outline, [format!("heading1 0-1 {expected:?}")]);
        }
    }

    #[test]
    fn test_read_knows_where_the_text_stands() {
        // Given
        let mut state = state(" ##  é ##");

        // When
        let heading = read(&mut state, 0);

        // Then
        let Some(BlockKind::Heading { level, text }) = heading else {
            panic!("a heading: {heading:?}");
        };
        assert_eq!(level, HeadingLevel::Two);
        let start = text.lines()[0].slice.start();
        assert_eq!(
            (start.line, start.column, text.joined()),
            (0, 5, "é".to_string())
        );
    }

    #[test]
    fn test_level_counts_the_signs() {
        // Given / When / Then
        assert_eq!(level(&state("### a"), 0), Some(HeadingLevel::Three));
        assert_eq!(level(&state(&"#".repeat(300)), 0), None);
    }
}
