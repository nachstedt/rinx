//! Bullet and numbered lists.

use super::line_marks::{LineMarks, skip_indentation};
use super::rule::Interrupted;
use super::state::State;
use super::task;
use super::tokenize::{Content, read_container};
use crate::characters::is_space;
use crate::options::Feature;
use crate::tree::{BlockKind, Bullet, Delimiter, List, ListItem, ListKind};

/// The most digits of an item's number.
const MOST_DIGITS: usize = 9;

/// What marks an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Marker {
    /// The list a first item so marked starts.
    kind: ListKind,
    /// How many bytes, and columns, it takes.
    length: usize,
}

impl Marker {
    /// Whether an item so marked goes on with a list that `first` starts.
    fn continues(self, first: ListKind) -> bool {
        match (self.kind, first) {
            (ListKind::Bullet(bullet), ListKind::Bullet(first)) => bullet == first,
            (
                ListKind::Ordered { delimiter, .. },
                ListKind::Ordered {
                    delimiter: first, ..
                },
            ) => delimiter == first,
            _ => false,
        }
    }
}

/// Whether a list that ends `interrupted` starts on `line`.
pub(super) fn starts(state: &State, line: usize, interrupted: Interrupted) -> bool {
    let Some(marker) = opening(state, line) else {
        return false;
    };
    if interrupted != Interrupted::Paragraph || state.is_outdented(line) {
        return true;
    }
    // Within a paragraph a number is likely to be a part of the text, and so
    // is a bullet with nothing after it.
    let starts_at_one = !matches!(marker.kind, ListKind::Ordered { start, .. } if start != 1);
    let is_empty = state.content(line)[marker.length..].bytes().all(is_space);
    starts_at_one && !is_empty
}

/// Reads the list at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    let mut marker = opening(state, start)?;
    let kind = marker.kind;
    let mut items = Vec::new();
    let mut tight = true;
    let mut line = start;
    loop {
        let (item, item_is_tight) = read_item(state, line, end, marker);
        items.push(item);
        tight &= item_is_tight;
        // Blank lines below the last item do not make the list loose.
        let ends_blank = state.line - line > 1 && state.is_blank(state.line - 1);
        line = state.line;
        match next_marker(state, line, end) {
            Some(next) if next.continues(kind) => marker = next,
            _ => break,
        }
        tight &= !ends_blank;
    }
    Some(BlockKind::List(List { kind, tight, items }))
}

/// The marker on `line` if a list can start there.
fn opening(state: &State, line: usize) -> Option<Marker> {
    // Lines ever further right are items of one list up to the fourth column,
    // from which on they go on with the last item's paragraph.
    let continues_paragraph = state.is_outdented(line)
        && state
            .list_indent
            .is_some_and(|indent| state.marks(line).indent >= Some(indent + 4));
    if state.is_code(line) || continues_paragraph {
        return None;
    }
    marker_at(state.content(line))
}

/// The marker of the item after one that ends before `line`, unless the list
/// ends there.
fn next_marker(state: &State, line: usize, end: usize) -> Option<Marker> {
    let ends = line >= end
        || state.is_outdented(line)
        || state.is_code(line)
        || state.ends(Interrupted::List, line);
    if ends {
        None
    } else {
        marker_at(state.content(line))
    }
}

/// The marker `content` starts with, a space or nothing after it.
fn marker_at(content: &str) -> Option<Marker> {
    let digits = content.bytes().take_while(u8::is_ascii_digit).count();
    let ordered = |delimiter| {
        let start = content[..digits].parse().ok()?;
        (digits <= MOST_DIGITS).then_some(ListKind::Ordered { start, delimiter })
    };
    let kind = match content.as_bytes().get(digits)? {
        b'-' if digits == 0 => ListKind::Bullet(Bullet::Dash),
        b'+' if digits == 0 => ListKind::Bullet(Bullet::Plus),
        b'*' if digits == 0 => ListKind::Bullet(Bullet::Asterisk),
        b'.' => ordered(Delimiter::Period)?,
        b')' => ordered(Delimiter::Parenthesis)?,
        _ => return None,
    };
    let length = digits + 1;
    let is_separated = content
        .as_bytes()
        .get(length)
        .is_none_or(|&byte| is_space(byte));
    is_separated.then_some(Marker { kind, length })
}

