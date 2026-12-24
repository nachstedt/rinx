//! Definitions of footnotes, `[^label]: text` (the plugin `footnote`).
//!
//! `MyST` always reads them. rinx refuses footnotes (#708), but only what is
//! read can be refused at its place.

use super::line_marks::{LineMarks, skip_indentation};
use super::state::State;
use super::tokenize::read_container;
use crate::tree::{BlockKind, Footnote};

/// How far the lines below the first are indented more than the footnote.
const INDENTATION: usize = 4;

/// Whether a definition starts on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    label_length(state, line).is_some()
}

/// Reads the definition at line `start` and all it holds.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    let length = label_length(state, start)?;
    let outside = state.marks(start);
    let label_start = outside.content + "[^".len();
    let label = state.slice(start, label_start, label_start + length);
    let after_marker = label_start + length + "]:".len();
    let block_indent = state.block_indent;
    let inside = inside_footnote(
        state.source,
        outside,
        after_marker,
        block_indent + INDENTATION,
    );

    state.layers.replace(start, inside);
    state.block_indent += INDENTATION;

    let content = read_container(state, start, end);

    state.block_indent = block_indent;
    state.layers.replace(start, outside);
    Some(BlockKind::Footnote(Footnote {
        label,
        blocks: content.blocks,
    }))
}

/// How many bytes the label of the definition on `line` has. It is not empty
/// and has no space in it.
fn label_length(state: &State, line: usize) -> Option<usize> {
    if state.is_code(line) {
        return None;
    }
    let written = state.content(line).strip_prefix("[^")?;
    let length = written.find([' ', ']'])?;
    (length > 0 && written[length..].starts_with("]:")).then_some(length)
}

/// The first line of a definition as its content sees it, which starts at byte
/// `begin` and must be indented by `required` columns.
fn inside_footnote(source: &str, outside: LineMarks, begin: usize, required: usize) -> LineMarks {
    // A tab stop is counted from where the line outside starts.
    let written = &source[outside.content..begin];
    let first_column = outside.indent.unwrap_or(0) + written.chars().count();
    let (content, column) = skip_indentation(source, begin, outside.end, first_column, 0);
    let indent = match column - first_column {
        indent if indent < required => indent + required,
        indent => indent,
    };
    LineMarks {
        begin,
        content,
        indent: Some(indent),
        ..outside
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    #[test]
    fn test_label_length_allows_anything_but_spaces_and_brackets() {
        // Given
        let lines = [
            ("[^a]: b", Some(1)),
            ("  [^é[\t*]:", Some(5)),
            ("[^]: b", None),
            ("[^a b]: c", None),
            ("[^a] : b", None),
            ("[^a", None),
            ("[a]: b", None),
            ("    [^a]: b", None),
        ];

        for (line, expected) in lines {
            // When
            let state = state(line);

            // Then
            assert_eq!(label_length(&state, 0), expected, "{line}");
            assert_eq!(starts(&state, 0), expected.is_some(), "{line}");
        }
    }

    #[test]
    fn test_read_takes_indented_lines_and_lazy_ones() {
        // Given
        let text = "[^a]: b\nc\n\n    > d\n\n  e";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "footnote \"a\" 0-5",
                " paragraph 0-2 \"b\\nc\"",
                " quote 3-4",
                "  paragraph 3-4 \"d\"",
                "paragraph 5-6 \"e\"",
            ]
        );
    }

    #[test]
    fn test_read_without_content_on_its_line() {
        // Given
        let text = "[^a]:\n    b\n[^c]:\n[^d]:";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "footnote \"a\" 0-2",
                " paragraph 1-2 \"b\"",
                "footnote \"c\" 2-3",
                "footnote \"d\" 3-4",
            ]
        );
    }

    #[test]
    fn test_read_restores_the_state_around_it() {
        // Given
        let mut state = state(" [^é]: b\n\n     c\n# d");
        let before = state.marks(0);

        // When
        let found = read(&mut state, 0, 4);

        // Then
        let Some(BlockKind::Footnote(found)) = found else {
            panic!("a footnote: {found:?}");
        };
        assert_eq!(found.label, slice(0, 3, "é"));
        assert_eq!((found.blocks.len(), found.blocks[0].column), (2, 7));
        assert_eq!((state.marks(0), state.block_indent), (before, 0));
        assert_eq!(state.line, 3);
    }

    #[test]
    fn test_a_definition_ends_a_paragraph_but_no_quote() {
        // Given
        let text = "a\n[^b]: c\n\n> d\n[^e]: f";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "paragraph 0-1 \"a\"",
                "footnote \"b\" 1-3",
                " paragraph 1-2 \"c\"",
                "quote 3-5",
                " paragraph 3-5 \"d\\n[^e]: f\"",
            ]
        );
    }

    #[test]
    fn test_quotes_in_definitions_find_their_own_first_line() {
        // Given — to the first quote, the lines below are without a bracket
        let text = "[^a]: > ```\n[^b]: > ```\n[^c]: >\nd\n[^e]: > > ```\n[^f]: > > g";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "footnote \"a\" 0-1",
                " quote 0-1",
                "  fence \"\" 0-1 \"\"",
                "footnote \"b\" 1-2",
                " quote 1-2",
                "  fence \"\" 1-2 \"\"",
                "footnote \"c\" 2-3",
                " quote 2-3",
                "paragraph 3-4 \"d\"",
                "footnote \"e\" 4-5",
                " quote 4-5",
                "  quote 4-5",
                "   fence \"\" 4-5 \"\"",
                "footnote \"f\" 5-6",
                " quote 5-6",
                "  quote 5-6",
                "   paragraph 5-6 \"g\"",
            ]
        );
    }

    #[test]
    fn test_inside_footnote_counts_the_spaces_after_the_marker() {
        // Given — the columns the content is seen at, of which 4 are required
        let cases = [
            ("[^a]: b", 5),
            ("[^a]:b", 4),
            ("[^a]:     b", 5),
            ("[^a]:    b", 4),
            ("[^a]:\tb", 7),
            // Tab stops are counted from the start of the line, in characters
            ("   [^a]:\t    b", 8),
            ("[^éé]:\t    b", 6),
        ];

        for (line, expected) in cases {
            // When
            let outside = LineMarks::new(line, 0, line.len());
            let begin = line.find(':').expect("a colon") + 1;
            let inside = inside_footnote(line, outside, begin, 4);

            // Then
            assert_eq!(inside.indent, Some(expected), "{line}");
            assert_eq!(inside.content, line.len() - 1);
        }
    }
}
