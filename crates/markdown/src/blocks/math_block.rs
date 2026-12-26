//! Math between `$$`, with a label behind it if there is one (`math_block` of
//! the plugin `dollarmath`).

use std::ops::Range;

use super::state::State;
use crate::characters::is_stripped_by_python;
use crate::options::{Feature, Syntax};
use crate::text::{Slice, Text, TextLine};
use crate::tree::{BlockKind, MathBlock};

/// What stands on either side.
const MARKER: &str = "$$";

/// How a line ends math.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Ending {
    /// How many bytes of the line stand before the closing marker.
    content: usize,
    /// The bytes of the label.
    label: Option<Range<usize>>,
}

/// Reads the math at line `start`.
///
/// Neither a blank line nor one with less indentation than the block around it
/// ends it, unlike code between fences.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if state.is_code(start) {
        return None;
    }
    let opening = state.content(start);
    let behind = opening.strip_prefix(MARKER)?;
    let content_start = state.marks(start).content + MARKER.len();
    // Neither `$$` nor `$$$` ends itself.
    let is_opening_only = opening.trim_end_matches(is_stripped_by_python).len() <= 3;
    let on_opening_line = if is_opening_only {
        None
    } else {
        ending(opening, state.syntax)
    };

    let (last, ending) = match on_opening_line {
        Some(ending) => (start, ending),
        // Math that ends on its first line has nothing but a label behind it.
        None if !is_opening_only && behind.contains(MARKER) => return None,
        None => {
            let last = state.math_ending_below(start, end)?;
            (last, ending(state.content(last), state.syntax)?)
        }
    };

    let last_start = state.marks(last).content;
    let content_end = last_start + ending.content;
    let lines = (start..=last).map(|line| {
        let marks = state.marks(line);
        let from = if line == start {
            content_start
        } else {
            marks.begin
        };
        // In `$$ (a)` the marker is both the opening and the closing one.
        let to = if line == last {
            content_end.max(from)
        } else {
            marks.end
        };
        TextLine::from(state.slice(line, from, to))
    });
    let content = Text::new(lines.collect());
    let label = ending.label.map(|label| -> Slice<'a> {
        state.slice(last, last_start + label.start, last_start + label.end)
    });
    state.line = last + 1;
    Some(BlockKind::Math(MathBlock { content, label }))
}

