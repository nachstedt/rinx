//! The blocks of a text, one after the other.

use std::collections::BTreeSet;
use std::ops::Range;

use rinx_ast::{
    BlockKind as SyntaxBlockKind, Diagnostic, DiagnosticCode, InlineNode, MAX_INLINE_NESTING, Node,
    Position, Span, TokenKind, TokenModifier, TokenModifiers,
};
use rinx_markdown::{
    Block, BlockKind, Document, Feature, Fence, FenceCharacter, Inlines, LinkDefinitions, Options,
    Text, ZeroBasedPosition, ZeroBasedSpan,
};

use super::block_attributes::lines_with_attributes;
use super::inlines::{lower_markup, read_markup};
use super::links::refused_destination;
use super::page_head::{PageHead, read_page_head};
use super::places::{SourceLines, span};
use super::state::MarkdownState;
use super::targets::target;
use super::transitions::{MISPLACED_LAST, misplaced_after};
use crate::blocks::{PendingNoqa, refuse_deep_source};
use crate::context::{ParseCtx, SectionTitles};
use crate::diagnostics::Diagnostics;
use crate::directives::{FenceMarker, read_bare_fence_marker, read_fence_marker};
use crate::document_head::DocumentHead;
use crate::front_matter::{YamlError, YamlNode};
use crate::inline::shown_nodes;
use crate::section_levels::SectionLevels;

/// Parses `lines` as Markdown blocks, in document order: what
/// [`parse_blocks`](crate::blocks::parse_blocks) does for a text in that
/// format, which has counted the level these blocks are at.
pub(crate) fn parse_markdown_blocks(
    lines: &[&str],
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let Some(state) = ctx.markdown_state() else {
        let state = MarkdownState::default();
        let ctx = ctx.with_markdown_state(&state);
        return parse_markdown_blocks(lines, section_levels, diagnostics, &ctx);
    };
    let mut text = lines.join("\n");
    text.push('\n');
    let text = rinx_markdown::normalize(&text);
    let options = block_options(ctx);
    let mut document = rinx_markdown::parse(&text, &options);
    let PageHead {
        yaml,
        config,
        faults,
    } = read_page_head(&document.blocks, ctx);
    if let Some(config) = &config {
        state.set_page_config(config);
    }
    let page_ctx = config.as_ref().map(|config| ctx.with_page_myst(config));
    let ctx = page_ctx.as_ref().unwrap_or(ctx);
    let own_options = block_options(ctx);
    if own_options != options {
        document = rinx_markdown::parse(&text, &own_options);
    }
    let Document {
        blocks,
        definitions,
        refused_destinations,
    } = document;

    for destination in &refused_destinations {
        diagnostics.push(refused_destination(span(*destination, ctx)));
    }
    let definition_lines = definitions
        .iter()
        .map(|definition| definition.label_span.start.line)
        .collect();
    for definition in definitions {
        ctx.record_token(
            TokenKind::Reference,
            TokenModifiers::NONE.with(TokenModifier::Declaration),
            span(definition.label_span, ctx),
        );
        let destination = span(definition.destination_span, ctx);
        if let Some(repeated) = state.enter(definition, destination) {
            // A substitution used twice defines the same twice.
            let counts = state.definitions();
            let is_same = counts.get(&repeated.label).is_some_and(|counted| {
                (&counted.destination, &counted.title) == (&repeated.destination, &repeated.title)
            });
            if is_same && ctx.open_substitution().is_some() {
                continue;
            }
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::LinkDuplicateDefinition,
                "a link definition above has the same label; that one counts",
                span(repeated.label_span, ctx),
            ));
        }
    }
    let mut lowering = Lowering {
        lines: SourceLines::new(&text),
        definitions: state.definitions(),
        definition_lines,
        reported_destinations: refused_destinations.iter().map(|at| at.start).collect(),
        front_matter: yaml,
        state,
        section_levels,
        diagnostics,
    };
    for fault in faults {
        lowering.report(fault, ctx);
    }
    lowering.blocks(&blocks, lines.len(), ctx)
}