/// Reads the item that `marker` starts on `line`, and tells whether no blank
/// line stands between its blocks.
fn read_item<'a>(
    state: &mut State<'a>,
    line: usize,
    end: usize,
    marker: Marker,
) -> (ListItem<'a>, bool) {
    let outside = state.marks(line);
    let marker_end = outside.content + marker.length;
    let written = state.slice(line, outside.content, marker_end);
    let (inside, indent) = inside_item(state.source, outside, marker.length);

    let task = state
        .syntax
        .has(Feature::TaskList)
        .then(|| task::opening(state.slice(line, inside.content, inside.end)))
        .flatten();

    state.layers.replace(line, inside);
    let list_indent = state.list_indent.replace(state.block_indent);
    let block_indent = std::mem::replace(&mut state.block_indent, indent);

    let mut content = if inside.is_blank() && state.is_blank(line + 1) {
        // Text below the blank line is outside the item, however far it is
        // indented.
        state.line = end.min(line + 2);
        Content::EMPTY
    } else {
        read_container(state, line, end)
    };

    state.block_indent = block_indent;
    state.list_indent = list_indent;
    state.layers.replace(line, outside);
    let item = ListItem {
        lines: line..state.line,
        marker: written,
        task: task.and_then(|task| task::detach(task, &mut content.blocks)),
        blocks: content.blocks,
    };
    (item, content.tight)
}