/// How `line` ends math, if it does: by the marker, or by that and a label if
/// `syntax` has any.
///
/// The original takes too much off a line with Unicode whitespace both before
/// and behind what is on it. That is a slip in how it counts.
pub(super) fn ending(line: &str, syntax: Syntax) -> Option<Ending> {
    let written = line.trim_end_matches(is_stripped_by_python);
    if let Some(content) = written.strip_suffix(MARKER) {
        return Some(Ending {
            content: content.len(),
            label: None,
        });
    }
    if !syntax.has(Feature::MathLabels) {
        return None;
    }
    // `DOLLAR_EQNO_REV`: no label has a `$`, so the marker is the last.
    let labelled = written.strip_suffix(')')?;
    let (before, behind) = labelled.split_at(labelled.rfind('$')? + 1);
    let content = before.strip_suffix(MARKER)?;
    let label = behind
        .trim_start_matches(is_stripped_by_python)
        .strip_prefix('(')
        .filter(|label| !label.is_empty() && !label.contains(')'))?;
    Some(Ending {
        content: content.len(),
        label: Some(labelled.len() - label.len()..labelled.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline_with, slice, state};
    use crate::options::Options;

    const MATH: Syntax = Syntax::MYST
        .with(Feature::MathBlock)
        .with(Feature::MathLabels);

    /// The outline of `text` read with blocks of math.
    fn math(text: &str) -> Vec<String> {
        outline_with(text, MATH)
    }

    #[test]
    fn test_read_ends_on_the_line_it_starts_on() {
        // Given
        let cases = [
            ("$$a$$", "math 0-1 \"a\""),
            ("  $$ a $$ \t", "math 0-1 \" a \""),
            ("$$$$", "math 0-1 \"\""),
            ("$$$$$", "math 0-1 \"$\""),
            ("$$a$$(b)", "math 0-1 \"a\" (b)"),
            ("$$a$$ ( é (b ) \u{a0}", "math 0-1 \"a\" ( é (b )"),
            ("$$ (b)", "math 0-1 \"\" (b)"),
            ("$$$ (b)", "math 0-1 \"\" (b)"),
            ("$$a\\$$", "math 0-1 \"a\\\\\""),
        ];

        for (text, expected) in cases {
            // When / Then
            assert_eq!(math(text), [expected], "{text}");
        }
    }

    #[test]
    fn test_read_ends_below() {
        // Given
        let cases = [
            ("$$\na\n$$", "math 0-3 \"\\na\\n\""),
            ("$$ a\n\n  b $$ (c)", "math 0-3 \" a\\n\\n  b \" (c)"),
            ("$$$\n$$", "math 0-2 \"$\\n\""),
            (
                "$$\n\u{a0}a\u{a0}$$\u{a0}",
                "math 0-2 \"\\n\\u{a0}a\\u{a0}\"",
            ),
        ];

        for (text, expected) in cases {
            // When / Then
            assert_eq!(math(text), [expected], "{text}");
        }
    }

    #[test]
    fn test_read_leaves_other_dollars_to_paragraphs() {
        // Given
        let texts = [
            "$$",
            "$$a",
            "$a$",
            "$$a$$ b",
            "$$a$$ ()",
            "$$a$$ (b) c",
            "$$a$$ (b)c)",
            "$$a$$ b\n$$",
            "a\n$$\nb\n$$",
        ];

        for text in texts {
            // When
            let outline = math(text);

            // Then
            assert_eq!(
                outline,
                [format!("paragraph 0-{} {text:?}", text.lines().count())]
            );
        }
        assert_eq!(math("    $$a$$"), ["code 0-1 \"$$a$$\""]);
    }

    #[test]
    fn test_read_takes_no_label_that_is_not_allowed() {
        // Given
        let syntax = MATH.without(Feature::MathLabels);

        // When / Then
        let paragraph = ["paragraph 0-1 \"$$a$$ (b)\""];
        assert_eq!(outline_with("$$a$$ (b)", syntax), paragraph);
        let math = ["math 0-3 \"\\na$$ (b)\\n\""];
        assert_eq!(outline_with("$$\na$$ (b)\n$$", syntax), math);
    }

    #[test]
    fn test_read_knows_where_each_part_stands() {
        // Given
        let options = Options {
            syntax: MATH,
            ..Options::myst(3)
        };
        let mut state = State::new("> $$é\n>   a $$ (b)", &options);

        // When
        let quote = super::super::blockquote::read(&mut state, 0, 2);

        // Then
        let Some(BlockKind::BlockQuote(blocks)) = quote else {
            panic!("a quote: {quote:?}");
        };
        let BlockKind::Math(math) = &blocks[0].kind else {
            panic!("math: {blocks:?}");
        };
        let lines: Vec<_> = math.content.lines().iter().map(|line| line.slice).collect();
        assert_eq!(lines, [slice(0, 4, "é"), slice(1, 2, "  a ")]);
        assert_eq!(math.label, Some(slice(1, 10, "b")));
    }

    #[test]
    fn test_read_in_a_list_goes_on_outside_the_item() {
        // Given / When
        let outline = math("- $$\na\n$$\n\nb");

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-4",
                " item 0-4",
                "  math 0-3 \"\\na\\n\"",
                "paragraph 4-5 \"b\""
            ]
        );
    }

    #[test]
    fn test_ending_finds_the_marker_and_the_label() {
        // Given
        let cases = [
            ("a$$ ", Some((1, None))),
            ("$$", Some((0, None))),
            ("a$$ (b) ", Some((1, Some(5..6)))),
            ("$$$$((b)", Some((2, Some(5..7)))),
            ("a$ (b)", None),
            ("a (b)", None),
            ("$$ b)", None),
            ("", None),
        ];

        for (line, expected) in cases {
            // When
            let found = ending(line, MATH).map(|found| (found.content, found.label));

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_math_ending_below_finds_the_next_before_the_end() {
        // Given
        let mut state = state("$$\na\n> $$\n$$ (b)\n$$");
        state.syntax = MATH;

        // When
        let found = [(0, 5), (0, 2), (2, 5), (3, 4), (4, 5)]
            .map(|(line, end)| state.math_ending_below(line, end));

        // Then
        assert_eq!(found, [Some(2), None, Some(3), None, None]);
    }
}