/// Whether `node`, which `block` became, is a quote with nothing in it, such as
/// one of a link definition alone or of an empty substitution. As with Sphinx (`HandleCodeBlocks`), the page has none; one
/// that holds such a quote is drawn.
///
/// Sphinx removes it last, so a transition below it is not at the start.
fn is_empty_quote(block: &Block, node: &Node) -> bool {
    let BlockKind::BlockQuote(blocks) = &block.kind else {
        return false;
    };
    let is_substitution = |block: &Block| matches!(block.kind, BlockKind::Substitution(_));
    blocks.iter().all(is_substitution)
        && matches!(node, Node::BlockQuote { content, .. } if content.is_empty())
}

/// `nodes` without those at the places in `left_out`, which are in order.
fn without(mut nodes: Vec<Node>, left_out: &[usize]) -> Vec<Node> {
    let mut left_out = left_out.iter().peekable();
    let mut index = 0;
    nodes.retain(|_| {
        let is_left_out = left_out.next_if_eq(&&index).is_some();
        index += 1;
        !is_left_out
    });
    nodes
}

/// Places those of `nodes` at `extent` that have no place yet.
pub(super) fn place_all(nodes: &mut [Node], extent: Option<Span>, ctx: &ParseCtx<'_>) {
    for slot in nodes.iter_mut().filter_map(Node::block_mut) {
        if slot.is_none() {
            *slot = ctx.record_block_lines(extent);
        }
    }
}

/// The fence `block` is and what it names, when that is a directive.
///
/// A fence of colons needs the braces, whatever `fence_as_directive` names.
fn directive_of<'b, 't>(
    block: &'b Block<'t>,
    ctx: &ParseCtx<'_>,
) -> Option<(&'b Fence<'t>, FenceMarker<'t>)> {
    let BlockKind::Fence(fence) = &block.kind else {
        return None;
    };
    let bare = || {
        let names = &ctx.myst_config().fence_as_directive;
        let is_code = fence.character != FenceCharacter::Colon;
        is_code.then(|| read_bare_fence_marker(&fence.info, names))?
    };
    let marker = read_fence_marker(&fence.info).or_else(bare)?;
    Some((fence, marker))
}

/// How the text of `ctx` is read.
fn block_options(ctx: &ParseCtx<'_>) -> Options {
    let at_head = ctx.document_head().is_some_and(DocumentHead::is_open);
    let syntax = ctx.myst_config().syntax();
    Options {
        nesting_left: ctx.nesting_left(),
        syntax: if at_head {
            syntax
        } else {
            syntax.without(Feature::FrontMatter)
        },
        substitution: ctx.myst_config().sub_delimiters,
    }
}

/// One text being lowered.
///
/// Its methods take the context of the block they lower, whose lines and
/// columns stay those of the text: entering a quote changes what may stand
/// there, but moves nothing.
pub(super) struct Lowering<'t, 'd> {
    pub(super) lines: SourceLines<'t>,
    /// The definitions known once the text's own were entered, which all of
    /// its links are read against.
    definitions: LinkDefinitions,
    /// The lines the text's own definitions start on, which are no blocks.
    definition_lines: BTreeSet<usize>,
    /// Where the destinations stand that were reported with the text's
    /// definitions. The paragraph such a line belongs to may hold one again.
    pub(super) reported_destinations: BTreeSet<ZeroBasedPosition>,
    /// What the front matter says, until it is lowered.
    pub(super) front_matter: Option<Result<YamlNode, YamlError>>,
    pub(super) state: &'t MarkdownState,
    pub(super) section_levels: &'d mut SectionLevels,
    pub(super) diagnostics: &'d mut Diagnostics,
}

/// Whether an editor may fold `block` without there being another name for it.
fn is_region(block: &Block) -> bool {
    match &block.kind {
        BlockKind::Fence(fence) => fence.character == FenceCharacter::Colon,
        BlockKind::FrontMatter(_)
        | BlockKind::BlockQuote(_)
        | BlockKind::Alert(_)
        | BlockKind::Html(_) => true,
        _ => false,
    }
}

/// Where the first character of `block` stands.
fn first_character(block: &Block, ctx: &ParseCtx<'_>) -> Option<Position> {
    let start = block.start();
    Some(span(ZeroBasedSpan { start, end: start }, ctx)?.start)
}

