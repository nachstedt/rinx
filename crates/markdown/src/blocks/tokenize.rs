//! Reading the blocks of a text or of a container in it (markdown-it's
//! `ParserBlock`).

use super::rule::{Read, Rule};
use super::state::State;
use crate::text::Text;
use crate::tree::{Block, BlockKind, Document};

/// How [`parse`] reads a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// How many quotes and list items may stand inside each other. What nests
    /// deeper is kept unread as [`BlockKind::TooDeep`]. 0 allows none. For
    /// [`parse_inline`](crate::parse_inline), how many emphases and links may;
    /// see [`Inlines::too_deep`](crate::Inlines::too_deep).
    ///
    /// Reading and everything done with the tree recurses this deep, so the
    /// caller, who may be reading the content of a block itself, decides. For
    /// that reason there is no default: a caller that forgot about the blocks
    /// around the text would allow too many. Nor is there an upper limit: with
    /// hundreds of thousands, a text that nests as deep overflows the stack.
    pub nesting_left: usize,
}

/// Reads the blocks of `text`, whose line endings are `\n`; see
/// [`normalize`](crate::normalize()).
#[must_use]
pub fn parse<'a>(text: &'a str, options: &Options) -> Document<'a> {
    let mut state = State::new(text, options.nesting_left);
    let end = state.line_end;
    let content = read_blocks(&mut state, 0, end);
    Document {
        blocks: content.blocks,
        definitions: state.definitions,
        refused_destinations: state.refused_destinations,
    }
}

/// The blocks of a container.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Content<'a> {
    pub(super) blocks: Vec<Block<'a>>,
    /// Whether no blank line stands before its last block.
    pub(super) tight: bool,
}

impl Content<'_> {
    /// The content of a container that holds nothing.
    pub(super) const EMPTY: Self = Self {
        blocks: Vec::new(),
        tight: true,
    };
}

/// Reads the content of a quote or list item from line `start` up to `end` at
/// the latest, unless it nests too deeply.
pub(super) fn read_container<'a>(state: &mut State<'a>, start: usize, end: usize) -> Content<'a> {
    let Some(nesting_left) = state.nesting_left.checked_sub(1) else {
        return skip_container(state, start, end);
    };
    let around = std::mem::replace(&mut state.nesting_left, nesting_left);
    let content = read_blocks(state, start, end);
    state.nesting_left = around;
    content
}

/// Reads blocks from line `start` up to `end` or the first line outside the
/// blocks around them (`tokenize`).
fn read_blocks<'a>(state: &mut State<'a>, start: usize, end: usize) -> Content<'a> {
    let mut content = Content::EMPTY;
    let mut has_blank_lines = false;
    let mut line = start;
    while line < end {
        line = state.skip_blank_lines(line);
        state.line = line;
        if line >= end || state.is_outdented(line) {
            break;
        }
        content.blocks.extend(read_block(state, line, end));
        // The blank lines below the last block do not count.
        content.tight = !has_blank_lines;
        line = state.line;
        // A list may have taken the blank line below it.
        has_blank_lines |= line <= end && state.is_blank(line - 1);
        if line < end && state.is_blank(line) {
            has_blank_lines = true;
            line += 1;
            state.line = line;
        }
    }
    content
}

/// Reads what starts on `line`: a block, or a link definition, which is none.
fn read_block<'a>(state: &mut State<'a>, line: usize, end: usize) -> Option<Block<'a>> {
    let column = state.column(line, state.marks(line).content);
    let read = Rule::ALL
        .iter()
        .map(|rule| rule.read(state, line, end))
        .find(|read| !matches!(read, Read::Nothing));
    match read {
        Some(Read::Block(kind)) => Some(Block {
            lines: line..state.line,
            column,
            kind,
        }),
        _ => None,
    }
}

