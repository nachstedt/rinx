//! Attributes above a block: `{#name .class key=value}` on a line of its own.
//!
//! An id makes a target above the block, as `(name)=` does. The rest is set on
//! the node that the block became, so that the lowering of each kind of block
//! need not know of attributes.

use std::num::NonZeroU32;
use std::ops::Range;

use rinx_ast::{CodeBlock, Directive, Enumerator, EnumeratorSequence, Named, Node, TargetName};
use rinx_markdown::{Attribute, AttributeName, Block, BlockKind, Text, ZeroBasedSpan};

use super::attributes::{Attributes, refuse_attributes};
use super::blocks::Lowering;
use super::glossary::{glossary_of, names_other_class};
use super::inlines::read_markdown_text;
use super::places::span;
use crate::context::ParseCtx;
use crate::directives::{emphasized_lines, read_fence_marker};
use crate::inline::{SourceMap, shown_nodes};

/// What a glossary is called in a message about its attributes.
const GLOSSARY: &str = "a glossary";

/// The lines of the attributes that `blocks` start with and of the block below,
/// which they are for.
pub(super) fn lines_with_attributes(blocks: &[Block]) -> Range<usize> {
    let is_below = |block: &&Block| !matches!(block.kind, BlockKind::Attributes(_));
    let below = blocks.iter().find(is_below).or(blocks.last());
    let start = blocks.first().map_or(0, |first| first.lines.start);
    start..below.map_or(start, |below| below.lines.end)
}

/// What `block` is called that no attribute has an effect on, or `None` for one
/// that takes some.
fn refusing(block: &Block) -> Option<&'static str> {
    Some(match &block.kind {
        // Not asked for: a paragraph has its own `attributed_paragraph`.
        BlockKind::Paragraph(_)
        | BlockKind::Heading { .. }
        | BlockKind::IndentedCode(_)
        | BlockKind::BlockQuote(_)
        | BlockKind::List(_)
        | BlockKind::DefinitionList(_)
        | BlockKind::Table(_) => return None,
        BlockKind::Fence(fence) => {
            read_fence_marker(&fence.info)?;
            "a directive, which has options such as `:class:` and `:name:`"
        }
        BlockKind::ThematicBreak => "a transition",
        BlockKind::Math(_) | BlockKind::Environment(_) => "a formula",
        BlockKind::Html(_) => "HTML",
        BlockKind::Comment(_) => "a comment",
        BlockKind::BlockBreak(_) => "a block break",
        BlockKind::Target(_) => "a label",
        BlockKind::Substitution(_) => "a substitution",
        BlockKind::Alert(_) => "an alert",
        BlockKind::Footnote(_) => "a footnote",
        BlockKind::FrontMatter(_) | BlockKind::Attributes(_) | BlockKind::TooDeep(_) => {
            "what follows"
        }
    })
}

impl Lowering<'_, '_> {
    /// The nodes that `block`, a paragraph of `text`, becomes with the
    /// `attributes` written above it. A directive that a substitution stands for
    /// splits it: each part has the classes, and the name leads to the first
    /// node, whichever that is.
    pub(super) fn attributed_paragraph(
        &mut self,
        block: &Block,
        text: &Text,
        attributes: &[&Attribute],
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let mut paragraph = self.paragraphs(text, ctx);
        let place = |written: ZeroBasedSpan| span(written, ctx);
        let given = attributes.iter().copied();
        let own = Attributes::new(given.clone(), &place, self.state);
        let mut classes = given.filter(|it| matches!(it.name, AttributeName::Class));
        let element = if paragraph.has_parts() {
            let written = classes.next().and_then(|first| place(first.span));
            self.set_classes(&mut paragraph, &own.classes, written);
            "a paragraph"
        } else {
            let element = "a paragraph of directives alone";
            refuse_attributes(classes, element, &place, self.state);
            element
        };
        let mut nodes = paragraph.nodes;
        self.place_block(block, &mut nodes, ctx);
        if let Some(name) = own.target(ctx) {
            nodes.insert(0, target_at(name, attributes, ctx));
        }
        own.finish(element);
        nodes
    }

    /// Gives `nodes`, which `block`, no paragraph, became, the `attributes` written above it.
    pub(super) fn attribute_block(
        &mut self,
        block: &Block,
        attributes: &[&Attribute],
        nodes: &mut Vec<Node>,
        ctx: &ParseCtx<'_>,
    ) {
        let place = |written: ZeroBasedSpan| span(written, ctx);
        let given = attributes.iter().copied();
        if let Some(element) = refusing(block) {
            refuse_attributes(given, element, &place, self.state);
            return;
        }
        let Some(node) = nodes.iter_mut().find(|node| takes_attributes(node)) else {
            refuse_attributes(given, "what became of this block", &place, self.state);
            return;
        };
        let mut own = Attributes::new(given.clone(), &place, self.state);
        let element = if let Some(glossary) = glossary_of(node, &own.classes) {
            *node = glossary;
            refuse_attributes(
                given.filter(|it| names_other_class(it)),
                GLOSSARY,
                &place,
                self.state,
            );
            GLOSSARY
        } else {
            set_attributes(node, &mut own, ctx)
        };
        if let Some(name) = own.target(ctx) {
            nodes.insert(0, target_at(name, attributes, ctx));
        }
        own.finish(element);
    }

