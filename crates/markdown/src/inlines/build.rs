//! Making the tree of the tokens.
//!
//! It is built with a stack of its own rather than by recursion, so that text
//! nested any number of times is safe, and nests in the tree only as deep as
//! allowed.

use std::iter::Peekable;
use std::ops::Range;
use std::vec;

use super::backticks;
use super::emphasis::{Effect, Role};
use super::link::{Target, Written};
use super::linkify::within_anchors;
use super::state::{Container as Brackets, LinkKind, Token, TokenKind};
use super::text_pieces::{Piece, pieces};
use crate::attributes;
use crate::characters::is_stripped_by_python;
use crate::definitions::LinkTitle;
use crate::inline_tree::{
    self, Autolink, Code, Inline, InlineKind, InlineMath, Inlines, Link, LinkDestination,
    LinkTarget, SpanOfText,
};
use crate::options::{Feature, Options, Syntax};
use crate::text::{TextPositions, ZeroBasedPosition, ZeroBasedSpan};

/// The tree of `tokens`, which were read from `source`. `roles` are those of
/// the characters in their delimiters, and `positions` says where `source` is
/// written. `refused` are the destinations that no link may lead to.
///
/// Emphasis and links nest at most as deep as `options` allow. An image is not one of
/// them, as its description is shown as plain text: one always stays, but what
/// is in a description has no effect that could be lost, so it may nest just as
/// deep and goes unreported.
pub(super) fn build<'a>(
    source: &str,
    tokens: Vec<Token>,
    roles: &[Role],
    positions: &TextPositions<'a>,
    refused: Vec<Range<usize>>,
    options: &Options,
) -> Inlines<'a> {
    let has_links = options.syntax.has(Feature::Linkify);
    let anchors = has_links.then(|| within_anchors(source, &tokens));
    let anchors = anchors.unwrap_or_default().into_iter().peekable();
    let mut builder = Builder {
        source,
        positions,
        nesting_left: options.nesting_left,
        syntax: options.syntax,
        anchors,
        nodes: Vec::new(),
        text: 0..0,
        character_end: None,
        open: Vec::new(),
        depth: 0,
        images: 0,
        links: 0,
        too_deep: None,
        may_have_attributes: false,
    };
    let mut roles = roles.iter().copied();
    for token in tokens {
        builder.add(token, &mut roles);
    }
    builder.flush_text();
    let too_deep = builder.too_deep.take();
    let refused = refused.into_iter();
    Inlines {
        too_deep: too_deep.and_then(|range| builder.span(range)),
        refused_destinations: refused.filter_map(|range| builder.span(range)).collect(),
        nodes: builder.nodes,
    }
}

/// An emphasis, link or image whose end is still to come.
struct Container<'a> {
    /// The byte it starts at.
    start: usize,
    /// `None` when it nests too deeply, so that its content goes into what is
    /// around it.
    kept: Option<Kept<'a>>,
}

/// A container that becomes a node.
struct Kept<'a> {
    kind: ContainerKind,
    /// The nodes before it.
    before: Vec<Inline<'a>>,
}

enum ContainerKind {
    Marked(Effect),
    Brackets {
        /// The byte its text starts at.
        content: usize,
        made: Brackets,
    },
}

impl ContainerKind {
    fn is(&self, wanted: LinkKind) -> bool {
        matches!(self, Self::Brackets { made, .. } if made.kind() == wanted)
    }
}

/// The tree made so far.
struct Builder<'t, 'a> {
    source: &'t str,
    positions: &'t TextPositions<'a>,
    nesting_left: usize,
    syntax: Syntax,
    /// The parts of the text that stand in links of HTML, as far as they are
    /// still to come.
    anchors: Peekable<vec::IntoIter<Range<usize>>>,
    /// The nodes in the innermost container that is kept.
    nodes: Vec<Inline<'a>>,
    /// The bytes of text not made a node yet.
    text: Range<usize>,
    /// Where the last escaped character or entity ends.
    character_end: Option<usize>,
    /// The open containers, the innermost last.
    open: Vec<Container<'a>>,
    /// How many of them are kept.
    depth: usize,
    /// How many of those are images.
    images: usize,
    /// How many are links.
    links: usize,
    /// The first container that is not kept although it would have an effect.
    too_deep: Option<Range<usize>>,
    /// Whether attributes that come next are about the last node: not if they
    /// stand behind a container that is not kept.
    may_have_attributes: bool,
}