/// Takes the content of a container that nests too deeply as one block.
///
/// It ends before the first line indented less than the container requires.
/// That line would go on with a paragraph if the content were read; so it
/// becomes a block outside the container instead, and no text is lost.
fn skip_container<'a>(state: &mut State<'a>, start: usize, end: usize) -> Content<'a> {
    let first = state.skip_blank_lines(start);
    state.line = first;
    if first >= end || state.is_outdented(first) {
        return Content::EMPTY;
    }
    let mut last = first;
    for line in first..end {
        if state.is_blank(line) {
            continue;
        }
        // In a quote, a line without `>` belongs to it.
        if state.is_outdented(line) && state.marks(line).indent.is_some() {
            break;
        }
        last = line;
    }
    state.line = state.skip_blank_lines(last + 1);
    let lines = state.unindented_lines(first, last + 1, state.block_indent);
    Content {
        blocks: vec![Block {
            lines: first..last + 1,
            column: state.column(first, state.marks(first).content),
            kind: BlockKind::TooDeep(Text::new(lines)),
        }],
        tight: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    /// The blocks of `text`, of which `nesting_left` may nest.
    fn blocks(text: &str, nesting_left: usize) -> Vec<Block<'_>> {
        parse(text, &Options { nesting_left }).blocks
    }

    #[test]
    fn test_parse_gives_the_blocks_and_the_definitions() {
        // Given
        let text = "a\n\n> [b]: /c\n\n[b]: /d\n";

        // When
        let document = parse(text, &Options { nesting_left: 1 });

        // Then
        assert_eq!(document.blocks.len(), 2);
        let destinations: Vec<&str> = document
            .definitions
            .iter()
            .map(|definition| definition.destination.as_str())
            .collect();
        assert_eq!(destinations, ["/c", "/d"], "both of one label");
    }

    #[test]
    fn test_parse_of_nothing_gives_nothing() {
        // Given / When / Then
        for text in ["", "\n", "  ", " \n\t\n "] {
            assert_eq!(blocks(text, 1), [], "{text:?}");
        }
    }

    #[test]
    fn test_read_container_counts_a_level_only_while_it_reads() {
        // Given
        let mut state = state("a\n\nb");
        state.nesting_left = 1;

        // When
        let content = read_container(&mut state, 0, 3);

        // Then
        assert_eq!((content.blocks.len(), content.tight), (2, false));
        assert_eq!(state.nesting_left, 1);
    }

    #[test]
    fn test_read_blocks_is_tight_without_blank_lines_between() {
        // Given / When
        let tight = read_blocks(&mut state("a\n# b\n\n\n"), 0, 4);
        let loose = read_blocks(&mut state("a\n\n# b"), 0, 3);

        // Then
        assert!(tight.tight && !loose.tight);
    }

    #[test]
    fn test_read_block_knows_its_first_character() {
        // Given
        let mut state = state("  # a\nb");

        // When
        let block = read_block(&mut state, 0, 2).expect("a heading");

        // Then
        assert_eq!((block.lines, block.column), (0..1, 2));
    }

    #[test]
    fn test_what_nests_deepest_is_read() {
        // Given
        let text = "> - > a";

        // When
        let read = blocks(text, 3);
        let refused = blocks(text, 2);

        // Then
        assert!(format!("{read:?}").contains("Paragraph"));
        assert!(!format!("{refused:?}").contains("Paragraph"));
        assert!(format!("{refused:?}").contains("TooDeep"));
    }

    #[test]
    fn test_skip_container_keeps_the_text_of_a_quote() {
        // Given
        let text = "> a\n>  > b\nc\n>\n\nd";

        // When
        let blocks = blocks(text, 0);

        // Then
        let BlockKind::BlockQuote(content) = &blocks[0].kind else {
            panic!("a quote: {blocks:?}");
        };
        let [
            Block {
                lines,
                column: 2,
                kind: BlockKind::TooDeep(text),
            },
        ] = &content[..]
        else {
            panic!("text too deep: {content:?}");
        };
        assert_eq!(
            (lines.clone(), text.joined().as_ref()),
            (0..3, "a\n > b\nc")
        );
        assert!(matches!(blocks[1].kind, BlockKind::Paragraph(_)));
    }

    #[test]
    fn test_skip_container_ends_with_the_list_item() {
        // Given
        let text = "- a\n\n  b\n- c\nd";

        // When
        let blocks = blocks(text, 0);

        // Then
        let BlockKind::List(list) = &blocks[0].kind else {
            panic!("a list: {blocks:?}");
        };
        let texts: Vec<_> = list
            .items
            .iter()
            .map(|item| match &item.blocks[..] {
                [
                    Block {
                        kind: BlockKind::TooDeep(text),
                        ..
                    },
                ] => text.joined(),
                other => panic!("text too deep: {other:?}"),
            })
            .collect();
        assert_eq!(texts, ["a\n\nb", "c"]);
        assert_eq!(blocks[1].lines, 4..5, "no text is lost");
    }

    #[test]
    fn test_a_container_without_content_is_never_too_deep() {
        // Given / When
        let blocks = blocks(">\n\n-\n", 0);

        // Then
        assert!(!format!("{blocks:?}").contains("TooDeep"));
    }

    #[test]
    fn test_blocks_stand_where_markdown_it_puts_them() {
        // Given
        let text = "# a\nb\n\n1. c\n\n   > d\n   e\n\n   ```x\n   f\n   ```\n***";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "heading1 0-1 \"a\"",
                "paragraph 1-2 \"b\"",
                "list 1. loose 3-11",
                " item 3-11",
                "  paragraph 3-4 \"c\"",
                "  quote 5-7",
                "   paragraph 5-7 \"d\\n   e\"",
                "  fence \"x\" 8-11 \"f\"",
                "hr 11-12",
            ]
        );
    }
}
