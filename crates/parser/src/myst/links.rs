//! What a link's or an image's destination means.
//!
//! MyST-Parser decides it in `render_link`. The parser sees only the text, so
//! what stands for a page, a file or a label is not looked up here.

use rinx_ast::{
    AdvisoryTitle, AssetUri, Diagnostic, DiagnosticCode, HyperlinkTarget, ImageAlign, ImageOptions,
    InlineNode, Length, LengthOrPercentage, LinkAddress, LinkAttributes, MarkdownLink,
    MarkdownTarget, RoleRefusal, Span, TokenKind, TokenModifiers, inline_nodes, inline_plain_text,
};
use rinx_markdown::{
    Autolink, Link, LinkTarget, ZeroBasedSpan, normalize_link, normalize_link_text,
};

use super::address_parts::AddressParts;
use super::attributes::Attributes;
use super::destination::{Destination, project_target};
use super::inlines::{InlineText, Lowered};
use crate::blocks::{REFUSED_ADDRESS, refusal_diagnostic};
use crate::parser_config::{AddressConversion, AddressTab};

/// The report of a destination written at `span` that no link may lead to.
///
/// To the grammar such a link is ordinary text, as to markdown-it, so its
/// quotes and dashes are typeset: Sphinx shows it like that as well.
pub(super) fn refused_destination(span: Option<Span>) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::LinkRefusedDestination,
        REFUSED_ADDRESS,
        span,
    )
}

/// What a link shows besides where it leads.
struct Shown<'a> {
    /// Its text, with none for an autolink into the project.
    text: Vec<InlineNode>,
    /// Whether it is an autolink, whose text is its destination.
    is_autolink: bool,
    title: Option<AdvisoryTitle>,
    attributes: Attributes<'a>,
    /// Where its destination is written.
    place: Option<Span>,
}

