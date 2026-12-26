//! Block quotes, and the alerts of GitHub, which are quotes too.

use super::quoted_lines::QuotedLines;
use super::rule::Interrupted;
use super::state::State;
use super::tokenize::read_container;
use crate::options::Feature;
use crate::text::Slice;
use crate::tree::{Alert, AlertKind, BlockKind};

/// Whether a quote starts on `line`.
pub(super) fn starts(state: &State, line: usize) -> bool {
    state.first_byte(line) == Some(b'>') && !state.is_code(line)
}

/// Reads the quote at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    if !starts(state, start) {
        return None;
    }
    let first = state.marks(start).inside_quote(state.source);
    let lines = state
        .layers
        .take_found(state.surroundings(end), start, first)
        .unwrap_or_else(|| find_lines(state, start, end));
    let quote_end = lines.end;
    let line_end = state.line_end;
    if lines.interrupted {
        // Otherwise a paragraph would go on below the quote.
        state.line_end = quote_end;
    }
    state.layers.open(lines);
    let block_indent = std::mem::take(&mut state.block_indent);

    let alert = alert(state, start);
    let content_start = start + usize::from(alert.is_some());
    state.line = content_start;
    let blocks = read_container(state, content_start, quote_end).blocks;

    state.block_indent = block_indent;
    state.layers.close();
    state.line_end = line_end;
    Some(match alert {
        Some((kind, marker)) => BlockKind::Alert(Alert {
            kind,
            marker,
            blocks,
        }),
        None => BlockKind::BlockQuote(blocks),
    })
}

/// The kind of alert the quote is whose content starts on `line`, and where
/// that is written, which has to be all there is (`_detect_alert`).
fn alert<'a>(state: &State<'a>, line: usize) -> Option<(AlertKind, Slice<'a>)> {
    if !state.syntax.has(Feature::Alert) {
        return None;
    }
    let content = state.content(line).trim_end_matches([' ', '\t']);
    let name = content.strip_prefix("[!")?.strip_suffix(']')?;
    let kind = match name.to_uppercase().as_str() {
        "NOTE" => AlertKind::Note,
        "TIP" => AlertKind::Tip,
        "IMPORTANT" => AlertKind::Important,
        "WARNING" => AlertKind::Warning,
        "CAUTION" => AlertKind::Caution,
        _ => return None,
    };
    let start = state.marks(line).content;
    Some((kind, state.slice(line, start, start + content.len())))
}