impl<'a> Builder<'_, 'a> {
    /// Adds `token`. `roles` are those of the delimiters from there on.
    fn add(&mut self, token: Token, roles: &mut impl Iterator<Item = Role>) {
        let Token { range, kind } = token;
        let written = &self.source[range.clone()];
        let kind = match kind {
            TokenKind::Text | TokenKind::Bracket => return self.add_text(range),
            TokenKind::Delimiters => {
                for (at, role) in range.zip(roles) {
                    self.add_delimiter(at, role);
                }
                return;
            }
            TokenKind::Open(made) => {
                let content = range.end;
                return self.open(range.start, ContainerKind::Brackets { content, made });
            }
            TokenKind::Close(_) => return self.close(range),
            TokenKind::Attributes(found) => return self.attach(range, found),
            TokenKind::Escaped(character) => InlineKind::Escaped(character),
            TokenKind::Entity(characters) => InlineKind::Entity(characters),
            TokenKind::Code(marker) => InlineKind::Code(Code {
                marker,
                content: backticks::content(written, marker),
                attributes: Vec::new(),
            }),
            TokenKind::Math(marker) => {
                let content = range.start + marker..range.end - marker;
                let Some(content_span) = self.span(content.clone()) else {
                    return;
                };
                InlineKind::Math(InlineMath {
                    is_display: marker > 1,
                    content: self.source[content].to_string(),
                    content_span,
                })
            }
            TokenKind::Substitution([open, close]) => {
                let content = &written[open..written.len() - close];
                let content = content.trim_matches(is_stripped_by_python);
                InlineKind::Substitution(content.to_string())
            }
            TokenKind::Role { name, marker } => {
                let name = range.start + 1..range.start + 1 + name;
                let content = name.end + 1 + marker..range.end - marker;
                let spans = (self.span(name.clone()), self.span(content.clone()));
                let (Some(name_span), Some(content_span)) = spans else {
                    return;
                };
                InlineKind::Role(inline_tree::Role {
                    name: self.source[name].to_string(),
                    name_span,
                    marker,
                    content: self.source[content].replace('\n', " "),
                    content_span,
                })
            }
            TokenKind::FootnoteReference => {
                InlineKind::FootnoteReference(written[2..written.len() - 1].to_string())
            }
            TokenKind::Autolink(kind) => InlineKind::Autolink(Autolink {
                kind,
                address: written[1..written.len() - 1].to_string(),
                attributes: Vec::new(),
            }),
            TokenKind::Address(kind) => InlineKind::Autolink(Autolink {
                kind,
                address: written.to_string(),
                attributes: Vec::new(),
            }),
            TokenKind::Html => InlineKind::Html(written.to_string()),
            TokenKind::SoftBreak => InlineKind::SoftBreak,
            TokenKind::HardBreak => InlineKind::HardBreak,
        };
        let is_character = matches!(kind, InlineKind::Escaped(_) | InlineKind::Entity(_));
        let end = range.end;
        self.push(range, kind);
        if is_character {
            self.character_end = Some(end);
        }
    }

    /// Adds the character at byte `at`, which is a `*`, `_` or `~`.
    fn add_delimiter(&mut self, at: usize, role: Role) {
        match role {
            Role::Text => self.add_text(at..at + 1),
            Role::Open(effect) => self.open(at, ContainerKind::Marked(effect)),
            Role::Close(effect) => self.close(at..at + effect.width()),
            Role::Second => {}
        }
    }

    /// Adds the bytes `range` as text, to the text right before them if there
    /// is any (`fragments_join`).
    fn add_text(&mut self, range: Range<usize>) {
        if self.text.end != range.start {
            self.flush_text();
            self.text.start = range.start;
        }
        self.text.end = range.end;
    }

    /// Makes nodes of the text added last. That of a description stays as it is
    /// written.
    fn flush_text(&mut self) {
        let text = std::mem::replace(&mut self.text, 0..0);
        let mut at = text.start;
        if self.images == 0 {
            let follows_character = self.character_end == Some(at);
            let syntax = self.syntax_at(at);
            for (range, piece) in pieces(&self.source[text.clone()], syntax, follows_character) {
                let range = text.start + range.start..text.start + range.end;
                self.push_slices(at..range.start);
                at = range.end;
                let kind = match piece {
                    Piece::Sign(sign) => InlineKind::Typeset(sign),
                    Piece::Address(kind) => InlineKind::Autolink(Autolink {
                        kind,
                        address: self.source[range.clone()].to_string(),
                        attributes: Vec::new(),
                    }),
                };
                if let Some(span) = self.span(range) {
                    self.nodes.push(Inline { span, kind });
                }
            }
        }
        self.push_slices(at..text.end);
    }

    /// The rules for the text at `at`, which is behind all that was asked about
    /// before: no address in a link is one of its own.
    fn syntax_at(&mut self, at: usize) -> Syntax {
        while self.anchors.next_if(|anchor| anchor.end <= at).is_some() {}
        let is_in_anchor = self.anchors.peek().is_some_and(|anchor| anchor.start <= at);
        if self.links > 0 || is_in_anchor {
            self.syntax.without(Feature::Linkify)
        } else {
            self.syntax
        }
    }

    /// Adds a node for each piece of the source that the bytes `text` are.
    fn push_slices(&mut self, text: Range<usize>) {
        for slice in self.positions.slices(text) {
            let start = slice.start();
            let end = ZeroBasedPosition {
                column: start.column + slice.text.chars().count(),
                ..start
            };
            self.nodes.push(Inline {
                span: ZeroBasedSpan { start, end },
                kind: InlineKind::Text(slice.text),
            });
        }
    }

    /// Gives the last node the attributes `found`, written as the bytes `range`
    /// directly behind it.
    fn attach(&mut self, range: Range<usize>, found: Vec<attributes::Written>) {
        let Some(written) = self.span(range).filter(|_| self.may_have_attributes) else {
            return;
        };
        let source = self.source;
        let place = |range| self.span(range);
        let found = found.into_iter();
        let placed: Vec<_> = found
            .filter_map(|found| found.placed(source, place))
            .collect();
        if let Some(node) = self.nodes.last_mut()
            && let Some(attributes) = node.kind.attributes_mut()
        {
            attributes.extend(placed);
            node.span.end = written.end;
        }
    }

    /// Adds a node for the bytes `range`.
    fn push(&mut self, range: Range<usize>, kind: InlineKind<'a>) {
        self.flush_text();
        self.may_have_attributes = true;
        if let Some(span) = self.span(range) {
            self.nodes.push(Inline { span, kind });
        }
    }

    /// Starts a container at byte `start`.
    fn open(&mut self, start: usize, kind: ContainerKind) {
        self.flush_text();
        let is_image = kind.is(LinkKind::Image);
        // One level more for an image, whose content then has none.
        let allowed = self.nesting_left.saturating_add(usize::from(is_image));
        let kept = if self.depth < allowed {
            self.depth += 1;
            self.images += usize::from(is_image);
            self.links += usize::from(kind.is(LinkKind::Link));
            let before = std::mem::take(&mut self.nodes);
            Some(Kept { kind, before })
        } else {
            None
        };
        self.open.push(Container { start, kept });
    }

    /// Ends the innermost container with the bytes `end`.
    fn close(&mut self, end: Range<usize>) {
        self.flush_text();
        let Some(Container { start, kept }) = self.open.pop() else {
            return;
        };
        let range = start..end.end;
        let Some(Kept { kind, before }) = kept else {
            self.may_have_attributes = false;
            // The outermost of those too deep closes last, and starts first.
            let is_first = |found: &Range<usize>| found.start < range.start;
            if self.images == 0 && !self.too_deep.as_ref().is_some_and(is_first) {
                self.too_deep = Some(range);
            }
            return;
        };
        self.depth -= 1;
        self.images -= usize::from(kind.is(LinkKind::Image));
        self.links -= usize::from(kind.is(LinkKind::Link));
        let content = std::mem::replace(&mut self.nodes, before);
        let kind = match kind {
            ContainerKind::Marked(Effect::Emphasis) => InlineKind::Emphasis(content),
            ContainerKind::Marked(Effect::Strong) => InlineKind::Strong(content),
            ContainerKind::Marked(Effect::StruckByOne | Effect::StruckByTwo) => {
                InlineKind::Strikethrough(content)
            }
            ContainerKind::Brackets {
                content: start,
                made,
            } => {
                let is_image = made.kind() == LinkKind::Image;
                match made {
                    Brackets::Span => InlineKind::Span(SpanOfText {
                        content,
                        attributes: Vec::new(),
                    }),
                    Brackets::Link(target) | Brackets::Image(target) => {
                        let content_span = self.span(start..end.start);
                        let target = self.target(*target);
                        let (Some(content_span), Some(target)) = (content_span, target) else {
                            return;
                        };
                        let link = Box::new(Link {
                            content,
                            content_span,
                            target,
                            attributes: Vec::new(),
                        });
                        if is_image {
                            InlineKind::Image(link)
                        } else {
                            InlineKind::Link(link)
                        }
                    }
                }
            }
        };
        self.push(range, kind);
    }

    /// `target` with the places of its parts.
    fn target(&self, target: Target) -> Option<LinkTarget> {
        let place = |Written { text, range }| Some((text, self.span(range)?));
        Some(match target {
            Target::Inline { destination, title } => LinkTarget::Inline {
                destination: destination
                    .and_then(place)
                    .map(|(text, span)| LinkDestination { text, span }),
                title: title
                    .and_then(place)
                    .map(|(text, span)| LinkTitle { text, span }),
            },
            Target::Reference {
                definition,
                form,
                label,
            } => LinkTarget::Reference {
                definition,
                form,
                label_span: self.span(label)?,
            },
        })
    }

    /// Where the bytes `range` are written. `None` only for a text without
    /// lines, which has no nodes.
    fn span(&self, range: Range<usize>) -> Option<ZeroBasedSpan> {
        let start = self.positions.at(range.start)?;
        let end = self.positions.end_at(range.end)?;
        Some(ZeroBasedSpan { start, end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline_tree::ReferenceForm;
    use crate::inlines::parse_inline;
    use crate::inlines::test_support::{abc, outline, text};
    use crate::{BlockKind, parse};

    #[test]
    fn test_attach_puts_attributes_on_the_node_before() {
        // Given
        let source = "`a`{#b\n.c}";
        let syntax = Syntax::MYST.with(Feature::InlineAttributes);
        let options = Options {
            syntax,
            ..Options::myst(1)
        };

        // When
        let inlines = parse_inline(&text(source), &abc(), &options);

        // Then
        let [node] = &inlines.nodes[..] else {
            panic!("code: {inlines:?}");
        };
        assert_eq!(node.span, span((0, 0), (1, 3)));
        let InlineKind::Code(code) = &node.kind else {
            panic!("code: {node:?}");
        };
        let places: Vec<_> = code.attributes.iter().map(|found| found.span).collect();
        assert_eq!(places, [span((0, 4), (0, 6)), span((1, 0), (1, 2))]);
        assert_eq!(code.attributes[0].value_span, span((0, 5), (0, 6)));
    }

    #[test]
    fn test_attach_drops_the_attributes_of_what_is_not_kept() {
        // Given
        let syntax = Syntax::MYST
            .with(Feature::InlineAttributes)
            .with(Feature::Span);
        let options = Options {
            syntax,
            ..Options::myst(1)
        };

        // When
        let inlines = parse_inline(&text("[[`a`]{.b}{.c}]{.d}"), &abc(), &options);

        // Then
        assert_eq!(outline(&inlines), "{span {code a}}<.d>");
        assert!(inlines.too_deep.is_some());
    }

    /// The characters from `start` up to `end`, each a line and a column.
    fn span(start: (usize, usize), end: (usize, usize)) -> ZeroBasedSpan {
        let position = |(line, column)| ZeroBasedPosition { line, column };
        ZeroBasedSpan {
            start: position(start),
            end: position(end),
        }
    }

    /// The outline of `source` with `nesting_left`, and the columns of what is
    /// too deep.
    fn limited(source: &str, nesting_left: usize) -> (String, Option<(usize, usize)>) {
        let definitions = abc();
        let inlines = parse_inline(
            &text(source),
            &definitions,
            &Options::commonmark(nesting_left),
        );
        let columns = |span: ZeroBasedSpan| (span.start.column, span.end.column);
        (outline(&inlines), inlines.too_deep.map(columns))
    }

    #[test]
    fn test_build_gives_each_node_its_place() {
        // Given
        let source = "é[ *x*](</u>\n't') \\\n `y\nz`";
        let definitions = abc();

        // When
        let inlines = parse_inline(&text(source), &definitions, &Options::commonmark(2));

        // Then
        let spans: Vec<_> = inlines.nodes.iter().map(|node| node.span).collect();
        let expected = [
            span((0, 0), (0, 1)),
            span((0, 1), (1, 4)),
            span((1, 4), (1, 5)),
            span((1, 5), (2, 1)),
            span((2, 1), (3, 2)),
        ];
        assert_eq!(spans, expected);
        let InlineKind::Link(link) = &inlines.nodes[1].kind else {
            panic!("a link: {inlines:?}");
        };
        assert_eq!(link.content_span, span((0, 2), (0, 6)));
        assert_eq!(link.content[1].span, span((0, 3), (0, 6)));
        let LinkTarget::Inline { destination, title } = &link.target else {
            panic!("an inline link: {link:?}");
        };
        let destination = destination.as_ref().map(|found| found.span);
        assert_eq!(destination, Some(span((0, 8), (0, 12))));
        let title = title.as_ref().map(|found| found.span);
        assert_eq!(title, Some(span((1, 0), (1, 3))));
    }

    #[test]
    fn test_add_gives_a_role_the_places_of_its_parts() {
        // Given
        let source = "é {a:b}``c\n` d``";

        // When
        let inlines = parse_inline(&text(source), &abc(), &Options::myst(1));

        // Then
        assert_eq!(inlines.nodes[1].span, span((0, 2), (1, 5)));
        let InlineKind::Role(role) = &inlines.nodes[1].kind else {
            panic!("a role: {inlines:?}");
        };
        let parts = (role.name.as_str(), role.marker, role.content.as_str());
        assert_eq!(parts, ("a:b", 2, "c ` d"));
        assert_eq!(role.name_span, span((0, 3), (0, 6)));
        assert_eq!(role.content_span, span((0, 9), (1, 3)));
    }

    #[test]
    fn test_span_ends_before_the_backslash_of_a_cell() {
        // Given
        let document = parse("| *b*\\|[](u)\\| |\n|-|", &Options::myst(1));
        let BlockKind::Table(table) = &document.blocks[0].kind else {
            panic!("a table: {document:?}");
        };

        // When
        let inlines = parse_inline(&table.head.cells[0], &abc(), &Options::myst(1));

        // Then
        assert_eq!(outline(&inlines), "{em b}|{link |u}|");
        let spans: Vec<_> = inlines.nodes.iter().map(|node| node.span).collect();
        let columns = [(2, 5), (6, 7), (7, 12), (13, 14)];
        assert_eq!(
            spans,
            columns.map(|(start, end)| span((0, start), (0, end)))
        );
    }

    #[test]
    fn test_target_places_the_label_of_a_reference() {
        // Given
        let definitions = abc();
        for (source, form, label) in [
            ("[x][a]", ReferenceForm::Full, (4, 5)),
            ("[a][]", ReferenceForm::Collapsed, (1, 2)),
            ("![a]", ReferenceForm::Shortcut, (2, 3)),
        ] {
            // When
            let inlines = parse_inline(&text(source), &definitions, &Options::commonmark(1));

            // Then
            let (InlineKind::Link(link) | InlineKind::Image(link)) = &inlines.nodes[0].kind else {
                panic!("a link: {inlines:?}");
            };
            let LinkTarget::Reference {
                form: found,
                label_span,
                ..
            } = link.target
            else {
                panic!("a reference: {link:?}");
            };
            assert_eq!(
                (found, label_span),
                (form, span((0, label.0), (0, label.1)))
            );
        }
    }

    #[test]
    fn test_add_text_joins_what_stands_together() {
        // Given
        let definitions = abc();

        // When
        let inlines = parse_inline(
            &text("a*b [c]] _\nd"),
            &definitions,
            &Options::commonmark(1),
        );

        // Then
        let kinds: Vec<_> = inlines.nodes.iter().map(|node| &node.kind).collect();
        assert_eq!(kinds[0], &InlineKind::Text("a*b "));
        assert_eq!(kinds[2], &InlineKind::Text("] _"));
        assert_eq!(kinds.len(), 5);
    }

    #[test]
    fn test_open_keeps_containers_up_to_the_limit() {
        // Given / When / Then
        assert_eq!(
            limited("*a **b** c*", 2),
            ("{em a {strong b} c}".to_string(), None)
        );
        assert_eq!(
            limited("*a **b** c*", 1),
            ("{em a b c}".to_string(), Some((3, 8)))
        );
        assert_eq!(
            limited("*a **b** c*", 0),
            ("a b c".to_string(), Some((0, 11)))
        );
        assert_eq!(limited("[a](u) *b*", 0), ("a b".to_string(), Some((0, 6))));
    }

    #[test]
    fn test_open_keeps_an_image_at_the_limit_but_nothing_in_it() {
        // Given / When / Then
        assert_eq!(limited("![*a*](u)", 0), ("{image a|u}".to_string(), None));
        assert_eq!(limited("![*a*](u)", 1), ("{image a|u}".to_string(), None));
        assert_eq!(
            limited("![![a](v)](u)", 0),
            ("{image a|u}".to_string(), None)
        );
        assert_eq!(
            limited("**![a](u) *b* **", 1),
            ("**{image a|u} {em b} **".to_string(), None)
        );
        assert_eq!(
            limited("*![a](u) **b***", 1),
            ("{em {image a|u} b}".to_string(), Some((9, 14)))
        );
    }

    #[test]
    fn test_open_allows_any_limit() {
        // Given / When / Then
        assert_eq!(
            limited("![*a*](u)", usize::MAX),
            ("{image {em a}|u}".to_string(), None)
        );
    }

    #[test]
    fn test_build_places_refused_destinations() {
        // Given
        let source = "é[x](\n<file:a>) <javascript:b>";
        let options = Options::commonmark(1);

        // When
        let inlines = parse_inline(&text(source), &abc(), &options);

        // Then
        let expected = [span((1, 0), (1, 8)), span((1, 10), (1, 24))];
        assert_eq!(inlines.refused_destinations, expected);
        assert!(
            inlines
                .nodes
                .iter()
                .all(|node| { matches!(node.kind, InlineKind::Text(_) | InlineKind::SoftBreak) })
        );
    }

    #[test]
    fn test_build_survives_any_depth() {
        // Given
        let depth = 100_000;
        let emphasis = "*a ".repeat(depth) + &"b*".repeat(depth);
        let images = "![".repeat(depth) + &"](u)".repeat(depth);

        for source in [emphasis, images] {
            // When
            let (outline, _) = limited(&source, 20);

            // Then
            assert!(outline.matches('{').count() <= 21);
        }
    }
}
