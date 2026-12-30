//! What becomes of the elements of raw HTML that Markdown can say as well.

use std::ops::Range;

use rinx_ast::{
    AdmonitionKind, Directive, ImageOptions, InlineNode, LinkAddress, Named, Node, RoleRefusal,
    Span, TargetName,
};
use rinx_markdown::{
    Attribute, AttributeName, HtmlAttribute, HtmlTag, HtmlToken, Text, TextPositions,
    ZeroBasedPosition, ZeroBasedSpan, leading_html_tokens,
};

use super::elements::{HtmlAdmonition, HtmlElement, html_elements};
use crate::blocks::{parse_blocks, refusal_diagnostic};
use crate::context::ParseCtx;
use crate::directives::folded_by_class;
use crate::inline::{SourceMap, shown_nodes};
use crate::myst::attributes::Attributes;
use crate::myst::blocks::Lowering;
use crate::myst::inlines::{InlineText, Lowered, read_markdown_text};
use crate::myst::places;

/// The value of the attribute of `tag` that is called `name`, the first as in a
/// browser.
fn value_of<'t>(tag: &'t HtmlTag<'_>, name: &str) -> Option<&'t str> {
    let mut attributes = tag.attributes.iter();
    let found = attributes.find(|attribute| attribute.name == name)?;
    Some(found.value.as_deref().unwrap_or_default())
}

/// The attributes of `tag` but for those called one of `left_out`, as those in
/// braces are read. `place` says where bytes of the HTML stand.
///
/// `name` is the option of a directive, by which MyST-Parser makes a target,
/// and `id` what a link leads to on a page of HTML. Either does.
fn attributes_of(
    tag: &HtmlTag<'_>,
    left_out: &[&str],
    place: impl Fn(&Range<usize>) -> ZeroBasedSpan,
) -> Vec<Attribute> {
    let attributes = tag.attributes.iter();
    let kept = attributes.filter(|attribute| !left_out.contains(&attribute.name.as_str()));
    let read = kept.map(|attribute: &HtmlAttribute| Attribute {
        name: match attribute.name.as_str() {
            "id" | "name" => AttributeName::Id,
            "class" => AttributeName::Class,
            name => AttributeName::Key(name.to_string()),
        },
        value: attribute.value.clone().unwrap_or_default(),
        span: place(&attribute.range),
        value_span: place(&attribute.value_range),
    });
    read.collect()
}

impl InlineText<'_> {
    /// What the HTML `html` written at `written` becomes: an image, if it is the
    /// tag of one and the extension is on.
    pub(in crate::myst) fn html(&self, html: &str, written: ZeroBasedSpan) -> Lowered<'static> {
        self.record_links(html, written);
        let raw = || Lowered::Node(InlineNode::RawHtml(html.to_string()));
        let elements = html_elements(html, self.ctx.markdown_syntax());
        let Some([HtmlElement::Image(tag)]) = elements.as_deref() else {
            return raw();
        };
        if !self.can_show(tag, self.span(written)) {
            return raw();
        }
        let start = self.offset_of(written.start);
        let place = |range: &Range<usize>| {
            let range = start + range.start..start + range.end;
            self.written_at(range).unwrap_or(written)
        };
        let attributes = attributes_of(tag, &["src", "alt"], place);
        self.attributed(&attributes, |mut own| {
            own.normalize_classes(&attributes);
            let options = self.html_image(tag, self.span(written), own);
            Lowered::Node(InlineNode::InlineImage(Box::new(options)))
        })
    }

    /// Records each link that the raw HTML `html`, written at `written`,
    /// makes.
    fn record_links(&self, html: &str, written: ZeroBasedSpan) {
        let start = self.offset_of(written.start);
        for (tag, href) in links_of(html) {
            let tag = start + tag.start..start + tag.end;
            let place = self.written_at(tag).unwrap_or(written);
            self.ctx.record_html_link(&href, self.span(place));
        }
    }

    /// Whether an image of rinx can show the picture that `tag`, written at
    /// `written`, names. What it cannot, such as `javascript:`, stays HTML.
    fn can_show(&self, tag: &HtmlTag<'_>, written: Option<Span>) -> bool {
        let source = value_of(tag, "src").unwrap_or_default();
        let refusal = if source.trim().is_empty() {
            RoleRefusal::ImageWithoutAddress
        } else if !self.can_afford_path() {
            RoleRefusal::LinkTotalExceeded
        } else {
            return LinkAddress::new(source).is_some();
        };
        self.state
            .report(refusal_diagnostic(tag.written, &refusal, written));
        false
    }

    /// The image `tag` with `attributes`, which is written at `written`.
    fn html_image(
        &self,
        tag: &HtmlTag<'_>,
        written: Option<Span>,
        attributes: Attributes<'_>,
    ) -> ImageOptions {
        let source = value_of(tag, "src").unwrap_or_default();
        ImageOptions {
            alt: value_of(tag, "alt").map(str::to_string),
            span: written,
            ..self.image_options(source, None, attributes)
        }
    }
}