/// The lines of the quote starting at line `start`: those with a `>`, and
/// those without one that may go on with a paragraph in it.
///
/// It ends at a blank line, below a `>` with nothing after it, or where
/// another block starts.
fn find_lines(state: &State, start: usize, end: usize) -> QuotedLines {
    let first = state.marks(start).inside_quote(state.source);
    let mut last_is_blank = first.is_blank();
    let mut marks = vec![first];
    let mut quote_end = end;
    let mut interrupted = false;
    let shared = state.layers.shared_from();
    for line in start + 1..end {
        if !last_is_blank && shared.is_some_and(|shared| line >= shared) {
            // The quote around this one has found that all lines from here on
            // go on with a paragraph.
            break;
        }
        if state.is_blank(line) {
            quote_end = line;
            break;
        }
        // In a list item, a `>` further left stands outside the item.
        let inside = if state.first_byte(line) == Some(b'>') && !state.is_outdented(line) {
            let inside = state.marks(line).inside_quote(state.source);
            last_is_blank = inside.is_blank();
            inside
        } else if last_is_blank {
            quote_end = line;
            break;
        } else if state.ends(Interrupted::Blockquote, line) {
            quote_end = line;
            interrupted = true;
            break;
        } else {
            let mut lazy = state.marks(line);
            lazy.indent = None;
            lazy
        };
        marks.push(inside);
    }
    // The lines at the end that look the same from outside are not kept.
    while let Some((last, before)) = marks.split_last()
        && *last == state.marks(start + before.len())
    {
        marks.pop();
    }
    marks.shrink_to_fit();
    let surroundings = state.surroundings(end);
    QuotedLines::new(surroundings, start, quote_end, marks, interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Syntax;
    use crate::blocks::test_support::{outline, outline_with, state};
    use crate::tree::Block;

    #[test]
    fn test_starts_with_a_bracket_indented_by_less_than_code() {
        // Given
        let state = state("   >\n    >\na");

        // When
        let starting = [0, 1, 2].map(|line| starts(&state, line));

        // Then
        assert_eq!(starting, [true, false, false]);
    }

    #[test]
    fn test_read_ends_at_blank_lines_and_other_blocks() {
        // Given
        let text = "> a\n- b\n\n>\nc\n\n> d\n\n> e";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "quote 0-1",
                " paragraph 0-1 \"a\"",
                "list - tight 1-3",
                " item 1-3",
                "  paragraph 1-2 \"b\"",
                "quote 3-4",
                "paragraph 4-5 \"c\"",
                "quote 6-7",
                " paragraph 6-7 \"d\"",
                "quote 8-9",
                " paragraph 8-9 \"e\"",
            ]
        );
    }

    #[test]
    fn test_read_knows_where_text_stands_in_nested_quotes() {
        // Given — each line lost another number of characters
        let mut state = state("> >  a\n>> b\n>\t>c\nd");

        // When
        let quote = read(&mut state, 0, 4);

        // Then
        let Some(BlockKind::BlockQuote(outer)) = quote else {
            panic!("a quote: {quote:?}");
        };
        let [
            Block {
                column: 2,
                kind: BlockKind::BlockQuote(inner),
                ..
            },
        ] = &outer[..]
        else {
            panic!("a quote in it: {outer:?}");
        };
        let BlockKind::Paragraph(text) = &inner[0].kind else {
            panic!("a paragraph: {inner:?}");
        };
        let columns: Vec<usize> = text.lines().iter().map(|line| line.slice.column).collect();
        assert_eq!(text.joined(), "a\nb\nc\nd");
        assert_eq!(columns, [5, 3, 3, 0]);
    }

    #[test]
    fn test_read_restores_the_state_around_the_quote() {
        // Given
        let mut state = state("> a\n# b");
        state.block_indent = 0;
        let before = (state.line_end, state.marks(0));

        // When
        let quote = read(&mut state, 0, 2);

        // Then
        assert!(quote.is_some());
        assert_eq!((state.line_end, state.marks(0)), before);
        assert_eq!(state.line, 1);
    }

    #[test]
    fn test_find_lines_marks_lines_without_a_bracket() {
        // Given
        let mut state = state("> a\nb\n> c\n\n> d");

        // When
        let lines = find_lines(&state, 0, 5);

        // Then
        assert_eq!((lines.end, lines.interrupted), (3, false));
        state.layers.open(lines);
        let indents = [0, 1, 2].map(|line| state.marks(line).indent);
        assert_eq!(indents, [Some(0), None, Some(0)]);
    }

    #[test]
    fn test_find_lines_keeps_lines_below_a_deep_quote_once() {
        // Given — the content of the first quote, and that of the second
        let mut state = state("> > > a\nb\nc");
        state.layers.open(find_lines(&state, 0, 3));
        assert_eq!(state.layers.shared_from(), Some(3));

        // When
        let second = find_lines(&state, 0, 3);
        state.layers.open(second);

        // Then — it covers them, but sees them as the first one does
        assert_eq!(state.layers.shared_from(), Some(1));
        let third = find_lines(&state, 0, 3);
        assert_eq!((third.end, third.interrupted), (3, false));
        assert_eq!([1, 2].map(|line| state.marks(line).indent), [None, None]);
    }

    #[test]
    fn test_find_lines_ends_below_a_lone_bracket_in_a_deep_quote() {
        // Given — the content of the second quote
        let mut state = state("> > > a\n> > >\nb");
        state.layers.open(find_lines(&state, 0, 3));
        state.layers.open(find_lines(&state, 0, 3));
        assert_eq!(state.layers.shared_from(), Some(2));

        // When
        let third = find_lines(&state, 0, 3);

        // Then
        assert_eq!(third.end, 2);
    }

    #[test]
    fn test_a_paragraph_does_not_go_on_below_an_interrupted_quote() {
        // Given — neither line would interrupt a paragraph
        for line in ["2. b", "-"] {
            // When
            let outline = outline(&format!("> a\n{line}"));

            // Then
            assert_eq!(outline[..2], ["quote 0-1", " paragraph 0-1 \"a\""]);
            assert!(outline[2].starts_with("list"), "{outline:?}");
        }
    }

    #[test]
    fn test_a_bracket_left_of_the_item_starts_another_quote() {
        // Given
        let text = "- > a\n> b";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-1",
                " item 0-1",
                "  quote 0-1",
                "   paragraph 0-1 \"a\"",
                "quote 1-2",
                " paragraph 1-2 \"b\"",
            ]
        );
    }

    #[test]
    fn test_quotes_that_end_early_read_the_lines_of_the_first() {
        // Given — the text below a fence is outside its quote
        let text = "> ```\nb\n> ```\nc\n> > ```\nd\n> > e\nf";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "quote 0-1",
                " fence \"\" 0-1 \"\"",
                "paragraph 1-2 \"b\"",
                "quote 2-3",
                " fence \"\" 2-3 \"\"",
                "paragraph 3-4 \"c\"",
                "quote 4-5",
                " quote 4-5",
                "  fence \"\" 4-5 \"\"",
                "paragraph 5-6 \"d\"",
                "quote 6-8",
                " quote 6-8",
                "  paragraph 6-8 \"e\\nf\"",
            ]
        );
    }

    #[test]
    fn test_an_alert_is_a_quote_whose_first_line_names_its_kind() {
        // Given
        let syntax = Syntax::MYST.with(Feature::Alert);
        let text = "> [!Tip] \n> a\n>\n> > [!CAUTION]\n\n> [!note] a\n\n> [!NOTE]\nb\n";

        // When
        let alerts = outline_with(text, syntax);

        // Then — the last line would go on with a paragraph only
        assert_eq!(
            alerts,
            [
                "alert Tip \"[!Tip]\" 0-4",
                " paragraph 1-2 \"a\"",
                " alert Caution \"[!CAUTION]\" 3-4",
                "quote 5-6",
                " paragraph 5-6 \"[!note] a\"",
                "alert Note \"[!NOTE]\" 7-8",
                "paragraph 8-9 \"b\"",
            ]
        );
        assert!(!outline(text).concat().contains("alert"));
    }

    #[test]
    fn test_alert_needs_a_kind_between_the_brackets() {
        // Given
        let kind = |text: &'static str| {
            let options = crate::Options {
                syntax: Syntax::MYST.with(Feature::Alert),
                ..crate::Options::myst(1)
            };
            alert(&State::new(text, &options), 0).map(|(kind, marker)| (kind, marker.text))
        };

        // When / Then
        assert_eq!(
            kind("[!warning]\t"),
            Some((AlertKind::Warning, "[!warning]"))
        );
        assert_eq!(
            kind("  [!Important]"),
            Some((AlertKind::Important, "[!Important]"))
        );
        for text in [
            "[!]",
            "[!",
            "[note]",
            "[!notes]",
            "[! note]",
            "x [!note]",
            "",
        ] {
            assert_eq!(kind(text), None, "{text}");
        }
    }
}
