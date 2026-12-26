//! `(label)=`, a name for what follows it (`target` of the plugin
//! `myst_blocks`).

use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::text::Slice;
use crate::tree::BlockKind;

/// Whether a target is on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    label_on(state, line).is_some()
}

/// Reads the target at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    let label = label_on(state, start)?;
    state.line = start + 1;
    Some(BlockKind::Target(label))
}

/// The label of the target on `line`: anything between `(` and `)=`.
fn label_on<'a>(state: &State<'a>, line: usize) -> Option<Slice<'a>> {
    if state.is_code(line) {
        return None;
    }
    let content = state.content(line);
    // Whitespace that is no indentation may stand before it.
    let written = content.trim_start_matches(is_stripped_by_python);
    let label = written
        .strip_prefix('(')?
        .trim_end_matches(is_stripped_by_python)
        .strip_suffix(")=")
        .filter(|label| !label.is_empty())?;
    let from = state.marks(line).content + content.len() - written.len() + 1;
    Some(state.slice(line, from, from + label.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_label_on_takes_anything_between_the_brackets() {
        // Given
        let lines = [
            ("(a)=", Some(slice(0, 1, "a"))),
            ("  ( é (b)= ) )= \t", Some(slice(0, 3, " é (b)= ) "))),
            ("\u{a0}(a)=", Some(slice(0, 2, "a"))),
            ("()=", None),
            ("(a) =", None),
            ("(a)= b", None),
            ("a)=", None),
            ("(a", None),
            ("    (a)=", None),
        ];

        for (line, expected) in lines {
            // When
            let state = state(line);

            // Then
            assert_eq!(label_on(&state, 0), expected, "{line}");
            assert_eq!(starts(&state, 0), expected.is_some(), "{line}");
        }
    }

    #[test]
    fn test_read_ends_a_paragraph() {
        // Given
        let text = "a\n(b)=\nc";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "paragraph 0-1 \"a\"",
                "target 1-2 \"b\"",
                "paragraph 2-3 \"c\"",
            ]
        );
    }
}