impl InlineText<'_> {
    /// The `link` written at `written`: a hyperlink when it leads to an
    /// address outside of the project.
    pub(super) fn link(&self, link: &Link, written: ZeroBasedSpan) -> Lowered<'static> {
        if !self.can_afford(&link.target) {
            return Lowered::Node(self.refused(written, RoleRefusal::LinkTotalExceeded));
        }
        self.record_destination(&link.target);
        let place = match &link.target {
            LinkTarget::Inline { destination, .. } => destination
                .as_ref()
                .and_then(|destination| self.span(destination.span)),
            LinkTarget::Reference { definition, .. } => {
                self.state.destination_place(&definition.label)
            }
        };
        self.attributed(&link.attributes, |mut attributes| {
            let shown = Shown {
                text: self.nodes(&link.content),
                is_autolink: false,
                title: title(&mut attributes, || advisory_title(&link.target)),
                attributes,
                place,
            };
            Lowered::Node(self.link_to(link.target.destination(), shown, written))
        })
    }

    /// The `autolink` written at `written`. One that leads into the project has
    /// no text of its own, so it shows the title of what it reaches.
    pub(super) fn autolink(&self, autolink: &Autolink, written: ZeroBasedSpan) -> Lowered<'static> {
        self.attributed(&autolink.attributes, |mut attributes| {
            let shown = Shown {
                text: vec![InlineNode::Text(autolink.text().into_owned())],
                is_autolink: true,
                title: title(&mut attributes, || None),
                attributes,
                place: self.address_place(autolink, written),
            };
            Lowered::Node(self.link_to(&autolink.destination(), shown, written))
        })
    }

    /// Where the address of `autolink`, written at `written`, stands between its
    /// brackets.
    fn address_place(&self, autolink: &Autolink, written: ZeroBasedSpan) -> Option<Span> {
        if !self.source(written).starts_with('<') {
            return None;
        }
        let start = self.offset_of(written.start) + "<".len();
        self.span_of_bytes(start..start + autolink.address.len())
    }

    /// The link to `destination` written at `written`, which has what `shown`
    /// says.
    fn link_to(
        &self,
        destination: &str,
        mut shown: Shown<'_>,
        written: ZeroBasedSpan,
    ) -> InlineNode {
        match self.destination(destination, shown.is_autolink, &shown.attributes) {
            Destination::Project(target) => {
                if shown.is_autolink {
                    shown.text.clear();
                    let (kind, modifiers) = (TokenKind::Reference, TokenModifiers::NONE);
                    self.ctx.record_token(kind, modifiers, shown.place);
                }
                self.ctx
                    .record_link_destination(self.span(written), shown.place);
                self.markdown_link(target, shown, written)
            }
            Destination::Address(uri) => self.hyperlink(uri, &[], shown, written),
            Destination::Converted(conversion) => {
                match self.converted(conversion, destination, &mut shown) {
                    Ok(uri) => self.hyperlink(uri, &conversion.classes, shown, written),
                    Err(refusal) => self.refused(written, refusal),
                }
            }
        }
    }

    /// Where `destination` leads: to its [`project_target`], unless it has one of
    /// the schemes of an address, or the library says that every link leads to its
    /// address as written, or the class `external` among `attributes` does of this
    /// one.
    fn destination(
        &self,
        destination: &str,
        is_autolink: bool,
        attributes: &Attributes<'_>,
    ) -> Destination<'_> {
        let config = self.ctx.myst_config();
        let is_external =
            config.all_links_external || attributes.classes.iter().any(|class| class == "external");
        if is_external {
            return Destination::address(destination);
        }
        // `#` is in no scheme, so `#https://a.org` has none.
        match config.url_schemes.conversion(destination) {
            Some(conversion) if *conversion == AddressConversion::default() => {
                return Destination::address(destination);
            }
            Some(conversion) => return Destination::Converted(conversion),
            None => {}
        }
        project_target(destination, is_autolink)
            .map(|target| self.ctx.markdown_inclusion().link_target(target))
            .map_or_else(|| Destination::address(destination), Destination::Project)
    }

    /// The address that `conversion` makes of `destination`. What it says to show
    /// replaces the text of `shown` if that is not the author's own.
    ///
    /// Its templates may take in the destination any number of times, so what
    /// they give is counted before it is made.
    fn converted(
        &self,
        conversion: &AddressConversion,
        destination: &str,
        shown: &mut Shown<'_>,
    ) -> Result<LinkAddress, RoleRefusal> {
        let destination = normalize_link_text(&normalize_link(destination));
        let parts = AddressParts::of(&destination);
        let fill = |template: &Option<String>| {
            let Some(template) = template else {
                return Ok(None);
            };
            let is_affordable = self.state.spend_on_path(template.len())
                && self
                    .state
                    .spend_on_path(parts.fill(template).map(str::len).sum());
            is_affordable
                .then(|| Some(parts.fill(template).collect::<String>()))
                .ok_or(RoleRefusal::LinkTotalExceeded)
        };
        if !self.state.spend_on_path(conversion.length_of_classes) {
            return Err(RoleRefusal::LinkTotalExceeded);
        }
        let url = fill(&conversion.url)?;
        let url = normalize_link(url.as_deref().unwrap_or(&destination));
        let uri = LinkAddress::new(&url).ok_or(RoleRefusal::RefusedAddress)?;
        if (shown.is_autolink || shown.text.is_empty())
            && let Some(text) = fill(&conversion.title)?
        {
            shown.text = vec![InlineNode::Text(text)];
            shown.is_autolink = false;
        }
        Ok(uri)
    }

    /// The link to the address `uri` written at `written`, with `classes` besides
    /// its own.
    fn hyperlink(
        &self,
        uri: LinkAddress,
        classes: &[String],
        shown: Shown<'_>,
        written: ZeroBasedSpan,
    ) -> InlineNode {
        let title = shown.title;
        let tab = self.ctx.myst_config().address_tab;
        let attributes = address_attributes(shown.attributes, classes, tab);
        InlineNode::Hyperlink {
            text: shown.text,
            target: if shown.is_autolink {
                HyperlinkTarget::Autolink {
                    uri,
                    title,
                    attributes,
                }
            } else {
                HyperlinkTarget::Uri {
                    uri,
                    title,
                    attributes,
                }
            },
            span: self.span(written),
        }
    }

    /// The link to `target` written at `written`.
    fn markdown_link(
        &self,
        target: MarkdownTarget,
        shown: Shown<'_>,
        written: ZeroBasedSpan,
    ) -> InlineNode {
        let mut attributes = shown.attributes;
        let classes = std::mem::take(&mut attributes.classes);
        attributes.finish("a link into the project");
        InlineNode::MarkdownLink(Box::new(MarkdownLink {
            text: shown.text,
            target,
            title: shown.title,
            classes,
            span: self.span(written),
        }))
    }

    /// The image written as `link` at `written`.
    ///
    /// The path of a file is not percent-encoded, as it names a file of the
    /// project and the page encodes it. MyST-Parser encodes it here, and Sphinx
    /// does not find `my image.png`.
    pub(super) fn image(&self, link: &Link, written: ZeroBasedSpan) -> Lowered<'static> {
        let destination = link.target.destination();
        if destination.trim().is_empty() {
            return Lowered::Node(self.refused(written, RoleRefusal::ImageWithoutAddress));
        }
        if !self.can_afford(&link.target) {
            return Lowered::Node(self.refused(written, RoleRefusal::LinkTotalExceeded));
        }
        self.record_destination(&link.target);
        self.attributed(&link.attributes, |attributes| {
            let options = ImageOptions {
                alt: Some(self.description(link)),
                span: self.span(written),
                ..self.image_options(destination, advisory_title(&link.target), attributes)
            };
            Lowered::Node(InlineNode::InlineImage(Box::new(options)))
        })
    }

    /// The image of the picture at `destination` that `attributes` say more of,
    /// among it a `title` other than the one given.
    pub(super) fn image_options(
        &self,
        destination: &str,
        written_title: Option<AdvisoryTitle>,
        mut attributes: Attributes<'_>,
    ) -> ImageOptions {
        let options = ImageOptions {
            title: title(&mut attributes, || written_title),
            width: attributes.read(&["width", "w"], WIDTH, |width| {
                LengthOrPercentage::new(width).ok()
            }),
            height: attributes.read(&["height", "h"], HEIGHT, |height| Length::new(height).ok()),
            align: attributes.read(&["align", "a"], ALIGN, ImageAlign::parse),
            classes: std::mem::take(&mut attributes.classes),
            ..ImageOptions::new(self.image_uri(destination))
        };
        attributes.finish("an image");
        options
    }

    /// The text of an image's description, on one line, as an attribute has no
    /// markup. MyST-Parser leaves out what stands in backticks and joins lines
    /// without a space.
    ///
    /// Markup without a meaning is shown as written here too, and has no node
    /// by which it could be reported later.
    fn description(&self, link: &Link) -> String {
        let nodes = self.ctx.without_html_links(|| self.nodes(&link.content));
        for node in inline_nodes(&nodes) {
            if let InlineNode::RefusedRole {
                text,
                refusal,
                span,
            } = node
            {
                self.state.report(refusal_diagnostic(text, refusal, *span));
            }
        }
        inline_plain_text(&nodes).replace('\n', " ")
    }

    /// The picture that an image leads to by `destination`: see [`image_uri`]. The
    /// path of a file starts where the included file says it does.
    fn image_uri(&self, destination: &str) -> AssetUri {
        match image_uri(destination) {
            AssetUri::Document(path) => {
                AssetUri::Document(self.ctx.markdown_inclusion().image_path(path))
            }
            address @ AssetUri::External(_) => address,
        }
    }

    /// Whether what `target` copies out of a link definition, and the directory
    /// an included file puts in front of its path, still fit in the document.
    fn can_afford(&self, target: &LinkTarget) -> bool {
        if !self.can_afford_path() {
            return false;
        }
        match target {
            LinkTarget::Inline { .. } => true,
            LinkTarget::Reference { definition, .. } => self.state.spend_on_link(definition),
        }
    }

    /// Whether the directory an included file puts in front of a path still fits.
    pub(super) fn can_afford_path(&self) -> bool {
        let added = self.ctx.markdown_inclusion().added_length();
        added == 0 || self.state.spend_on_path(added)
    }

    /// Records where `target` names its destination, for an editor colouring
    /// it.
    fn record_destination(&self, target: &LinkTarget) {
        let written = match target {
            LinkTarget::Inline { destination, .. } => destination.as_ref().map(|found| found.span),
            LinkTarget::Reference { label_span, .. } => Some(*label_span),
        };
        let span = written.and_then(|written| self.span(written));
        self.ctx
            .record_token(TokenKind::Reference, TokenModifiers::NONE, span);
    }
}

