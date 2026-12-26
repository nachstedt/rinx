//! The syntax tree of a document's blocks.
//!
//! It borrows from the text it was read from and exists only while one
//! document is parsed. A paragraph or heading holds its text as written, whose
//! markup [`crate::parse_inline`] reads.

use std::ops::Range;

use crate::attributes::Attribute;
use crate::definitions::LinkDefinition;
use crate::text::{Slice, Text, ZeroBasedPosition, ZeroBasedSpan};

/// What [`crate::parse`] reads from a text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document<'a> {
    /// The blocks, in the order they are written.
    pub blocks: Vec<Block<'a>>,
    /// Every link definition, wherever it stands, in the order they are
    /// written. Several may have one label:
    /// [`LinkDefinitions::enter`](crate::LinkDefinitions::enter) decides which
    /// counts.
    pub definitions: Vec<LinkDefinition>,
    /// The destination of each link definition that is none because no link may
    /// lead there, such as `javascript:x`, with its angle brackets if it has
    /// any. The definition is the start of a paragraph, whose text may have the
    /// same place among its
    /// [`Inlines::refused_destinations`](crate::Inlines::refused_destinations).
    pub refused_destinations: Vec<ZeroBasedSpan>,
}

/// One block and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block<'a> {
    /// The lines it covers. Those of a quote or list may include blank lines
    /// below it.
    pub lines: Range<usize>,
    /// The column of the first character of its first line that is neither
    /// indentation nor markup of the blocks around it.
    pub column: usize,
    /// What it is.
    pub kind: BlockKind<'a>,
}

impl Block<'_> {
    /// Where its first character stands.
    #[must_use]
    pub const fn start(&self) -> ZeroBasedPosition {
        ZeroBasedPosition {
            line: self.lines.start,
            column: self.column,
        }
    }
}