    /// Reports the `attributes` that nothing stands below.
    pub(super) fn attribute_nothing(&self, attributes: &[&Attribute], ctx: &ParseCtx<'_>) {
        let place = |written: ZeroBasedSpan| span(written, ctx);
        let given = attributes.iter().copied();
        refuse_attributes(given, "anything, as no block follows", &place, self.state);
    }
}

/// The target called `name`, which `attributes` make.
fn target_at(name: Named<TargetName>, attributes: &[&Attribute], ctx: &ParseCtx<'_>) -> Node {
    let written = attributes.first().zip(attributes.last());
    let written = written.map(|(first, last)| ZeroBasedSpan {
        start: first.span.start,
        end: last.span.end,
    });
    let extent = written.and_then(|written| span(written, ctx));
    Node::Target {
        name,
        destination: None,
        block: ctx.record_block_lines(extent),
    }
}

/// Whether `node` is one that a block with attributes becomes.
const fn takes_attributes(node: &Node) -> bool {
    matches!(
        node,
        Node::Heading { .. }
            | Node::BlockQuote { .. }
            | Node::BulletList { .. }
            | Node::EnumeratedList { .. }
            | Node::DefinitionList { .. }
            | Node::Table { .. }
            | Node::Directive {
                directive: Directive::CodeBlock(_)
                    | Directive::Rubric(_)
                    | Directive::Container { .. },
                ..
            }
    )
}

/// Sets what `own` say of `node`, which [`takes_attributes`], and gives what the
/// node is called.
fn set_attributes(node: &mut Node, own: &mut Attributes<'_>, ctx: &ParseCtx<'_>) -> &'static str {
    let new = std::mem::take(&mut own.classes);
    let (classes, element) = match node {
        Node::Heading { classes, .. } => (classes, "a heading"),
        Node::BulletList { classes, .. } => (classes, "a list with bullets"),
        Node::DefinitionList { classes, .. } => (classes, "a list of definitions"),
        Node::Table { classes, .. } => (classes, "a table"),
        Node::EnumeratedList { start, classes, .. } => {
            *start = enumerator(*start, own);
            (classes, "a numbered list")
        }
        Node::BlockQuote {
            attribution,
            classes,
            ..
        } => {
            if let Some(written) = own.take(&["attribution"]) {
                *attribution = Some(read_attribution(written, ctx));
            }
            (classes, "a quote")
        }
        Node::Directive { directive, .. } => match directive {
            Directive::CodeBlock(code) => {
                set_lines(code, own);
                (&mut code.classes, "code")
            }
            Directive::Rubric(rubric) => (&mut rubric.classes, "a heading"),
            Directive::Container { classes, .. } => {
                // As in MyST-Parser: the name behind the colons comes last.
                classes.splice(..0, new);
                return "a fence of colons";
            }
            _ => return "a directive",
        },
        _ => return "what follows",
    };
    classes.extend(new);
    element
}

/// Sets what `own` say of the lines of `code`: the number of the first one, by
/// which all get one, and those that are emphasized.
fn set_lines(code: &mut CodeBlock, own: &mut Attributes<'_>) {
    let start = own.read(&["lineno-start"], "a number from 1", |start| {
        start.trim().parse::<NonZeroU32>().ok()
    });
    if start.is_some() {
        code.linenos = true;
        code.lineno_start = start;
    }
    if let Some(written) = own.take(&["emphasize-lines"]) {
        let count = code.content.lines().count();
        let mut wrong = Vec::new();
        code.emphasize_lines =
            emphasized_lines(&written.value, count, |message| wrong.push(message));
        for message in wrong {
            own.report_value(written, &message);
        }
    }
}

/// The enumerator of a list that has `written`, as `own` change it.
fn enumerator(written: Enumerator, own: &mut Attributes<'_>) -> Enumerator {
    let start = own.read(&["start"], "a number", |start| start.trim().parse().ok());
    let start = start.unwrap_or_else(|| written.ordinal());
    let numbered = Enumerator::arabic(written.format(), start);
    let takes = "`decimal`, `lower-alpha`, `upper-alpha`, `lower-roman` or `upper-roman`, \
                 which can write the number the list starts at";
    let styled = own.read(&["style"], takes, |style| {
        Enumerator::new(sequence(style)?, written.format(), start).ok()
    });
    styled.unwrap_or(numbered)
}

