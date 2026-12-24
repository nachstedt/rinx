//! The table of block rules (markdown-it's `parser_block._rules`).

use super::state::State;
use super::{
    blockquote, code, fence, heading, hr, html_block, lheading, list, paragraph, reference,
};
use crate::tree::BlockKind;

/// A block rule, by markdown-it's name for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    Code,
    Fence,
    Blockquote,
    Hr,
    List,
    Reference,
    HtmlBlock,
    Heading,
    Lheading,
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
    pub(super) const ALL: [Self; 10] = [
        Self::Code,
        Self::Fence,
        Self::Blockquote,
        Self::Hr,
        Self::List,
        Self::Reference,
        Self::HtmlBlock,
        Self::Heading,
        Self::Lheading,
        Self::Paragraph,
    ];

    /// Whether a block of this rule may end `interrupted` without a blank
    /// line between them (the rule's `alt`).
    pub(super) const fn can_end(self, interrupted: Interrupted) -> bool {
        match self {
            Self::Fence | Self::Blockquote | Self::Hr => true,
            Self::List | Self::HtmlBlock | Self::Heading => {
                !matches!(interrupted, Interrupted::List)
            }
            Self::Code | Self::Reference | Self::Lheading | Self::Paragraph => false,
        }
    }

    /// Whether a block of this rule that ends `interrupted` starts on `line`
    /// (the rule in `silent` mode). `false` for a rule that ends nothing.
    pub(super) fn starts(self, state: &State, line: usize, interrupted: Interrupted) -> bool {
        match self {
            Self::Fence => fence::starts(state, line),
            Self::Blockquote => blockquote::starts(state, line),
            Self::Hr => hr::starts(state, line),
            Self::List => list::starts(state, line, interrupted),
            Self::HtmlBlock => html_block::ends_paragraph(state, line),
            Self::Heading => heading::starts(state, line),
            Self::Code | Self::Reference | Self::Lheading | Self::Paragraph => false,
        }
    }

    /// Reads a block at the line `start`, which is not blank, and moves
    /// `state.line` below it. The block ends before `end` at the latest.
    pub(super) fn read<'a>(self, state: &mut State<'a>, start: usize, end: usize) -> Read<'a> {
        match self {
            Self::Code => code::read(state, start, end).into(),
            Self::Fence => fence::read(state, start, end).into(),
            Self::Blockquote => blockquote::read(state, start, end).into(),
            Self::Hr => hr::read(state, start).into(),
            Self::List => list::read(state, start, end).into(),
            Self::Reference if reference::read(state, start) => Read::Definition,
            Self::Reference => Read::Nothing,
            Self::HtmlBlock => html_block::read(state, start, end).into(),
            Self::Heading => heading::read(state, start).into(),
            Self::Lheading => lheading::read(state, start, end).into(),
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
        let any = [Rule::Fence, Rule::Blockquote, Rule::Hr];
        let text = [&any[..], &[Rule::List, Rule::HtmlBlock, Rule::Heading]].concat();
        assert_eq!(ending(Interrupted::List), any);
        assert_eq!(ending(Interrupted::Paragraph), text);
        assert_eq!(ending(Interrupted::Reference), text);
        assert_eq!(ending(Interrupted::Blockquote), text);
    }

    #[test]
    fn test_starts_and_read_agree_on_the_rules_that_end_a_paragraph() {
        // Given
        let cases = [
            ("```", Rule::Fence),
            ("> a", Rule::Blockquote),
            ("***", Rule::Hr),
            ("- a", Rule::List),
            ("<div>", Rule::HtmlBlock),
            ("# a", Rule::Heading),
        ];

        for (text, expected) in cases {
            for rule in Rule::ALL {
                // When
                let starts = rule.starts(&state(text), 0, Interrupted::Paragraph);
                let read = rule.read(&mut state(text), 0, 1);

                // Then
                assert_eq!(starts, rule == expected, "{rule:?} on {text}");
                let reads = matches!(read, Read::Block(_));
                let takes_anything = rule == Rule::Paragraph;
                assert_eq!(reads, starts || takes_anything, "{rule:?} on {text}");
            }
        }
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
