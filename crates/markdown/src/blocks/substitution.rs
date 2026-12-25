//! `{{ name }}` alone on a line, which other blocks may be put in place of
//! (`substitution_block` of the plugin `substitution`).

use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::text::Slice;
use crate::tree::BlockKind;

/// Reads the substitution at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    let content = content_on(state, start)?;
    state.line = start + 1;
    Some(BlockKind::Substitution(content))
}

/// What stands between the delimiters when nothing else is on `line`. Two
/// substitutions on one line are a paragraph.
fn content_on<'a>(state: &State<'a>, line: usize) -> Option<Slice<'a>> {
    if state.is_code(line) {
        return None;
    }
    let written = state.content(line);
    if !written.contains(state.substitution.open) {
        return None;
    }
    let [open, close] = state.substitution.doubled();
    let between = written
        .trim_matches(is_stripped_by_python)
        .strip_prefix(&*open)?
        .strip_suffix(&*close)
        .filter(|between| !between.is_empty() && !between.contains(&*close))?;
    let content = between.trim_matches(is_stripped_by_python);
    let offset = content.as_ptr().addr() - written.as_ptr().addr();
    let from = state.marks(line).content + offset;
    Some(state.slice(line, from, from + content.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline_with, slice, state};
    use crate::options::{Feature, SubstitutionDelimiters, Syntax};

    #[test]
    fn test_content_on_is_all_between_two_braces_on_either_side() {
        // Given
        let lines = [
            ("{{a}}", Some(slice(0, 2, "a"))),
            ("  {{ é|b('}') }} \t", Some(slice(0, 5, "é|b('}')"))),
            ("\u{a0}{{ a }}\x1c", Some(slice(0, 4, "a"))),
            ("{{ }}", Some(slice(0, 2, ""))),
            ("{{}}}", Some(slice(0, 2, "}"))),
            ("{{}}", None),
            ("{{a}}{{b}}", None),
            ("{{a}} b", None),
            ("{{a}", None),
            ("{ {a}}", None),
            ("    {{a}}", None),
        ];

        for (line, expected) in lines {
            // When
            let state = state(line);
            let found = content_on(&state, 0);

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_content_on_goes_by_the_delimiters_set() {
        // Given
        let mut state = state("«« a »»\n{{a}}");
        state.substitution = SubstitutionDelimiters {
            open: '«',
            close: '»',
        };

        // When / Then
        assert_eq!(content_on(&state, 0), Some(slice(0, 3, "a")));
        assert_eq!(content_on(&state, 1), None);
    }

    #[test]
    fn test_read_takes_one_line_and_does_not_end_a_paragraph() {
        // Given
        let text = "{{ a }}\n{{b}}\nc\n{{d}}\n";

        // When
        let outline = outline_with(text, Syntax::MYST.with(Feature::SubstitutionBlock));

        // Then
        assert_eq!(
            outline,
            [
                "substitution 0-1 \"a\"",
                "substitution 1-2 \"b\"",
                "paragraph 2-4 \"c\\n{{d}}\""
            ]
        );
    }
}
