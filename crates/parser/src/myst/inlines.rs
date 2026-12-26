//! The markup within a text.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::ops::Range;

use rinx_ast::{
    InlineNode, MAX_INLINE_NESTING, MarkdownTarget, ResolvedLanguage, RoleRefusal, Span,
    inline_nodes, inline_plain_text,
};
use rinx_markdown::{
    Attribute, Code, Inline, InlineKind, Inlines, LinkDefinitions, Options, SpanOfText, Text,
    TextPositions, ZeroBasedPosition, ZeroBasedSpan,
};

use super::attributes::Attributes;
use super::links::refused_destination;
use super::places;
use super::state::MarkdownState;
use crate::context::ParseCtx;
use crate::inline::SourceMap;
use crate::nesting::inline_too_deep;

/// The markup of `raw_text`, a text an interpreter took out of the document,
/// whose places `map` knows: what the inline scan does for a text in this
/// format.
///
/// Its problems are kept in the document's [`MarkdownState`], which the
/// lowering reports.
pub(crate) fn read_markdown_text(
    raw_text: &str,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    let own = MarkdownState::default();
    let state = ctx.markdown_state().unwrap_or(&own);
    let raw_text = rinx_markdown::normalize(raw_text);
    let text = Text::of(&raw_text);
    let definitions = state.definitions();
    let markup = read_markup(&text, &definitions, MAX_INLINE_NESTING, ctx);
    lower_markup(&text, markup, Some(map), &BTreeSet::new(), state, ctx)
}

/// The markup of `text` as the grammar reads it, whose links are looked up in
/// `definitions`, with the syntax of `ctx`. It may nest `nesting_left` deep.
pub(super) fn read_markup<'a>(
    text: &Text<'a>,
    definitions: &LinkDefinitions,
    nesting_left: usize,
    ctx: &ParseCtx<'_>,
) -> Inlines<'a> {
    let options = Options {
        nesting_left,
        syntax: ctx.myst_config().syntax(),
        substitution: ctx.myst_config().sub_delimiters,
    };
    rinx_markdown::parse_inline(text, definitions, &options)
}

/// What `markup`, that of `text`, becomes. It has no smart typography yet.
///
/// `map` says where the text is written, unless its places are those of the
/// text `ctx` reads. A refused destination at one of `reported` is not reported
/// again.
pub(super) fn lower_markup(
    text: &Text,
    markup: Inlines,
    map: Option<&SourceMap>,
    reported: &BTreeSet<ZeroBasedPosition>,
    state: &MarkdownState,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    let text = InlineText::new(text, map, state, ctx);
    text.lower(markup, reported)
}

/// The same for a text that a substitution stands for within `around`
/// containers.
pub(super) fn lower_nested(
    text: &Text,
    markup: Inlines,
    around: usize,
    state: &MarkdownState,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    let text = InlineText::new(text, None, state, ctx);
    text.lists.set(around);
    text.lower(markup, &BTreeSet::new())
}

/// The text a title made of `nodes` is called by.
///
/// It is docutils' `clean_astext`, by which MyST-Parser names a section: an
/// image, raw HTML and a line break give nothing.
pub(crate) fn markdown_name(nodes: &[InlineNode]) -> String {
    let name: String = inline_nodes(nodes)
        .map(|node| match node {
            InlineNode::InlineImage(_)
            | InlineNode::RawHtml(_)
            | InlineNode::LineBreak
            // Their content follows as nodes of its own.
            | InlineNode::Emphasis(_)
            | InlineNode::Strong(_)
            | InlineNode::Strikethrough(_)
            | InlineNode::Span { .. }
            | InlineNode::Hyperlink { .. } => String::new(),
            // Without a text, only a file has something to show already.
            InlineNode::MarkdownLink(link) => match &link.target {
                MarkdownTarget::File(path) if link.text.is_empty() => path.clone(),
                _ => String::new(),
            },
            _ => inline_plain_text(std::slice::from_ref(node)),
        })
        .collect();
    name.trim().to_string()
}

