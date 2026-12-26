//! Terms with their definitions (the `deflist` plugin).

use super::line_marks::{LineMarks, skip_indentation};
use super::state::State;
use super::tokenize::read_container;
use crate::characters::is_space;
use crate::tree::{BlockKind, DefinedTerm, Definition, DefinitionList};

/// How many columns the lines of a definition stand further right than its
/// marker.
const INDENT: usize = 2;

/// Whether a definition starts on `line` that ends the block above it. Only
/// one below another does: the first one's term is no block yet.
pub(super) fn starts(state: &State, line: usize) -> bool {
    // One further right goes on with the paragraph of the definition.
    state.in_definition
        && state.is_outdented(line)
        && !state.is_code(line)
        && is_marked(state, line)
}

/// Reads the list whose first term stands on line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if state.is_code(start) {
        return None;
    }
    let mut definition = definition_below(state, start, end)?;
    let mut term = start;
    let mut items = Vec::new();
    let mut tight = true;
    loop {
        let (item, item_is_tight) = read_item(state, term, definition, end);
        items.push(item);
        tight &= item_is_tight;
        term = state.line;
        let ends = term >= end || state.is_blank(term) || state.is_outdented(term);
        match definition_below(state, term, end) {
            Some(next) if !ends => definition = next,
            _ => break,
        }
    }
    Some(BlockKind::DefinitionList(DefinitionList { tight, items }))
}

/// The line of the definition of what stands on line `term`, if there is one:
/// the next, or that below one blank line.
fn definition_below(state: &State, term: usize, end: usize) -> Option<usize> {
    let mut line = term + 1;
    if line < end && state.is_blank(line) {
        line += 1;
    }
    (line < end && !state.is_outdented(line) && is_marked(state, line)).then_some(line)
}

/// Whether `line` starts with the marker of a definition and a space, and says
/// something.
fn is_marked(state: &State, line: usize) -> bool {
    let Some(rest) = state.content(line).strip_prefix([':', '~']) else {
        return false;
    };
    rest.starts_with([' ', '\t']) && !rest.bytes().all(is_space)
}

/// Reads the definitions of the term on line `term`, the first of them on line
/// `line`, and tells whether no blank line stands between their blocks.
fn read_item<'a>(
    state: &mut State<'a>,
    term: usize,
    mut line: usize,
    end: usize,
) -> (DefinedTerm<'a>, bool) {
    let term = state.trimmed_text(term, term + 1);
    let mut definitions = Vec::new();
    let mut tight = true;
    loop {
        let (definition, definition_is_tight) = read_definition(state, line, end);
        definitions.push(definition);
        tight &= definition_is_tight;
        // Blank lines below the last definition do not count.
        let ends_blank = state.line - line > 1 && state.is_blank(state.line - 1);
        line = state.line;
        if line >= end || state.is_outdented(line) || !is_marked(state, line) {
            break;
        }
        tight &= !ends_blank;
    }
    (DefinedTerm { term, definitions }, tight)
}

/// Reads the definition on `line`, and tells whether no blank line stands
/// between its blocks.
fn read_definition<'a>(state: &mut State<'a>, line: usize, end: usize) -> (Definition<'a>, bool) {
    let outside = state.marks(line);
    let marker = state.slice(line, outside.content, outside.content + 1);
    let column = outside.indent.unwrap_or(0);

    state
        .layers
        .replace(line, inside_definition(state.source, outside));
    let block_indent = std::mem::replace(&mut state.block_indent, column + INDENT);
    let in_definition = std::mem::replace(&mut state.in_definition, true);

    let content = read_container(state, line, end);

    state.in_definition = in_definition;
    state.block_indent = block_indent;
    state.layers.replace(line, outside);
    let definition = Definition {
        lines: line..state.line,
        marker,
        blocks: content.blocks,
    };
    (definition, content.tight)
}

