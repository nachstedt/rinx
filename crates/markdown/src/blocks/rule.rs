//! The table of block rules (markdown-it's `parser_block._rules`).

use super::state::State;
use super::{
    amsmath, attributes, block_break, blockquote, code, deflist, fence, footnote_def, front_matter,
    heading, hr, html_block, lheading, line_comment, list, math_block, paragraph, reference,
    substitution, table, target,
};
use crate::options::{Feature, Syntax};
use crate::tree::{BlockKind, FenceCharacter};

use FenceCharacter::{Backtick, Colon, Tilde};

/// A block rule, by markdown-it's name for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    FrontMatter,
    Table,
    Code,
    Substitution,
    MathBlock,
    ColonFence,
    Attributes,
    Fence,
    LineComment,
    AmsMath,
    Blockquote,
    BlockBreak,
    Target,
    Hr,
    List,
    FootnoteDef,
    Reference,
    HtmlBlock,
    Heading,
    Lheading,
    Deflist,
    Paragraph,
}

/// A block that lines go on with until another block starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Interrupted {
    Paragraph,
    /// A link definition.
    Reference,
    /// A quote, by a line without `>`.
    Blockquote,
    /// A list, between two items.
    List,
    /// The rows of a table.
    Table,
}

/// What a rule read.
#[derive(Debug)]
pub(super) enum Read<'a> {
    /// Another rule is to read the line.
    Nothing,
    Block(BlockKind<'a>),
    /// A link definition, which is no block.
    Definition,
}

impl<'a> From<Option<BlockKind<'a>>> for Read<'a> {
    fn from(kind: Option<BlockKind<'a>>) -> Self {
        kind.map_or(Self::Nothing, Self::Block)
    }
}

impl Rule {
    /// The rules, in the order they are tried.
    const ALL: [Self; 22] = [
        Self::FrontMatter,
        Self::Table,
        Self::Code,
        Self::Substitution,
        Self::MathBlock,
        Self::ColonFence,
        Self::Attributes,
        Self::Fence,
        Self::LineComment,
        Self::AmsMath,
        Self::Blockquote,
        Self::BlockBreak,
        Self::Target,
        Self::Hr,
        Self::List,
        Self::FootnoteDef,
        Self::Reference,
        Self::HtmlBlock,
        Self::Heading,
        Self::Lheading,
        Self::Deflist,
        Self::Paragraph,
    ];

    /// The rules that read `syntax`, in the order they are tried.
    pub(super) fn all_in(syntax: Syntax) -> Vec<Self> {
        let is_read = |rule: &Self| rule.feature().is_none_or(|it| syntax.has(it));
        Self::ALL.into_iter().filter(is_read).collect()
    }

    /// What the rule reads, which nothing turns off for a paragraph.
    const fn feature(self) -> Option<Feature> {
        Some(match self {
            Self::FrontMatter => Feature::FrontMatter,
            Self::Table => Feature::Table,
            Self::Code => Feature::IndentedCode,
            Self::Substitution => Feature::SubstitutionBlock,
            Self::MathBlock => Feature::MathBlock,
            Self::ColonFence => Feature::ColonFence,
            Self::Attributes => Feature::BlockAttributes,
            Self::Fence => Feature::Fence,
            Self::LineComment => Feature::LineComment,
            Self::AmsMath => Feature::AmsMath,
            Self::Blockquote => Feature::BlockQuote,
            Self::BlockBreak => Feature::BlockBreak,
            Self::Target => Feature::Target,
            Self::Hr => Feature::ThematicBreak,
            Self::List => Feature::List,
            Self::FootnoteDef => Feature::Footnote,
            Self::Reference => Feature::LinkDefinition,
            Self::HtmlBlock => Feature::HtmlBlock,
            Self::Heading => Feature::Heading,
            Self::Lheading => Feature::UnderlinedHeading,
            Self::Deflist => Feature::DefinitionList,
            Self::Paragraph => return None,
        })
    }

    /// Whether a block of this rule may end `interrupted` without a blank
    /// line between them (the rule's `alt`). What ends a quote ends the rows
    /// of a table.
    pub(super) const fn can_end(self, interrupted: Interrupted) -> bool {
        match self {
            Self::ColonFence
            | Self::Fence
            | Self::Blockquote
            | Self::Hr
            | Self::LineComment
            | Self::AmsMath
            | Self::BlockBreak
            | Self::Target => true,
            Self::List | Self::HtmlBlock | Self::Heading | Self::Deflist => {
                !matches!(interrupted, Interrupted::List)
            }
            Self::Table | Self::FootnoteDef => {
                matches!(interrupted, Interrupted::Paragraph | Interrupted::Reference)
            }
            // Front matter may in markdown-it, but nothing stands above it.
            Self::FrontMatter
            | Self::Code
            | Self::Substitution
            | Self::MathBlock
            | Self::Attributes
            | Self::Reference
            | Self::Lheading
            | Self::Paragraph => false,
        }
    }