impl Lowering<'_, '_> {
    /// `blocks`, which stand directly below each other in a container that
    /// ends before line `end`.
    fn blocks(&mut self, blocks: &[Block], end: usize, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let mut nodes = Vec::with_capacity(blocks.len());
        let mut empty_quotes = Vec::new();
        let mut noqa = PendingNoqa::default();
        let mut attributes = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            if let BlockKind::Attributes(group) = &block.kind {
                if attributes.is_empty() {
                    let lines = lines_with_attributes(&blocks[index..]);
                    let first = first_character(block, ctx);
                    noqa.resolve_from(first, lines, self.diagnostics, ctx);
                }
                attributes.extend(group);
                continue;
            }
            let above = nodes.len();
            if let BlockKind::Comment(text) = &block.kind {
                self.read_noqa(text, &mut noqa, ctx);
                let next = blocks.get(index + 1).map_or(end, |next| next.lines.start);
                self.resolve_onto_definition(block.lines.end..next, &mut noqa, ctx);
            } else if !matches!(block.kind, BlockKind::BlockBreak(_))
                // Nothing goes between a block and the attributes above it.
                && (attributes.is_empty() || !noqa.is_empty())
            {
                let first = first_character(block, ctx);
                noqa.resolve_from(first, block.lines.clone(), self.diagnostics, ctx);
            }
            if matches!(block.kind, BlockKind::ThematicBreak) {
                let is_last = index + 1 == blocks.len();
                self.check_transition(block, nodes.last(), is_last, ctx);
            }
            let directive = directive_of(block, ctx);
            if directive.is_none() && is_region(block) {
                let extent = self.lines.extent(block.start(), block.lines.end, ctx);
                ctx.record_block(SyntaxBlockKind::Region, extent);
            }
            let mut own = if let Some((fence, marker)) = directive {
                let options = if marker.is_braced {
                    Vec::new()
                } else {
                    std::mem::take(&mut attributes)
                };
                self.directive(block, fence, marker, &options, ctx)
            } else if let BlockKind::FrontMatter(front_matter) = &block.kind
                && let Some(head) = ctx.document_head()
            {
                self.read_front_matter(block, front_matter, head, ctx)
            } else {
                self.placed_block(block, ctx)
            };
            if !attributes.is_empty() {
                self.attribute_block(block, &attributes, &mut own, ctx);
                attributes.clear();
            }
            nodes.append(&mut own);
            if nodes.last().is_some_and(|node| is_empty_quote(block, node)) {
                empty_quotes.push(nodes.len() - 1);
            }
            // What a directive's interpreter read comes with the directive.
            self.diagnostics.extend(self.state.take_reports());
            if let Some(head) = ctx.document_head() {
                head.pass(&nodes[above..]);
            }
        }
        if !attributes.is_empty() {
            self.attribute_nothing(&attributes, ctx);
            self.diagnostics.extend(self.state.take_reports());
        }
        without(nodes, &empty_quotes)
    }

    /// Takes in each line of the comment `text` that is a `% noqa:`.
    fn read_noqa(&mut self, text: &Text, noqa: &mut PendingNoqa, ctx: &ParseCtx<'_>) {
        for line in text.lines() {
            let start = line.slice.start();
            let marker = ZeroBasedPosition {
                column: start.column.saturating_sub("%".len()),
                ..start
            };
            let line_span = self.lines.rest_of_line(marker, ctx);
            noqa.read_markdown(line.slice.text, line_span, self.diagnostics);
        }
    }

    /// Resolves `noqa` onto the first link definition on `lines`, which hold no
    /// block, if there is one: it is what the comment stands above.
    fn resolve_onto_definition(
        &mut self,
        lines: Range<usize>,
        noqa: &mut PendingNoqa,
        ctx: &ParseCtx<'_>,
    ) {
        if noqa.is_empty() || lines.is_empty() {
            return;
        }
        let mut definitions = self.definition_lines.range(lines.clone()).copied();
        if let Some(start) = definitions.next() {
            let end = definitions.next().unwrap_or(lines.end);
            noqa.resolve_from(None, start..end, self.diagnostics, ctx);
        }
    }

    /// The nodes `block` becomes, placed at its lines unless they are placed
    /// already.
    fn placed_block(&mut self, block: &Block, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let mut nodes = self.block(block, ctx);
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        place_all(&mut nodes, extent, ctx);
        nodes
    }

    /// The nodes `block`, which is no directive, becomes: one, or any number
    /// where a substitution stands for blocks.
    fn block(&mut self, block: &Block, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let node = match &block.kind {
            BlockKind::Paragraph(text) => return self.paragraphs(text, ctx),
            BlockKind::Substitution(content) => return self.substitution(block, content, ctx),
            BlockKind::Heading { level, text } => self.heading(block, *level, text, ctx),
            BlockKind::ThematicBreak => Node::Transition { block: None },
            BlockKind::IndentedCode(text) => self.indented_code(block, text, ctx),
            BlockKind::Fence(fence) if fence.character == FenceCharacter::Colon => {
                self.colon_container(fence, ctx)
            }
            BlockKind::Fence(fence) => self.fence(block, fence, ctx),
            BlockKind::Math(math) => self.math(block, math, ctx),
            BlockKind::Environment(math) => self.environment(block, math, ctx),
            BlockKind::Alert(alert) => self.alert(block, alert, ctx),
            BlockKind::BlockQuote(content) => Node::BlockQuote {
                content: self.contained(content, block.lines.end, ctx),
                attribution: None,
                block: None,
                classes: Vec::new(),
            },
            BlockKind::List(list) => self.list(list, ctx),
            BlockKind::DefinitionList(list) => self.definition_list(list, ctx),
            BlockKind::Html(text) => return self.html_block(text, ctx),
            BlockKind::Table(table) => self.table(block, table, ctx),
            BlockKind::Comment(_) | BlockKind::BlockBreak(_) => {
                let extent = self.lines.extent(block.start(), block.lines.end, ctx);
                ctx.record_block(SyntaxBlockKind::Comment, extent);
                Node::Comment
            }
            // That of a document becomes any number of nodes: see `blocks`.
            BlockKind::FrontMatter(front_matter) => {
                self.front_matter_of_item(block, front_matter, ctx)
            }
            BlockKind::Target(label) => target(*label, ctx),
            // They become part of the block below: see `blocks`.
            BlockKind::Attributes(_) => return Vec::new(),
            BlockKind::Footnote(_) => self.footnote(block, ctx),
            BlockKind::TooDeep(text) => self.too_deep(block, text, ctx),
        };
        vec![node]
    }

    /// `blocks`, which a quote or list item holds that ends before line `end`.
    ///
    /// The grammar was given the levels left and puts nothing but a
    /// [`BlockKind::TooDeep`] below the last, so there is one to enter.
    pub(super) fn contained(
        &mut self,
        blocks: &[Block],
        end: usize,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let deeper = ctx.one_level_deeper();
        let inner = deeper.as_ref().unwrap_or(ctx).without_section_titles();
        self.blocks(blocks, end, &inner)
    }

    /// The markup of `text` as the grammar reads it.
    pub(super) fn markup<'a>(&self, text: &Text<'a>, ctx: &ParseCtx<'_>) -> Inlines<'a> {
        read_markup(text, &self.definitions, MAX_INLINE_NESTING, ctx)
    }

    /// What `markup`, that of `text`, becomes, not set in smart typography yet.
    pub(super) fn lowered(
        &mut self,
        text: &Text,
        markup: Inlines,
        ctx: &ParseCtx<'_>,
    ) -> Vec<InlineNode> {
        let known = &self.reported_destinations;
        let nodes = lower_markup(text, markup, None, known, self.state, ctx);
        self.diagnostics.extend(self.state.take_reports());
        nodes
    }

    /// The markup of `text`, which is no title.
    pub(super) fn prose(&mut self, text: &Text, ctx: &ParseCtx<'_>) -> Vec<InlineNode> {
        let markup = self.markup(text, ctx);
        self.typeset(text, markup, ctx)
    }

    /// What `markup`, that of `text`, becomes in smart typography.
    pub(super) fn typeset(
        &mut self,
        text: &Text,
        markup: Inlines,
        ctx: &ParseCtx<'_>,
    ) -> Vec<InlineNode> {
        shown_nodes(self.lowered(text, markup, ctx), ctx)
    }

    /// Reports a transition where docutils allows none, `before` being the
    /// node above it.
    ///
    /// docutils also refuses one in a quote or a list, which neither format
    /// reports here: the line is drawn as the author meant.
    fn check_transition(
        &mut self,
        block: &Block,
        before: Option<&Node>,
        is_last: bool,
        ctx: &ParseCtx<'_>,
    ) {
        if ctx.section_titles() == SectionTitles::Forbidden {
            return;
        }
        let line = self.lines.rest_of_line(block.start(), ctx);
        // docutils makes an element of the fields, which it is below then.
        let is_below_fields =
            before.is_none() && ctx.document_head().is_some_and(DocumentHead::has_fields);
        let misplaced = misplaced_after(before)
            .filter(|_| !is_below_fields)
            .into_iter()
            .chain(is_last.then_some(MISPLACED_LAST));
        self.diagnostics
            .extend(misplaced.map(|(code, message)| Diagnostic::at(code, message, line)));
    }

    /// `text`, all that a container holds that nests too deeply to be read.
    fn too_deep(&mut self, block: &Block, text: &Text, ctx: &ParseCtx<'_>) -> Node {
        let first_line = self.lines.rest_of_line(block.start(), ctx);
        let source = text.joined().trim_end().to_string();
        Node::directive(refuse_deep_source(source, first_line, self.diagnostics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::SourceMap;
    use crate::myst::inlines::read_markdown_text;

    #[test]
    fn test_without_leaves_out_the_nodes_at_the_places_given() {
        // Given
        let nodes = || crate::myst::test_support::markdown("a\n\n---\n\nb\n\nc\n");

        // When / Then
        assert_eq!(without(nodes(), &[]), nodes());
        assert_eq!(
            without(nodes(), &[1, 3]),
            [nodes().remove(0), nodes().remove(2)]
        );
    }

    #[test]
    fn test_directive_of_reads_a_fence_naming_one() {
        // Given
        let document = rinx_markdown::parse("```{a} b\n```\n\n```a\n```\n\nc\n", &Options::myst(1));

        // When
        let names: Vec<_> = document
            .blocks
            .iter()
            .map(|block| directive_of(block, &ParseCtx::default()).map(|(_, marker)| marker.name))
            .collect();

        // Then
        assert_eq!(names, [Some("a"), None, None]);
    }

    #[test]
    fn test_block_options_read_front_matter_only_at_the_head() {
        // Given
        let head = DocumentHead::default();
        let base = ParseCtx::default();
        let at_head = base.with_document_head(Some(&head));
        let reads = |ctx: &ParseCtx<'_>| block_options(ctx).syntax.has(Feature::FrontMatter);

        // When
        let before = [reads(&at_head), reads(&at_head.without_section_titles())];
        head.end_with_fields(std::collections::BTreeMap::new());

        // Then
        assert_eq!(before, [true, false]);
        assert!(!reads(&at_head));
        assert_eq!(block_options(&base).nesting_left, base.nesting_left());
    }

    #[test]
    fn test_what_an_interpreter_read_is_reported_once_and_with_its_block() {
        // Given — a text shown in two places, as a directive's title may be
        let state = MarkdownState::default();
        let base = ParseCtx::default().for_document("a.md");
        let ctx = base.with_markdown_state(&state);
        let title = "[a](javascript:b)";
        for _ in 0..2 {
            read_markdown_text(title, &SourceMap::single_line(title, 9, 0), &ctx);
        }
        let mut diagnostics = Diagnostics::default();
        let mut levels = SectionLevels::default();

        // When
        let lines = ["***", "", "### b", "", "![](file:c)"];
        parse_markdown_blocks(&lines, &mut levels, &mut diagnostics, &ctx);

        // Then
        let codes: Vec<_> = diagnostics.iter().map(|found| found.code).collect();
        assert_eq!(
            codes,
            [
                DiagnosticCode::TransitionAtDocumentStart,
                DiagnosticCode::LinkRefusedDestination,
                DiagnosticCode::HeadingLevelSkipped,
                DiagnosticCode::LinkRefusedDestination,
            ]
        );
        assert!(state.take_reports().is_empty());
    }

    #[test]
    fn test_a_text_without_a_state_of_its_document_is_read_too() {
        // Given — what nests in it is one level down already
        let ctx = ParseCtx::default().for_document("a.md");
        let mut diagnostics = Diagnostics::default();
        let mut levels = SectionLevels::default();

        // When
        let nodes =
            parse_markdown_blocks(&["[a]", "", "[a]: b"], &mut levels, &mut diagnostics, &ctx);

        // Then
        assert_eq!(nodes.len(), 1);
        assert!(diagnostics.is_empty());
    }
}