/// The kinds of blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind<'a> {
    /// Text that is nothing else.
    Paragraph(Text<'a>),
    /// `# text`, or text underlined with `=` or `-`.
    Heading {
        /// How high it is.
        level: HeadingLevel,
        /// Empty for a lone `#`.
        text: Text<'a>,
    },
    /// `---`, `***` or `___`.
    ThematicBreak,
    /// Text indented by four columns, without that indentation.
    IndentedCode(Text<'a>),
    /// Lines between two fences.
    Fence(Fence<'a>),
    /// Math between `$$`.
    Math(MathBlock<'a>),
    /// `{{ name }}`: what stands between its delimiters, without the whitespace
    /// on either side.
    Substitution(Slice<'a>),
    /// Math in an environment of LaTeX.
    Environment(Environment<'a>),
    /// Blocks behind `>`.
    BlockQuote(Vec<Block<'a>>),
    /// The same below a `[!NOTE]` or the like.
    Alert(Alert<'a>),
    /// A bullet or numbered list.
    List(List<'a>),
    /// Terms with their definitions.
    DefinitionList(DefinitionList<'a>),
    /// Lines of raw HTML.
    Html(Text<'a>),
    /// Metadata at the start of the document.
    FrontMatter(FrontMatter<'a>),
    /// Cells between `|`.
    Table(Table<'a>),
    /// `% comment`, one line or several: what stands after each `%`, without
    /// the whitespace at its end.
    Comment(Text<'a>),
    /// `+++ text`: the text without the whitespace around it.
    BlockBreak(Slice<'a>),
    /// `(label)=`: the label as written, which is not empty.
    Target(Slice<'a>),
    /// `{#id .class}`, which says something about the next block beside it that
    /// is no other of its kind. There may be none.
    Attributes(Vec<Attribute>),
    /// `[^label]: text`.
    Footnote(Footnote<'a>),
    /// Everything a quote, list item or footnote holds, unread, because it
    /// nests deeper than [`Options::nesting_left`](crate::Options::nesting_left)
    /// allows. It is the only block in there. markdown-it drops such text silently.
    TooDeep(Text<'a>),
}

/// The level of a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeadingLevel {
    /// `#`, or underlined with `=`.
    One = 1,
    /// `##`, or underlined with `-`.
    Two,
    /// `###`.
    Three,
    /// `####`.
    Four,
    /// `#####`.
    Five,
    /// `######`.
    Six,
}

impl HeadingLevel {
    /// The level of a heading that `signs` times `#` start.
    pub(crate) const fn from_signs(signs: usize) -> Option<Self> {
        match signs {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            4 => Some(Self::Four),
            5 => Some(Self::Five),
            6 => Some(Self::Six),
            _ => None,
        }
    }

    /// Its number, 1 for the highest.
    #[must_use]
    pub const fn number(self) -> u8 {
        self as u8
    }
}

/// Lines between two fences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence<'a> {
    /// The character both fences are made of.
    pub character: FenceCharacter,
    /// The opening fence: three or more of the character.
    pub marker: Slice<'a>,
    /// What stands after it on its line, spaces included.
    pub info: Slice<'a>,
    /// The lines between the fences, each without as much indentation as the
    /// opening fence has.
    pub content: Text<'a>,
    /// The closing fence. `None` when the content ends with the document or
    /// the block around it.
    pub closing: Option<Slice<'a>>,
}

/// What a fence is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceCharacter {
    /// A backtick.
    Backtick,
    /// `~`.
    Tilde,
    /// `:`. What such a fence holds is Markdown unless a directive reads it.
    Colon,
}

/// Math in an environment of LaTeX, such as `align`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment<'a> {
    /// All of it, from `\begin{align}` to `\end{align}`.
    pub content: Text<'a>,
    /// Whether it has a number: its name has no `*`.
    pub is_numbered: bool,
}

/// Math between `$$`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathBlock<'a> {
    /// What stands between the markers, with the indentation of each line but
    /// the first.
    pub content: Text<'a>,
    /// The label behind the closing marker, between its parentheses: not empty,
    /// and as written.
    pub label: Option<Slice<'a>>,
}

/// Metadata between two lines of dashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontMatter<'a> {
    /// The dashes above, three or more.
    pub opening: Slice<'a>,
    /// What stands after them on their line. markdown-it drops it silently.
    pub after_opening: Slice<'a>,
    /// The lines between, as written.
    pub content: Text<'a>,
    /// The dashes or the `...` below. `None` when the metadata stands in a
    /// list item and ends with it.
    pub closing: Option<Slice<'a>>,
}

/// A table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table<'a> {
    /// How the text of each column is aligned, which also says how many
    /// columns there are: at least one.
    pub alignments: Vec<Option<Alignment>>,
    /// The first row, with a cell for each column.
    pub head: TableRow<'a>,
    /// The rows below the line of dashes.
    pub rows: Vec<TableRow<'a>>,
}

/// The side the text of a table's column is aligned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    /// `:--`.
    Left,
    /// `:-:`.
    Center,
    /// `--:`.
    Right,
}

/// One row of a [`Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow<'a> {
    /// The line it stands on, counted from 0.
    pub line: usize,
    /// Its cells. There may be fewer than the table has columns; the others
    /// are empty. They are not made here, because a short text can leave out
    /// very many.
    pub cells: Vec<Text<'a>>,
    /// The cells for which the table has no column. markdown-it drops them
    /// silently.
    pub surplus: Vec<Text<'a>>,
}

/// A quote that says what it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert<'a> {
    /// What it is for.
    pub kind: AlertKind,
    /// Where that is written: `[!NOTE]`, in any case.
    pub marker: Slice<'a>,
    /// What stands below.
    pub blocks: Vec<Block<'a>>,
}

/// The kinds of an [`Alert`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    /// `[!NOTE]`.
    Note,
    /// `[!TIP]`.
    Tip,
    /// `[!IMPORTANT]`.
    Important,
    /// `[!WARNING]`.
    Warning,
    /// `[!CAUTION]`.
    Caution,
}

/// The definition of a footnote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Footnote<'a> {
    /// Its label, between `[^` and `]`.
    pub label: Slice<'a>,
    /// What it holds.
    pub blocks: Vec<Block<'a>>,
}

/// A list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List<'a> {
    /// How its items are marked.
    pub kind: ListKind,
    /// Whether no blank line stands between its items, or between the blocks
    /// in one. The paragraphs directly in the items of a tight list are plain
    /// text rather than paragraphs.
    pub tight: bool,
    /// The items, of which there is at least one.
    pub items: Vec<ListItem<'a>>,
}

/// How the items of a list are marked. An item marked differently starts
/// another list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    /// Bullets.
    Bullet(Bullet),
    /// Numbers.
    Ordered {
        /// The number of the first item. The other items' numbers mean
        /// nothing.
        start: u32,
        /// What stands after the number.
        delimiter: Delimiter,
    },
}

/// What marks the items of a bullet list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bullet {
    /// `-`.
    Dash,
    /// `+`.
    Plus,
    /// `*`.
    Asterisk,
}

impl Bullet {
    /// The bullet as written.
    #[must_use]
    pub const fn as_char(self) -> char {
        match self {
            Self::Dash => '-',
            Self::Plus => '+',
            Self::Asterisk => '*',
        }
    }
}

/// What stands after the number of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delimiter {
    /// `.`.
    Period,
    /// `)`.
    Parenthesis,
}

impl Delimiter {
    /// The delimiter as written.
    #[must_use]
    pub const fn as_char(self) -> char {
        match self {
            Self::Period => '.',
            Self::Parenthesis => ')',
        }
    }
}

/// One item of a [`List`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem<'a> {
    /// The lines it covers, which may include blank lines below it.
    pub lines: Range<usize>,
    /// Its bullet, or its number with the delimiter.
    pub marker: Slice<'a>,
    /// The box to check off at its start, if it has one.
    pub task: Option<Task<'a>>,
    /// What it holds. The first block is a paragraph if there is a `task`,
    /// whose text is without it and may be empty.
    pub blocks: Vec<Block<'a>>,
}