    /// Whether a line on which a block of this rule starts may have `first` as
    /// its first byte after the indentation. Asking this saves asking most
    /// rules about most lines, as nearly all start with a letter.
    pub(super) const fn can_start_with(self, first: u8) -> bool {
        match self {
            Self::FrontMatter => first == b'-',
            Self::MathBlock => first == b'$',
            Self::ColonFence => first == b':',
            Self::Attributes => first == b'{',
            Self::Fence => matches!(first, b'`' | b'~'),
            Self::LineComment => first == b'%',
            Self::AmsMath => first == b'\\',
            Self::Blockquote => first == b'>',
            Self::BlockBreak => first == b'+',
            // Whitespace that is no indentation may stand before the `(`.
            Self::Target => first == b'(' || !first.is_ascii_graphic(),
            Self::Hr => matches!(first, b'*' | b'-' | b'_'),
            Self::List => matches!(first, b'*' | b'-' | b'+' | b'0'..=b'9'),
            Self::FootnoteDef | Self::Reference => first == b'[',
            Self::HtmlBlock => first == b'<',
            Self::Heading => first == b'#',
            // What makes these is the line below, or the indentation.
            // The delimiter of a substitution may be any character.
            Self::Table
            | Self::Code
            | Self::Lheading
            | Self::Deflist
            | Self::Paragraph
            | Self::Substitution => true,
        }
    }

    /// Whether a block of this rule that ends `interrupted` starts on `line`
    /// (the rule in `silent` mode). `false` for a rule that ends nothing.
    pub(super) fn starts(self, state: &State, line: usize, interrupted: Interrupted) -> bool {
        match self {
            Self::Table => table::starts(state, line),
            Self::ColonFence => fence::starts(state, line, &[Colon]),
            Self::Fence => fence::starts(state, line, &[Backtick, Tilde]),
            Self::LineComment => line_comment::starts(state, line),
            Self::AmsMath => amsmath::starts(state, line),
            Self::Blockquote => blockquote::starts(state, line),
            Self::BlockBreak => block_break::starts(state, line),
            Self::Target => target::starts(state, line),
            Self::Hr => hr::starts(state, line),
            Self::List => list::starts(state, line, interrupted),
            Self::FootnoteDef => footnote_def::starts(state, line),
            Self::HtmlBlock => html_block::ends_paragraph(state, line),
            Self::Heading => heading::starts(state, line),
            Self::Deflist => deflist::starts(state, line),
            Self::FrontMatter
            | Self::Code
            | Self::Substitution
            | Self::MathBlock
            | Self::Attributes
            | Self::Reference
            | Self::Lheading
            | Self::Paragraph => false,
        }
    }