/// One text whose markup is being lowered.
pub(super) struct InlineText<'t> {
    text: &'t Text<'t>,
    /// The text as one string and where its bytes stand, made when first asked
    /// for: most texts hold nothing that is shown as written.
    joined: OnceCell<(Cow<'t, str>, TextPositions<'t>)>,
    map: Option<&'t SourceMap>,
    pub(super) state: &'t MarkdownState,
    pub(super) ctx: &'t ParseCtx<'t>,
    /// How many lists of nodes are being made, each in a container of the one
    /// before.
    lists: Cell<usize>,
}

impl<'t> InlineText<'t> {
    pub(super) const fn new(
        text: &'t Text<'t>,
        map: Option<&'t SourceMap>,
        state: &'t MarkdownState,
        ctx: &'t ParseCtx<'t>,
    ) -> Self {
        Self {
            text,
            joined: OnceCell::new(),
            map,
            state,
            ctx,
            lists: Cell::new(0),
        }
    }

    /// What `markup`, all of the text, becomes. A refused destination at one of
    /// `reported` is not reported again.
    fn lower(&self, markup: Inlines, reported: &BTreeSet<ZeroBasedPosition>) -> Vec<InlineNode> {
        let Inlines {
            nodes,
            too_deep,
            refused_destinations,
        } = markup;
        self.report(too_deep, refused_destinations, reported);
        self.nodes(&nodes)
    }

    /// Reports what the grammar refused of the text: all from `too_deep` on, and
    /// `refused_destinations`, but none of those at `reported`.
    pub(super) fn report(
        &self,
        too_deep: Option<ZeroBasedSpan>,
        refused_destinations: Vec<ZeroBasedSpan>,
        reported: &BTreeSet<ZeroBasedPosition>,
    ) {
        if let Some(too_deep) = too_deep {
            self.state.report(inline_too_deep(self.span(too_deep)));
        }
        for destination in refused_destinations {
            if !reported.contains(&destination.start) {
                let place = self.span(destination);
                self.state.report(refused_destination(place));
            }
        }
    }

    /// In how many containers the node being made stands.
    pub(super) fn open_containers(&self) -> usize {
        self.lists.get().saturating_sub(1)
    }

    /// What `inlines` become, neighbouring texts joined: the grammar has a node
    /// for each line, escape and entity, but smart typography looks at the
    /// characters around a quote.
    pub(super) fn nodes(&self, inlines: &[Inline]) -> Vec<InlineNode> {
        self.lists.update(|lists| lists + 1);
        let mut nodes = Vec::new();
        for inline in inlines {
            match self.node(inline) {
                Lowered::Text(text) => push_text(&mut nodes, &text),
                Lowered::Node(node) => push_node(&mut nodes, node),
                Lowered::Nodes(found) => {
                    for node in found {
                        push_node(&mut nodes, node);
                    }
                }
            }
        }
        self.lists.update(|lists| lists - 1);
        nodes
    }

