//! `{.class}` alone on a line, about the block below it (mdit-py-plugins'
//! `attrs/index.py`, the block rule `attr`).
//!
//! In one thing it deviates from the plugin, which takes `{.a} b {.c}` for the
//! attributes `{.a}` and drops the rest of the line: that is a paragraph here.

use super::state::State;
use crate::attributes::{Attribute, scan};
use crate::characters::is_space;
use crate::text::{Slice, Text, ZeroBasedSpan};
use crate::tree::BlockKind;

/// Reads the attributes at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize) -> Option<BlockKind<'a>> {
    if state.is_code(start) {
        return None;
    }
    let written = state.content(start);
    let from = state.marks(start).content;
    let found = attributes_of(state.slice(start, from, from + written.len()))?;
    state.line = start + 1;
    Some(BlockKind::Attributes(found))
}

/// The attributes that `line` consists of.
fn attributes_of(line: Slice) -> Option<Vec<Attribute>> {
    let length = line
        .text
        .trim_end_matches(|end| u8::try_from(end).is_ok_and(is_space))
        .len();
    let written = &line.text[..length];
    let (found, _) = scan(written, 0).filter(|(_, end)| *end == length)?;
    let text = Text::new(vec![line.into()]);
    let positions = text.positions();
    let place = |range: std::ops::Range<usize>| {
        Some(ZeroBasedSpan {
            start: positions.at(range.start)?,
            end: positions.end_at(range.end)?,
        })
    };
    let found = found.into_iter();
    Some(
        found
            .filter_map(|found| found.placed(written, place))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline_with, slice};
    use crate::options::{Feature, Syntax};
    use crate::text::ZeroBasedPosition;

    fn outline(text: &str) -> Vec<String> {
        outline_with(text, Syntax::MYST.with(Feature::BlockAttributes))
    }

    #[test]
    fn test_attributes_of_a_line_know_their_places() {
        // Given
        let line = slice(3, 2, "{ #é .b } \t");
        let at = |column| ZeroBasedPosition { line: 3, column };

        // When
        let found = attributes_of(line).expect("attributes");

        // Then
        let places: Vec<_> = found
            .iter()
            .map(|found| (found.span.start, found.value_span.end))
            .collect();
        assert_eq!(places, [(at(4), at(6)), (at(7), at(9))]);
    }

    #[test]
    fn test_attributes_of_a_line_are_all_that_stands_there() {
        for text in ["{.a} b", "{.a} {.b}", "a {.b}", "{.a", "{a}", ""] {
            assert_eq!(attributes_of(slice(0, 0, text)), None, "{text}");
        }
        assert_eq!(attributes_of(slice(0, 0, "{}")), Some(Vec::new()));
    }

    #[test]
    fn test_read_takes_one_line_and_does_not_end_a_paragraph() {
        // Given
        let text = "  {#a .b}\n{c=d}\ne\n{.f}\n\n    {.g}\n";

        // When / Then
        assert_eq!(
            outline(text),
            [
                "attributes 0-1 #a .b",
                "attributes 1-2 c=d",
                "paragraph 2-4 \"e\\n{.f}\"",
                "code 5-6 \"{.g}\""
            ]
        );
    }
}