impl Lowering<'_, '_> {
    /// The nodes that the HTML `text`, a block, becomes, unless it stays as it
    /// is.
    pub(in crate::myst) fn html_block(&mut self, text: &Text, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let html = text.joined();
        let elements = html_elements(&html, ctx.markdown_syntax()).unwrap_or_default();
        let positions = text.positions();
        let inline = InlineText::new(text, None, self.state, ctx);
        let hidden = elements.iter().filter(|element| match element {
            HtmlElement::Image(tag) => !inline.can_show(tag, tag_span(tag, &positions, ctx)),
            HtmlElement::Admonition(_) => false,
        });
        if elements.is_empty() || hidden.count() > 0 {
            for (tag, href) in links_of(&html) {
                let span = places::span(placed(&tag, &positions), ctx);
                ctx.record_html_link(&href, span);
            }
            return vec![Node::RawHtml {
                html: html.into_owned(),
                block: None,
            }];
        }
        let mut nodes = Vec::with_capacity(elements.len());
        for element in elements {
            let (HtmlElement::Image(tag) | HtmlElement::Admonition(HtmlAdmonition { tag, .. })) =
                &element;
            let written = attributes_of(tag, &["src", "alt"], |range| placed(range, &positions));
            let place = |written| places::span(written, ctx);
            let mut attributes = Attributes::new(&written, &place, self.state);
            attributes.normalize_classes(&written);
            let name = attributes.target(ctx);
            nodes.push(Node::directive(match element {
                HtmlElement::Image(tag) => Directive::Image(Box::new(ImageOptions {
                    name,
                    ..inline.html_image(&tag, tag_span(&tag, &positions, ctx), attributes)
                })),
                HtmlElement::Admonition(found) => {
                    let at = placed(&(found.tag.start..found.tag.start), &positions).start;
                    let ctx = ctx.pinned(at.line, at.column);
                    self.html_admonition(&found, name, attributes, &ctx)
                }
            }));
        }
        nodes
    }

    /// The directive that `found` is, called `name`.
    ///
    /// Its content is written otherwise than it is read, so `ctx` has all of it
    /// where the tag is.
    fn html_admonition(
        &mut self,
        found: &HtmlAdmonition<'_>,
        name: Option<Named<TargetName>>,
        mut attributes: Attributes<'_>,
        ctx: &ParseCtx<'_>,
    ) -> Directive {
        let mut classes = std::mem::take(&mut attributes.classes);
        // The box has it anyway.
        classes.retain(|class| class != "admonition");
        attributes.finish("an admonition");
        let title = found.title.as_deref().unwrap_or("Note").replace('\n', " ");
        let map = SourceMap::single_line(&title, 0, 0);
        let title = shown_nodes(read_markdown_text(&title, &map, ctx), ctx);
        let ctx = ctx.without_section_titles().without_heading_offset();
        let lines: Vec<&str> = found.content.lines().collect();
        Directive::Admonition {
            kind: AdmonitionKind::Admonition,
            title: Some(title),
            collapsible: folded_by_class(&classes),
            classes,
            name,
            body: parse_blocks(&lines, self.section_levels, self.diagnostics, &ctx),
        }
    }
}

/// Where the bytes `range` of a text with `positions` are written.
fn placed(range: &Range<usize>, positions: &TextPositions<'_>) -> ZeroBasedSpan {
    let nowhere = ZeroBasedPosition { line: 0, column: 0 };
    let start = positions.at(range.start).unwrap_or(nowhere);
    ZeroBasedSpan {
        start,
        end: positions.end_at(range.end).unwrap_or(start),
    }
}