    /// What `inline` becomes.
    fn node<'i>(&self, inline: &'i Inline) -> Lowered<'i> {
        Lowered::Node(match &inline.kind {
            InlineKind::Text(text) => return Lowered::Text(Cow::Borrowed(text)),
            // Characters like any other: smart quotes set those behind a
            // backslash too, as Sphinx does.
            InlineKind::Escaped(character) => {
                return Lowered::Text(Cow::Owned(character.to_string()));
            }
            InlineKind::Entity(text) => return Lowered::Text(Cow::Borrowed(text)),
            InlineKind::Typeset(sign) => return Lowered::Text(Cow::Borrowed(sign)),
            InlineKind::SoftBreak => return Lowered::Text(Cow::Borrowed("\n")),
            InlineKind::Code(code) => return self.code(code, inline.span),
            InlineKind::Math(math) => self.math(math, inline.span),
            InlineKind::Substitution(expression) => {
                return Lowered::Nodes(self.substitution(expression, inline.span));
            }
            InlineKind::Emphasis(content) => InlineNode::Emphasis(self.nodes(content)),
            InlineKind::Strong(content) => InlineNode::Strong(self.nodes(content)),
            InlineKind::Strikethrough(content) => InlineNode::Strikethrough(self.nodes(content)),
            InlineKind::Span(span) => return self.classed(span),
            InlineKind::Link(link) => return self.link(link, inline.span),
            InlineKind::Image(link) => return self.image(link, inline.span),
            InlineKind::Autolink(autolink) => return self.autolink(autolink, inline.span),
            InlineKind::Role(role) => self.role(role, inline.span),
            InlineKind::FootnoteReference(_) => {
                self.refused(inline.span, RoleRefusal::FootnoteReference)
            }
            InlineKind::Html(html) => return self.html(html, inline.span),
            InlineKind::HardBreak => InlineNode::LineBreak,
        })
    }

    /// What `make` makes of an element with `attributes`, reading them, and in
    /// front of it the target that their id makes of it.
    pub(super) fn attributed<'i>(
        &self,
        attributes: &[Attribute],
        make: impl FnOnce(Attributes<'_>) -> Lowered<'i>,
    ) -> Lowered<'i> {
        let place = |written| self.span(written);
        let attributes = Attributes::new(attributes, &place, self.state);
        let Some(name) = attributes.target(self.ctx) else {
            return make(attributes);
        };
        let target = InlineNode::InternalTarget {
            text: String::new(),
            name,
        };
        let mut nodes = vec![target];
        match make(attributes) {
            Lowered::Text(text) => nodes.push(InlineNode::Text(text.into_owned())),
            Lowered::Node(node) => nodes.push(node),
            Lowered::Nodes(content) => nodes.extend(content),
        }
        Lowered::Nodes(nodes)
    }

    /// The `code` written at `written`. It is a literal text unless a class or a
    /// language is given for it.
    fn code(&self, code: &Code, written: ZeroBasedSpan) -> Lowered<'static> {
        self.attributed(&code.attributes, |mut attributes| {
            let language = attributes.read(
                &["language", "lexer", "l"],
                "the name of a language",
                |name| ResolvedLanguage::parse(name).ok(),
            );
            let classes = std::mem::take(&mut attributes.classes);
            attributes.finish("code");
            let text = code.content.clone();
            Lowered::Node(if language.is_none() && classes.is_empty() {
                InlineNode::Literal(text)
            } else {
                InlineNode::Code {
                    text,
                    language: language.unwrap_or(ResolvedLanguage::None),
                    classes,
                    span: self.span(written),
                }
            })
        })
    }

    /// The content of `span`, together if it has a class.
    fn classed(&self, span: &SpanOfText) -> Lowered<'static> {
        self.attributed(&span.attributes, |mut attributes| {
            let classes = std::mem::take(&mut attributes.classes);
            attributes.finish("a span");
            let content = self.nodes(&span.content);
            if classes.is_empty() {
                Lowered::Nodes(content)
            } else {
                Lowered::Node(InlineNode::Span { content, classes })
            }
        })
    }

    /// Markup written at `written` that is shown as it stands there, `refusal`
    /// saying why. It is reported once the document is read, as a role that is
    /// refused is.
    pub(super) fn refused(&self, written: ZeroBasedSpan, refusal: RoleRefusal) -> InlineNode {
        InlineNode::RefusedRole {
            text: self.source(written),
            refusal,
            span: self.span(written),
        }
    }

    /// The text written at `written`.
    pub(super) fn source(&self, written: ZeroBasedSpan) -> String {
        let (joined, positions) = self.joined();
        let range = positions.offset_of(written.start)..positions.offset_of(written.end);
        joined.get(range).unwrap_or_default().to_string()
    }

    /// Where `written` stands in the source of the document.
    pub(super) fn span(&self, written: ZeroBasedSpan) -> Option<Span> {
        if self.map.is_none() {
            return places::span(written, self.ctx);
        }
        self.span_of_bytes(self.offset_of(written.start)..self.offset_of(written.end))
    }

    /// The byte of the joined text that stands at `position`.
    pub(super) fn offset_of(&self, position: ZeroBasedPosition) -> usize {
        self.joined().1.offset_of(position)
    }

    /// Where the bytes `range` of the joined text stand in the source of the
    /// document.
    pub(super) fn span_of_bytes(&self, range: Range<usize>) -> Option<Span> {
        if let Some(map) = self.map {
            return map.span(range.start, range.end, self.ctx);
        }
        places::span(self.written_at(range)?, self.ctx)
    }

    /// Where the bytes `range` of the joined text are written in the text.
    pub(super) fn written_at(&self, range: Range<usize>) -> Option<ZeroBasedSpan> {
        let (_, positions) = self.joined();
        Some(ZeroBasedSpan {
            start: positions.at(range.start)?,
            end: positions.end_at(range.end)?,
        })
    }

    fn joined(&self) -> &(Cow<'t, str>, TextPositions<'t>) {
        self.joined
            .get_or_init(|| (self.text.joined(), self.text.positions()))
    }
}