/// The picture that an image leads to by `destination`: an address, or a file of
/// the project, which it also is taken for where no address may be used. No
/// project has such a file, so the build reports it.
fn image_uri(destination: &str) -> AssetUri {
    match AssetUri::new(destination) {
        AssetUri::External(uri) => LinkAddress::new(&normalize_link(&uri)).map_or_else(
            || AssetUri::Document(uri),
            |address| AssetUri::External(address.as_str().to_string()),
        ),
        file @ AssetUri::Document(_) => file,
    }
}

/// What the size of an image may be.
const WIDTH: &str = "a length, such as `10em`, or a percentage";
const HEIGHT: &str = "a length, such as `10em`";
const ALIGN: &str = "`left`, `center` or `right`";

/// What is shown when the pointer rests on an element: the `title` among its
/// `attributes`, or else what `written` gives.
fn title(
    attributes: &mut Attributes<'_>,
    written: impl FnOnce() -> Option<AdvisoryTitle>,
) -> Option<AdvisoryTitle> {
    attributes
        .take(&["title"])
        .map_or_else(written, |title| AdvisoryTitle::new(title.value.as_str()))
}

/// What `attributes` say of a link to an address, which also has `classes` and is
/// opened in `tab` unless they say otherwise.
fn address_attributes(
    mut attributes: Attributes<'_>,
    classes: &[String],
    tab: AddressTab,
) -> Option<Box<LinkAttributes>> {
    let mut value = |name, of_new_tab: &str| {
        let written = attributes
            .take(&[name])
            .map(|written| written.value.clone());
        written.or_else(|| (tab == AddressTab::New).then(|| of_new_tab.to_string()))
    };
    let target = value("target", "_blank");
    let rel = value("rel", "noreferrer noopener");
    let mut own = std::mem::take(&mut attributes.classes);
    attributes.finish("a link");
    own.extend_from_slice(classes);
    let own = LinkAttributes {
        classes: own,
        target,
        rel,
    };
    own.boxed()
}