/// The first line of a definition as its content sees it.
fn inside_definition(source: &str, outside: LineMarks) -> LineMarks {
    let marker_end = outside.content + 1;
    let first_column = outside.indent.unwrap_or(0) + 1;
    // As in the plugin, the columns of a quote around it do not count for tabs.
    let (content, column) = skip_indentation(source, marker_end, outside.end, first_column, 0);
    LineMarks {
        content,
        indent: Some(column),
        ..outside
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, outline_with, slice, state};
    use crate::options::{Feature, Options, Syntax};

    /// The outline of `text` read with definition lists.
    fn defined(text: &str) -> Vec<String> {
        outline_with(text, Syntax::MYST.with(Feature::DefinitionList))
    }

    #[test]
    fn test_read_takes_several_terms_with_several_definitions() {
        // Given
        let text = "a *b*\n: c\n~ d\n\n  e\n\nf\n\n:   g\nh\n\ni";

        // When
        let outline = defined(text);

        // Then
        assert_eq!(
            outline,
            [
                "definitions loose 0-11",
                " term \"a *b*\"",
                " definition : 1-2",
                "  paragraph 1-2 \"c\"",
                " definition ~ 2-6",
                "  paragraph 2-3 \"d\"",
                "  paragraph 4-5 \"e\"",
                " term \"f\"",
                " definition : 8-11",
                "  paragraph 8-10 \"g\\nh\"",
                "paragraph 11-12 \"i\"",
            ]
        );
    }

    #[test]
    fn test_read_needs_a_definition_that_says_something() {
        for text in ["a\n:b", "a\n: ", "a\n\n\n: b", "a", "a\n\n", "    a\n: b"] {
            // Given / When / Then
            assert_eq!(defined(text), outline(text), "{text}");
        }
        assert_eq!(defined("a\n: b").len(), 4);
    }

    #[test]
    fn test_read_is_loose_with_a_blank_line_between_definitions() {
        for (text, spacing) in [
            ("a\n: b\n: c\n\nd\n: e", "tight"),
            ("a\n: b\n\n: c", "loose"),
            ("a\n: b\n\n  c", "loose"),
            ("a\n\n: b", "tight"),
        ] {
            // Given / When
            let outline = defined(text);

            // Then
            let start = format!("definitions {spacing} ");
            assert!(outline[0].starts_with(&start), "{text}: {outline:?}");
        }
    }

    #[test]
    fn test_starts_ends_only_what_stands_in_a_definition() {
        // Given
        let mut state = state("a\n: b\n  : c");
        let starts_at = |state: &State| [0, 1, 2].map(|line| starts(state, line));

        // When / Then
        assert_eq!(starts_at(&state), [false; 3]);
        state.in_definition = true;
        state.block_indent = 2;
        assert_eq!(starts_at(&state), [false, true, false]);
    }

    #[test]
    fn test_a_quote_in_a_definition_finds_other_lines_than_one_in_a_footnote() {
        // Given — both as far indented, and the first quote looks over the lines
        // of the second
        let text = "[^a]: > ```\nt\n  : > b\n: c";
        let alone = "t\n  : > b\n: c";
        let shapes = |text| {
            let outline = defined(text).into_iter();
            let outline = outline.map(|line| line.replace(|it: char| it.is_ascii_digit(), ""));
            outline.collect::<Vec<_>>()
        };

        // When
        let (behind, alone) = (shapes(text), shapes(alone));

        // Then
        assert!(behind.ends_with(&alone), "{behind:?} and {alone:?}");
    }

    #[test]
    fn test_definition_below_passes_over_one_blank_line() {
        // Given
        let state = state("a\n\n: b\nc\nd\n~\te");
        let below = |term, end| definition_below(&state, term, end);

        // When / Then
        assert_eq!(below(0, 6), Some(2));
        assert_eq!((below(1, 6), below(3, 6)), (Some(2), None));
        assert_eq!((below(4, 6), below(4, 5)), (Some(5), None));
        assert_eq!((below(5, 6), below(0, 2)), (None, None));
    }

    #[test]
    fn test_read_definition_keeps_the_marker_and_restores_the_state() {
        // Given
        let mut state = state("a\n ~ b\n   c");
        let before = state.marks(1);

        // When
        let (definition, tight) = read_definition(&mut state, 1, 3);

        // Then
        assert_eq!(definition.marker, slice(1, 1, "~"));
        assert_eq!((definition.lines, tight), (1..3, true));
        assert_eq!((state.marks(1), state.block_indent), (before, 0));
        assert!(!state.in_definition);
    }

    #[test]
    fn test_read_item_ends_at_another_term() {
        // Given
        let options = Options {
            syntax: Syntax::MYST.with(Feature::DefinitionList),
            ..Options::myst(1)
        };
        let mut state = State::new("a\n: b\n: c\n\nd\n: e", &options);

        // When
        let (item, tight) = read_item(&mut state, 0, 1, 6);

        // Then
        assert_eq!((item.term.joined().as_ref(), tight), ("a", true));
        assert_eq!((item.definitions.len(), state.line), (2, 4));
    }

    #[test]
    fn test_inside_definition_counts_the_columns_of_a_tab() {
        // Given
        let text = " :\ta";
        let outside = LineMarks::new(text, 0, text.len());

        // When
        let inside = inside_definition(text, outside);

        // Then
        assert_eq!((inside.content, inside.indent), (3, Some(4)));
    }

    #[test]
    fn test_is_marked_needs_a_space() {
        // Given
        let state = state(": a\n~\ta\n:a\n:\n-  a\n:  ");

        // When / Then
        let marked = [0, 1, 2, 3, 4, 5].map(|line| is_marked(&state, line));
        assert_eq!(marked, [true, true, false, false, false, false]);
    }
}