    /// Reads a block at the line `start`, which is not blank, and moves
    /// `state.line` below it. The block ends before `end` at the latest.
    pub(super) fn read<'a>(self, state: &mut State<'a>, start: usize, end: usize) -> Read<'a> {
        match self {
            Self::FrontMatter => front_matter::read(state, start, end).into(),
            Self::Table => table::read(state, start, end).into(),
            Self::Code => code::read(state, start, end).into(),
            Self::Substitution => substitution::read(state, start).into(),
            Self::MathBlock => math_block::read(state, start, end).into(),
            Self::ColonFence => fence::read(state, start, end, &[Colon]).into(),
            Self::Attributes => attributes::read(state, start).into(),
            Self::Fence => fence::read(state, start, end, &[Backtick, Tilde]).into(),
            Self::LineComment => line_comment::read(state, start, end).into(),
            Self::AmsMath => amsmath::read(state, start, end).into(),
            Self::Blockquote => blockquote::read(state, start, end).into(),
            Self::BlockBreak => block_break::read(state, start).into(),
            Self::Target => target::read(state, start).into(),
            Self::Hr => hr::read(state, start).into(),
            Self::List => list::read(state, start, end).into(),
            Self::FootnoteDef => footnote_def::read(state, start, end).into(),
            Self::Reference if reference::read(state, start) => Read::Definition,
            Self::Reference => Read::Nothing,
            Self::HtmlBlock => html_block::read(state, start, end).into(),
            Self::Heading => heading::read(state, start).into(),
            Self::Lheading => lheading::read(state, start, end).into(),
            Self::Deflist => deflist::read(state, start, end).into(),
            Self::Paragraph => Read::Block(paragraph::read(state, start)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::state;

    #[test]
    fn test_read_from_an_option() {
        // Given / When / Then
        assert!(matches!(Read::from(None), Read::Nothing));
        let block = Read::from(Some(BlockKind::ThematicBreak));
        assert!(matches!(block, Read::Block(BlockKind::ThematicBreak)));
    }

    #[test]
    fn test_can_end_follows_the_table_of_markdown_it() {
        // Given
        let ending = |interrupted| {
            let rules = Rule::ALL.into_iter();
            rules
                .filter(|rule| rule.can_end(interrupted))
                .collect::<Vec<_>>()
        };

        // When / Then
        let any = [
            Rule::ColonFence,
            Rule::Fence,
            Rule::LineComment,
            Rule::AmsMath,
            Rule::Blockquote,
            Rule::BlockBreak,
            Rule::Target,
            Rule::Hr,
        ];
        let blocks = [
            &any[..],
            &[Rule::List, Rule::HtmlBlock, Rule::Heading, Rule::Deflist],
        ]
        .concat();
        assert_eq!(ending(Interrupted::List), any);
        assert_eq!(ending(Interrupted::Blockquote), blocks);
        assert_eq!(ending(Interrupted::Table), blocks);
        for text in [Interrupted::Paragraph, Interrupted::Reference] {
            let mut found = ending(text);
            found.retain(|rule| !matches!(rule, Rule::Table | Rule::FootnoteDef));
            assert_eq!(found, blocks);
            assert_eq!(ending(text).len(), blocks.len() + 2);
        }
    }

    #[test]
    fn test_all_in_a_syntax_leaves_out_what_it_lacks() {
        // Given / When / Then
        assert_eq!(Rule::all_in(Syntax::NONE), [Rule::Paragraph]);
        assert_eq!(Rule::all_in(Syntax::COMMONMARK).len(), 10);
        let all = Syntax::from_iter(Feature::ALL);
        assert_eq!(Rule::all_in(all), Rule::ALL);
        assert_eq!(
            Rule::all_in(all.without(Feature::FrontMatter)),
            Rule::ALL[1..]
        );
    }

    #[test]
    fn test_starts_and_read_agree_on_the_rules_that_end_a_paragraph() {
        // Given
        let cases = [
            ("a|b\n-|-", Rule::Table),
            (":::", Rule::ColonFence),
            ("```", Rule::Fence),
            ("% a", Rule::LineComment),
            ("\\begin{align}\n\\end{align}", Rule::AmsMath),
            ("> a", Rule::Blockquote),
            ("+++", Rule::BlockBreak),
            ("(a)=", Rule::Target),
            ("***", Rule::Hr),
            ("- a", Rule::List),
            ("[^a]: b", Rule::FootnoteDef),
            ("<div>", Rule::HtmlBlock),
            ("# a", Rule::Heading),
        ];

        for (text, expected) in cases {
            for rule in Rule::ALL {
                // When
                let starts = rule.starts(&state(text), 0, Interrupted::Paragraph);
                let read = rule.read(&mut state(text), 0, text.lines().count());

                // Then
                assert_eq!(starts, rule == expected, "{rule:?} on {text}");
                let reads = matches!(read, Read::Block(_));
                let takes_anything = rule == Rule::Paragraph;
                assert_eq!(reads, starts || takes_anything, "{rule:?} on {text}");
            }
        }
    }

    #[test]
    fn test_can_start_with_leaves_out_no_block() {
        // Given — every first character there is one for, before all that a
        // block may go on with
        let rest = [
            "",
            "a",
            "``",
            "$$$",
            "~~",
            "::",
            "--",
            "**",
            "__",
            "++",
            "{a}}",
            ".a}",
            "a)=",
            "(a)=",
            " a",
            ". a",
            ") a",
            "^a]: b",
            "a]: b",
            "div>",
            "!-- a",
            "a|b\n-|-",
            "\n=",
            "\n-",
            "\n-|-",
            "\n: a",
            "begin{align}\\end{align}",
            "--\n---",
            "- --\n  ---",
        ];
        let spaces = ['\u{85}', '\u{a0}', '\u{2003}', '\u{3000}', 'é', '€', '😀'];
        let characters = (1..=127).map(char::from).chain(spaces);
        let interrupted = [Interrupted::Paragraph, Interrupted::List];
        let mut seen = Vec::new();

        for first in characters.filter(|first| !" \t\n".contains(*first)) {
            for text in rest.map(|rest| format!("{first}{rest}")) {
                for rule in Rule::ALL {
                    // When
                    let byte = text.as_bytes()[0];
                    let starts = interrupted.map(|it| rule.starts(&state(&text), 0, it));
                    let read = rule.read(&mut state(&text), 0, text.lines().count());

                    // Then
                    let is_one = starts.contains(&true) || !matches!(read, Read::Nothing);
                    assert!(!is_one || rule.can_start_with(byte), "{rule:?} on {text:?}");
                    if is_one && !seen.contains(&rule) {
                        seen.push(rule);
                    }
                }
            }
        }
        // A rule that none of the texts is for is not tested; code is indented.
        let unseen = Rule::ALL.into_iter().filter(|rule| !seen.contains(rule));
        assert_eq!(unseen.collect::<Vec<_>>(), [Rule::Code]);
    }

    #[test]
    fn test_read_of_a_definition_is_no_block() {
        // Given
        let mut state = state("[a]: b");

        // When
        let read = Rule::Reference.read(&mut state, 0, 1);

        // Then
        assert!(matches!(read, Read::Definition));
        assert_eq!((state.line, state.definitions.len()), (1, 1));
    }
}