/// What makes an item of a list a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Task<'a> {
    /// `[ ]`, `[x]` or `[X]`.
    pub marker: Slice<'a>,
    /// Whether it is checked off.
    pub is_done: bool,
}

/// Terms with their definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionList<'a> {
    /// Whether the paragraphs directly in the definitions are plain text, as
    /// [`List::tight`] says for those of a list.
    pub tight: bool,
    /// The terms, of which there is at least one.
    pub items: Vec<DefinedTerm<'a>>,
}

/// A term with its definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedTerm<'a> {
    /// The term, one line.
    pub term: Text<'a>,
    /// What stands below, at least one.
    pub definitions: Vec<Definition<'a>>,
}

/// One definition of a [`DefinedTerm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition<'a> {
    /// The lines it covers, which may include blank lines below it.
    pub lines: Range<usize>,
    /// The `:` or `~` before it.
    pub marker: Slice<'a>,
    /// What it holds.
    pub blocks: Vec<Block<'a>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_heading_levels_are_numbered_by_their_signs() {
        // Given
        let signs = [0, 1, 2, 3, 4, 5, 6, 7];

        // When
        let numbers = signs.map(|signs| HeadingLevel::from_signs(signs).map(HeadingLevel::number));

        // Then
        assert_eq!(numbers[1..7], [1, 2, 3, 4, 5, 6].map(Some));
        assert_eq!((numbers[0], numbers[7]), (None, None));
    }

    #[test]
    fn test_as_char_is_what_the_list_was_read_from() {
        // Given
        for marker in ['-', '+', '*', '.', ')'] {
            let number = if ".)".contains(marker) { "1" } else { "" };
            let text = format!("{number}{marker} a");

            // When
            let document = crate::parse(&text, &crate::Options::commonmark(1));

            // Then
            let BlockKind::List(list) = &document.blocks[0].kind else {
                panic!("a list: {document:?}");
            };
            let written = match list.kind {
                ListKind::Bullet(bullet) => bullet.as_char(),
                ListKind::Ordered { delimiter, .. } => delimiter.as_char(),
            };
            assert_eq!(written, marker);
        }
    }

    #[test]
    fn test_start_is_the_first_line_and_the_column() {
        // Given
        let block = Block {
            lines: 3..5,
            column: 2,
            kind: BlockKind::ThematicBreak,
        };

        // When
        let start = block.start();

        // Then
        assert_eq!(start, ZeroBasedPosition { line: 3, column: 2 });
    }
}