/// The bytes of each tag in `html` that a reader can follow, with its
/// address. Those of a comment or a script are no tags. HTML that ends within
/// a piece has the links before it.
fn links_of(html: &str) -> Vec<(Range<usize>, String)> {
    let (tokens, _) = leading_html_tokens(html);
    let links = tokens.into_iter().filter_map(|token| {
        let HtmlToken::Opening(tag) = token else {
            return None;
        };
        if !matches!(tag.name.as_str(), "a" | "area") {
            return None;
        }
        let href = value_of(&tag, "href")?.to_string();
        Some((tag.start..tag.start + tag.written.len(), href))
    });
    links.collect()
}

/// Where `tag` is written in a text with `positions`.
fn tag_span(tag: &HtmlTag<'_>, positions: &TextPositions<'_>, ctx: &ParseCtx<'_>) -> Option<Span> {
    let range = tag.start..tag.start + tag.written.len();
    places::span(placed(&range, positions), ctx)
}

#[cfg(test)]
mod tests {
    use rinx_markdown::{BlockKind, Options, html_tokens, parse};

    use super::*;

    /// The tag that `html` starts with.
    fn tag(html: &str) -> HtmlTag<'_> {
        match html_tokens(html).expect("whole").remove(0) {
            HtmlToken::Opening(tag) => tag,
            token => panic!("a tag: {token:?}"),
        }
    }

    #[test]
    fn test_links_of_takes_the_addresses_of_the_tags_a_reader_follows() {
        // Given
        let html = "<!-- <a href=c> --><A HREF=x>a</a><area href='y'><link href=z><a id=i>";

        // When
        let links: Vec<_> = links_of(html)
            .into_iter()
            .map(|(tag, href)| (&html[tag], href))
            .collect();

        // Then
        assert_eq!(
            links,
            [
                ("<A HREF=x>", "x".to_string()),
                ("<area href='y'>", "y".to_string())
            ]
        );
    }

    #[test]
    fn test_value_of_is_that_of_the_first_attribute() {
        // Given
        let tag = tag("<a b=c B=d e>");

        // When / Then
        assert_eq!(value_of(&tag, "b"), Some("c"));
        assert_eq!(value_of(&tag, "e"), Some(""));
        assert_eq!(value_of(&tag, "f"), None);
    }

    #[test]
    fn test_attributes_of_names_them_as_those_in_braces() {
        // Given
        let tag = tag("<img src=a id=b name=c class=d width>");
        let at = |column| ZeroBasedPosition { line: 0, column };
        let place = |range: &Range<usize>| ZeroBasedSpan {
            start: at(range.start),
            end: at(range.end),
        };

        // When
        let attributes = attributes_of(&tag, &["src"], place);

        // Then
        let shown = attributes.iter().map(|it| (&it.name, it.value.as_str()));
        assert_eq!(
            shown.collect::<Vec<_>>(),
            [
                (&AttributeName::Id, "b"),
                (&AttributeName::Id, "c"),
                (&AttributeName::Class, "d"),
                (&AttributeName::Key("width".to_string()), ""),
            ]
        );
        assert_eq!(attributes[0].span, place(&(11..15)));
        assert_eq!(attributes[0].value_span, place(&(14..15)));
    }

    #[test]
    fn test_a_tag_on_the_second_line_of_a_quote_is_placed_there() {
        // Given
        let blocks = parse("> <div>\n> <img>\n", &Options::myst(9)).blocks;
        let BlockKind::BlockQuote(blocks) = &blocks[0].kind else {
            panic!("a quote: {blocks:?}");
        };
        let BlockKind::Html(text) = &blocks[0].kind else {
            panic!("HTML: {blocks:?}");
        };
        let html = text.joined();
        let mut image = tag(&html[6..]);
        image.start = 6;

        // When
        let positions = text.positions();
        let placed = placed(&(6..11), &positions);
        let span = tag_span(&image, &positions, &ParseCtx::default());

        // Then
        let at = |column| ZeroBasedPosition { line: 1, column };
        assert_eq!((placed.start, placed.end), (at(2), at(7)));
        assert_eq!(span, places::span(placed, &ParseCtx::default()));
    }
}