/// What the `style` of a list counts in, by its name in CSS.
fn sequence(style: &str) -> Option<EnumeratorSequence> {
    Some(match style {
        "decimal" => EnumeratorSequence::Arabic,
        "lower-alpha" => EnumeratorSequence::LowerAlpha,
        "upper-alpha" => EnumeratorSequence::UpperAlpha,
        "lower-roman" => EnumeratorSequence::LowerRoman,
        "upper-roman" => EnumeratorSequence::UpperRoman,
        _ => return None,
    })
}

/// The markup of the `written` attribution of a quote.
fn read_attribution(written: &Attribute, ctx: &ParseCtx<'_>) -> Vec<rinx_ast::InlineNode> {
    let at = written.value_span.start;
    let map = SourceMap::single_line(&written.value, at.line, at.column);
    shown_nodes(read_markdown_text(&written.value, &map, ctx), ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::EnumeratorFormat;
    use rinx_markdown::{Feature, Options};

    use super::super::state::MarkdownState;

    /// The blocks of `text`, read with attributes above blocks.
    fn with_blocks<T>(text: &str, use_them: impl FnOnce(&[Block]) -> T) -> T {
        let mut options = Options::myst(100);
        options.syntax = options.syntax.with(Feature::BlockAttributes);
        use_them(&rinx_markdown::parse(text, &options).blocks)
    }

    /// The attributes that `text` starts with.
    fn with_attributes<T>(text: &str, use_them: impl FnOnce(&[&Attribute]) -> T) -> T {
        with_blocks(text, |blocks| match &blocks[0].kind {
            BlockKind::Attributes(attributes) => use_them(&attributes.iter().collect::<Vec<_>>()),
            kind => panic!("attributes: {kind:?}"),
        })
    }

    #[test]
    fn test_lines_with_attributes_reach_to_the_end_of_the_block_below() {
        for (text, expected) in [
            ("{.a}\n{.b}\n\nc\nd\n\ne\n", 0..5),
            ("{.a}\n\n{.b}\n", 0..3),
        ] {
            // Given / When
            let lines = with_blocks(text, lines_with_attributes);

            // Then
            assert_eq!(lines, expected, "{text}");
        }
        assert_eq!(lines_with_attributes(&[]), 0..0);
    }

    #[test]
    fn test_refusing_names_what_takes_no_attributes() {
        for (text, expected) in [
            ("a\n", None),
            ("```a\n```\n", None),
            ("***\n", Some("a transition")),
            ("% a\n", Some("a comment")),
            ("(a)=\n", Some("a label")),
        ] {
            // Given / When
            let refused = with_blocks(text, |blocks| refusing(&blocks[0]));

            // Then
            assert_eq!(refused, expected, "{text}");
        }
        let directive = with_blocks("```{a}\n```\n", |blocks| refusing(&blocks[0]));
        assert!(directive.is_some_and(|it| it.contains(":class:")));
    }

    #[test]
    fn test_target_at_leads_to_the_block_below() {
        // Given
        let name = || Named::unplaced(TargetName::new("b"));
        let expected = Node::Target {
            name: name(),
            destination: None,
            block: None,
        };

        // When — in a text whose lines are not recorded
        let ctx = ParseCtx::default();
        let node = with_attributes("{.a #b}\n", |attributes| {
            target_at(name(), attributes, &ctx)
        });

        // Then
        assert_eq!(node, expected);
    }

    #[test]
    fn test_enumerator_keeps_what_the_attributes_do_not_say() {
        // Given
        let written = Enumerator::arabic(EnumeratorFormat::Period, 3);
        let read = |text: &str| {
            let state = MarkdownState::default();
            let place = |_: ZeroBasedSpan| None;
            let read = with_attributes(text, |attributes| {
                let given = attributes.iter().copied();
                enumerator(written, &mut Attributes::new(given, &place, &state))
            });
            (read, state.take_reports().len())
        };

        // When / Then
        assert_eq!(read("{.a}\n"), (written, 0));
        assert_eq!(read("{start=x}\n"), (written, 1));
        assert_eq!(
            read("{start=5}\n"),
            (Enumerator::arabic(EnumeratorFormat::Period, 5), 0)
        );
    }

    #[test]
    fn test_sequence_knows_the_styles_docutils_writes() {
        // Given / When / Then
        assert_eq!(
            sequence("lower-roman"),
            Some(EnumeratorSequence::LowerRoman)
        );
        assert_eq!(sequence("decimal"), Some(EnumeratorSequence::Arabic));
        assert_eq!(sequence("square"), None);
    }
}