/// What one piece of markup becomes.
pub(super) enum Lowered<'i> {
    /// Text, to be joined with that around it.
    Text(Cow<'i, str>),
    Node(InlineNode),
    /// What a substitution stands for, or something with a target in front.
    Nodes(Vec<InlineNode>),
}

/// Adds `node` to `nodes`, joined with the last of them if both are text.
fn push_node(nodes: &mut Vec<InlineNode>, node: InlineNode) {
    match node {
        InlineNode::Text(text) => push_text(nodes, &text),
        node => nodes.push(node),
    }
}

/// Adds `text` to `nodes`, in the last of them if that is text as well.
fn push_text(nodes: &mut Vec<InlineNode>, text: &str) {
    if let Some(InlineNode::Text(before)) = nodes.last_mut() {
        before.push_str(text);
    } else {
        nodes.push(InlineNode::Text(text.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::parse_titling_inline_text;
    use crate::myst::test_support::{inlines, text};
    use rinx_ast::Domain;

    #[test]
    fn test_push_text_joins_neighbours() {
        // Given
        let mut nodes = Vec::new();

        // When
        push_text(&mut nodes, "a");
        push_text(&mut nodes, "b");
        nodes.push(InlineNode::LineBreak);
        push_text(&mut nodes, "c");

        // Then
        assert_eq!(nodes, [text("ab"), InlineNode::LineBreak, text("c")]);
    }

    #[test]
    fn test_markdown_name_leaves_out_what_is_no_text() {
        // Given
        let nodes = inlines("a ![b](c.png) *<b>d</b>* `e`\\\n[f](https://g.org)");

        // When
        let name = markdown_name(&nodes);

        // Then
        assert_eq!(name, "a  d ef");
    }

    #[test]
    fn test_markdown_name_has_the_text_of_a_link_but_no_title_to_come() {
        // Given
        let nodes = inlines("[a *b*](c.md) [](d.md) [](#e) [](path:f.txt)");

        // When
        let name = markdown_name(&nodes);

        // Then
        assert_eq!(name, "a b   f.txt");
    }

    #[test]
    fn test_a_text_of_an_interpreter_is_read_and_placed_as_markdown() {
        // Given — a title on line 3, from column 5 on
        let state = MarkdownState::default();
        let base = ParseCtx::default().for_document("a.md");
        let ctx = base.with_markdown_state(&state);
        let map = SourceMap::single_line("é *a* -- [b](https://c.org) [d](file:e)", 2, 4);

        // When
        let raw = "é *a* -- [b](https://c.org) [d](file:e)";
        let (nodes, name) = parse_titling_inline_text(raw, Domain::Py, &map, &ctx);

        // Then
        assert_eq!(name.as_deref(), Some("é a -- b [d](file:e)"));
        let [
            _,
            InlineNode::Emphasis(_),
            InlineNode::Text(between),
            link,
            _,
        ] = nodes.as_slice()
        else {
            panic!("emphasis and a link: {nodes:?}");
        };
        assert_eq!(between, " \u{2013} ");
        let InlineNode::Hyperlink { span, .. } = link else {
            panic!("a link: {link:?}");
        };
        let start = span.expect("the map places it").start;
        assert_eq!((start.line, start.column), (3, 14));
        let reports = state.take_reports();
        let start = reports[0].span.expect("the map places it").start;
        assert_eq!((start.line, start.column), (3, 37));
    }

    #[test]
    fn test_a_text_without_a_state_or_with_a_nul_is_read_too() {
        // Given
        let ctx = ParseCtx::default().for_document("a.md");

        // When
        let nodes = read_markdown_text("a\0`b\0`", &SourceMap::none(), &ctx);

        // Then
        assert_eq!(
            nodes,
            [
                text("a\u{fffd}"),
                InlineNode::Literal("b\u{fffd}".to_string())
            ]
        );
    }
}