/// The title `target` is given.
fn advisory_title(target: &LinkTarget) -> Option<AdvisoryTitle> {
    target
        .title()
        .and_then(|title| AdvisoryTitle::new(title.text.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{extended_inlines, inlines, reported, text};
    use crate::{ParseCtx, load_parser_config, parse};
    use rinx_ast::{FragmentedPath, Node};

    /// The hyperlink to `uri` showing `content`, without its place.
    fn hyperlink(content: Vec<InlineNode>, uri: &str, title: Option<&str>) -> InlineNode {
        InlineNode::Hyperlink {
            text: content,
            target: HyperlinkTarget::Uri {
                uri: LinkAddress::new(uri).expect("an address"),
                title: title.and_then(AdvisoryTitle::new),
                attributes: None,
            },
            span: None,
        }
    }

    /// The image of the only node of `source`, without its place.
    fn image(source: &str) -> ImageOptions {
        match inlines(source).as_slice() {
            [InlineNode::InlineImage(options)] => (**options).clone(),
            nodes => panic!("an image: {nodes:?}"),
        }
    }

    /// The link to `target` showing `content`, without its place.
    fn markdown_link(content: Vec<InlineNode>, target: MarkdownTarget) -> InlineNode {
        InlineNode::MarkdownLink(Box::new(MarkdownLink {
            text: content,
            target,
            title: None,
            span: None,
            classes: Vec::new(),
        }))
    }

    #[test]
    fn test_an_address_makes_a_hyperlink() {
        // Given / When / Then
        assert_eq!(
            inlines("[a *b*](https://é.org/ü?a=b \"A -- 'title'\")"),
            [hyperlink(
                vec![text("a "), InlineNode::Emphasis(vec![text("b")])],
                "https://xn--9ca.org/%C3%BC?a=b",
                Some("A -- 'title'")
            )]
        );
        assert_eq!(
            inlines("[](mailto:a@b.org)"),
            [hyperlink(Vec::new(), "mailto:a@b.org", None)]
        );
        assert_eq!(
            inlines("[a][B] [b]\n\n[b]: ftp://e.org 't'"),
            [
                hyperlink(vec![text("a")], "ftp://e.org", Some("t")),
                text(" "),
                hyperlink(vec![text("b")], "ftp://e.org", Some("t"))
            ]
        );
    }

    #[test]
    fn test_an_address_that_no_link_may_have_leads_nowhere() {
        // Given
        let script = "javascript:a";

        // When / Then — the grammar takes no such link, so none gets here
        assert_eq!(
            Destination::address("é"),
            Destination::Address(LinkAddress::new("%C3%A9").expect("an address"))
        );
        assert_eq!(
            Destination::address(script),
            Destination::Project(MarkdownTarget::Path(FragmentedPath::new(script)))
        );
        assert_eq!(
            image_uri("javascript://a"),
            AssetUri::Document("javascript://a".to_string())
        );
    }

    #[test]
    fn test_what_the_grammar_allows_is_an_address_and_the_reverse() {
        for written in [
            "javascript:a",
            "VBScript:a",
            "file:a",
            "data:a",
            "data:image/png,a",
            "data:image/PNG;a",
            "data:image/webp;a",
            "data:image/svg+xml;a",
            "tel:a",
            "a",
        ] {
            // Given / When
            let is_link = !matches!(
                inlines(&format!("[]({written})")).as_slice(),
                [InlineNode::Text(_)]
            );

            // Then
            assert_eq!(is_link, LinkAddress::new(written).is_some(), "{written}");
        }
    }

    #[test]
    fn test_a_link_into_the_project_holds_its_text_and_title() {
        // Given
        let path = |path| MarkdownTarget::Path(FragmentedPath::new(path));
        let titled = InlineNode::MarkdownLink(Box::new(MarkdownLink {
            text: vec![text("a "), InlineNode::Emphasis(vec![text("b")])],
            target: path("c.md#d"),
            title: AdvisoryTitle::new("e"),
            span: None,
            classes: Vec::new(),
        }));

        // When / Then
        assert_eq!(inlines("[a *b*](c.md#d \"e\")"), [titled]);
        assert_eq!(
            inlines("[](#a)<project:#b> [c] [\"d\"][c]\n\n[c]: e.md"),
            [
                markdown_link(Vec::new(), MarkdownTarget::Name("a".to_string())),
                markdown_link(Vec::new(), MarkdownTarget::Name("b".to_string())),
                text(" "),
                markdown_link(vec![text("c")], path("e.md")),
                text(" "),
                markdown_link(vec![text("\u{201c}d\u{201d}")], path("e.md")),
            ]
        );
        assert_eq!(reported("[a](b.md) [](#c) <inv:#d>"), []);
    }

    #[test]
    fn test_every_link_leads_outside_where_the_library_says_so() {
        // Given
        let config = load_parser_config("[myst]\nall_links_external = true\n").expect("valid");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let source = "[a](b.md#c) [](#d) <inv:#e>";

        // When
        let document = parse("a.md", source, &ctx).document;

        // Then
        let Some(Node::Paragraph { content, .. }) = document.nodes.first() else {
            panic!("a paragraph: {:?}", document.nodes);
        };
        let addresses: Vec<&str> = content
            .iter()
            .filter_map(|node| match node {
                InlineNode::Hyperlink {
                    target: HyperlinkTarget::Uri { uri, .. } | HyperlinkTarget::Autolink { uri, .. },
                    ..
                } => Some(uri.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(addresses, ["b.md#c", "#d", "inv:#e"]);
        assert!(document.diagnostics.is_empty());
    }

    #[test]
    fn test_an_autolink_shows_its_address_without_typography() {
        // Given
        let autolink = |shown: &str, uri: &str| InlineNode::Hyperlink {
            text: vec![text(shown)],
            target: HyperlinkTarget::autolink(LinkAddress::new(uri).expect("an address")),
            span: None,
        };

        // When / Then
        assert_eq!(
            inlines("<https://e.org/a--ü>"),
            [autolink("https://e.org/a--ü", "https://e.org/a--%C3%BC")]
        );
        assert_eq!(
            inlines("<a@b.org>"),
            [autolink("a@b.org", "mailto:a@b.org")]
        );
        assert_eq!(inlines("<foo:bar>"), [autolink("foo:bar", "foo:bar")]);
        for (source, shown, uri) in [
            ("e.org/a--ü", "e.org/a--ü", "http://e.org/a--%C3%BC"),
            ("a@e.org", "a@e.org", "mailto:a@e.org"),
            ("//e.org", "//e.org", "//e.org"),
            ("xmpp:a@e.org", "xmpp:a@e.org", "xmpp:a@e.org"),
        ] {
            assert_eq!(extended_inlines(source), [autolink(shown, uri)]);
        }
    }

    #[test]
    fn test_an_image_has_its_path_as_written_and_an_address_encoded() {
        // Given / When / Then
        assert_eq!(
            image("![a](<my é.png> \"t\")"),
            ImageOptions {
                alt: Some("a".to_string()),
                title: AdvisoryTitle::new("t"),
                ..ImageOptions::new(AssetUri::Document("my é.png".to_string()))
            }
        );
        assert_eq!(
            image("![](https://e.org/é.png)").uri,
            AssetUri::External("https://e.org/%C3%A9.png".to_string())
        );
        assert_eq!(image("![a]\n\n[a]: b.png").uri.as_written(), "b.png");
    }

    #[test]
    fn test_a_description_is_the_plain_text_on_one_line() {
        // Given
        let source = "![*a* `b`\nc\\\nd ![e](f.png) <b>g</b> \"h\" {i}`j`](k.png)";

        // When
        let image = image(source);

        // Then
        assert_eq!(image.alt.as_deref(), Some("a b c d e g \"h\" {i}`j`"));
        assert_eq!(reported(source), [("interpreted.unknown-role", 3, 28)]);
        assert_eq!(super::tests::image("![](a.png)").alt.as_deref(), Some(""));
    }

    #[test]
    fn test_an_image_without_address_is_shown_as_written() {
        // Given / When / Then
        assert_eq!(inlines("a ![b]()"), [text("a "), text("![b]()")]);
        assert_eq!(reported("a ![b]()"), [("image.no-destination", 1, 3)]);
        assert_eq!(reported("![b](<  >)"), [("image.no-destination", 1, 1)]);
    }

    #[test]
    fn test_a_refused_destination_is_reported_once() {
        // Given — the line of the second is read as a definition and as text
        let texts = [
            ("[a](javascript:b)", (1, 5)),
            ("[a]: file:///b", (1, 6)),
            ("x\n\n> [a]: <vbscript:b>", (3, 8)),
        ];

        for (source, (line, column)) in texts {
            // When
            let found = reported(source);

            // Then
            assert_eq!(found, [("link.refused-destination", line, column)]);
        }
        assert_eq!(inlines("[a](javascript:b)"), [text("[a](javascript:b)")]);
    }

    #[test]
    fn test_only_a_refused_destination_is_typeset_as_with_sphinx() {
        // Given / When / Then
        assert_eq!(
            inlines("[it's -- \"x\"](javascript:a--b)"),
            [text(
                "[it\u{2019}s \u{2013} \u{201c}x\u{201d}](javascript:a\u{2013}b)"
            )]
        );
        assert_eq!(inlines("![it's -- \"x\"]()"), [text("![it's -- \"x\"]()")]);
    }

    #[test]
    fn test_references_cost_the_encoded_address() {
        // Given — a megabyte that is three when encoded
        let long = "ä".repeat(1 << 19);
        let source = format!("{}\n\n[it's]: https://e.org/{long}", "[it's] ".repeat(9));

        // When
        let content = inlines(&source);

        // Then
        let links = content
            .iter()
            .filter(|node| matches!(node, InlineNode::Hyperlink { .. }));
        assert_eq!(links.count(), 5);
        assert!(inline_plain_text(&content).ends_with("[it's] [it's]"));
    }

    #[test]
    fn test_references_to_a_long_address_have_a_limit() {
        // Given — 40 times a megabyte
        let source = format!(
            "{}\n\n[a]: https://e.org/{}",
            "[a] ".repeat(40),
            "x".repeat(1 << 20)
        );

        // When
        let document = crate::parse_document("a.md", &source);

        // Then
        let rinx_ast::Node::Paragraph { content, .. } = &document.nodes[0] else {
            panic!("a paragraph");
        };
        let links = content
            .iter()
            .filter(|node| matches!(node, InlineNode::Hyperlink { .. }));
        assert_eq!(links.count(), 15);
        assert_eq!(document.diagnostics.len(), 25);
        assert_eq!(reported(&source)[0], ("link.total-exceeded", 1, 1 + 15 * 4));
        assert!(inline_plain_text(content).ends_with("[a] [a]"));
    }
}