/// The first line of an item as its content sees it, and the indentation the
/// item requires of the lines below.
fn inside_item(source: &str, outside: LineMarks, marker_length: usize) -> (LineMarks, usize) {
    let marker_end = outside.content + marker_length;
    let first_column = outside.indent.unwrap_or(0) + marker_length;
    let (content, column) =
        skip_indentation(source, marker_end, outside.end, first_column, outside.base);
    // With more than four spaces the content is code after one of them, and
    // without any content the first space counts as well.
    let spaces = match column - first_column {
        spaces if spaces > 4 || content >= outside.end => 1,
        spaces => spaces,
    };
    let inside = LineMarks {
        content,
        indent: Some(column),
        ..outside
    };
    (inside, first_column + spaces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, slice, state};

    const DASH: ListKind = ListKind::Bullet(Bullet::Dash);

    #[test]
    fn test_continues_compares_the_marker_but_not_the_number() {
        // Given
        let marker = |text: &str| marker_at(text).expect("a marker");

        // When / Then
        assert!(marker("7.").continues(marker("1.").kind));
        assert!(!marker("2)").continues(marker("1.").kind));
        assert!(marker("-").continues(DASH));
        assert!(!marker("+").continues(DASH));
        assert!(!marker("1.").continues(DASH));
    }

    #[test]
    fn test_starts_in_a_paragraph_only_with_one_and_some_content() {
        // Given
        let lines = [
            ("- a", true, true),
            ("1) a", true, true),
            ("2. a", false, true),
            ("-  ", false, true),
            ("-a", false, false),
            ("    - a", false, false),
        ];

        for (line, in_paragraph, in_quote) in lines {
            // When
            let state = state(line);
            let ends = |interrupted| starts(&state, 0, interrupted);

            // Then
            assert_eq!(ends(Interrupted::Paragraph), in_paragraph, "{line}");
            assert_eq!(ends(Interrupted::Blockquote), in_quote, "{line}");
        }
    }

    #[test]
    fn test_read_starts_another_list_at_another_marker() {
        // Given
        let text = "- a\n- b\n+ c\n3. d\n1. e";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-2",
                " item 0-1",
                "  paragraph 0-1 \"a\"",
                " item 1-2",
                "  paragraph 1-2 \"b\"",
                "list + tight 2-3",
                " item 2-3",
                "  paragraph 2-3 \"c\"",
                "list 3. tight 3-5",
                " item 3-4",
                "  paragraph 3-4 \"d\"",
                " item 4-5",
                "  paragraph 4-5 \"e\"",
            ]
        );
    }

    #[test]
    fn test_read_is_loose_with_a_blank_line_inside() {
        // Given
        let cases = [
            ("- a\n\n- b", "loose"),
            ("- a\n\n  b\n- c", "loose"),
            ("- a\n  - b\n\n    c\n- d", "tight"),
            ("- a\n- b\n\nc", "tight"),
            ("- ```\n\n  ```\n- b", "tight"),
        ];

        for (text, spacing) in cases {
            // When
            let outline = outline(text);

            // Then
            let start = format!("list - {spacing} 0-");
            assert!(outline[0].starts_with(&start), "{text}: {outline:?}");
        }
    }

    #[test]
    fn test_opening_leaves_a_line_far_right_to_the_paragraph() {
        // Given
        let text = "- a\n - b\n  - c\n   - d\n    - e";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline.last().map(String::as_str),
            Some("  paragraph 3-5 \"d\\n- e\"")
        );
        assert_eq!(outline.len(), 9);
    }

    #[test]
    fn test_next_marker_is_none_where_the_list_ends() {
        // Given
        let state = state("- a\n- b\nc\n- - -\n    - d\n");

        // When
        let found = [1, 2, 3, 4, 5].map(|line| next_marker(&state, line, 5).is_some());

        // Then
        assert_eq!(found, [true, false, false, false, false]);
    }

    #[test]
    fn test_marker_at_reads_bullets_and_numbers() {
        // Given
        let ordered = |start, delimiter, length| {
            let kind = ListKind::Ordered { start, delimiter };
            Some(Marker { kind, length })
        };

        // When / Then
        assert_eq!(
            marker_at("- a"),
            Some(Marker {
                kind: DASH,
                length: 1
            })
        );
        assert_eq!(
            marker_at("-"),
            Some(Marker {
                kind: DASH,
                length: 1
            })
        );
        assert_eq!(marker_at("003)\ta"), ordered(3, Delimiter::Parenthesis, 4));
        assert_eq!(
            marker_at("123456789. a"),
            ordered(123_456_789, Delimiter::Period, 10)
        );
        assert_eq!(marker_at("1234567890. a"), None);
        for text in ["", "1", "1.a", "-a", ". a", "1- a", "é a"] {
            assert_eq!(marker_at(text), None, "{text}");
        }
    }

    #[test]
    fn test_read_item_restores_the_state_around_it() {
        // Given
        let mut state = state(" 7. a\n\n    b\n# c");
        let before = state.marks(0);
        let marker = opening(&state, 0).expect("a marker");

        // When
        let (item, tight) = read_item(&mut state, 0, 4, marker);

        // Then
        assert_eq!((item.lines, item.blocks.len(), tight), (0..3, 2, false));
        assert_eq!(item.marker, slice(0, 1, "7."));
        assert_eq!(state.marks(0), before);
        assert_eq!((state.block_indent, state.list_indent), (0, None));
    }

    #[test]
    fn test_an_item_without_content_ends_at_a_blank_line() {
        // Given
        let text = "-\n\n  a\n\n-\n  b";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-2",
                " item 0-2",
                "paragraph 2-3 \"a\"",
                "list - tight 4-6",
                " item 4-6",
                "  paragraph 5-6 \"b\"",
            ]
        );
    }

    #[test]
    fn test_inside_item_requires_the_indentation_of_the_content() {
        // Given — the columns the lines below need, and those of the content
        let cases = [
            ("- a", 2, 2),
            ("-   a", 4, 4),
            ("-", 2, 1),
            ("-     a", 2, 6),
            ("-\ta", 4, 4),
        ];

        for (line, required, column) in cases {
            // When
            let outside = LineMarks::new(line, 0, line.len());
            let (inside, indent) = inside_item(line, outside, 1);

            // Then
            assert_eq!((indent, inside.indent), (required, Some(column)), "{line}");
        }
    }

    #[test]
    fn test_inside_item_counts_a_tab_from_the_start_of_the_line() {
        // Given — the tab after the marker reaches column 4 of the line, and
        // so column 2 of the quote
        let text = "> -\ta\n>\n>   b";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "quote 0-3",
                " list - loose 0-3",
                "  item 0-3",
                "   paragraph 0-1 \"a\"",
                "   paragraph 2-3 \"b\"",
            ]
        );
    }
}
