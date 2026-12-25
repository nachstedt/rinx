//! What a link's or an image's destination means.
//!
//! MyST-Parser decides it in `render_link`. The parser sees only the text, so
//! what stands for a page, a file or a label is not looked up here.

use rinx_ast::{
    AdvisoryTitle, AssetUri, Diagnostic, DiagnosticCode, FragmentedPath, HyperlinkTarget,
    ImageAlign, ImageOptions, InlineNode, InventoryFilter, Length, LengthOrPercentage, LinkAddress,
    LinkAttributes, MarkdownLink, MarkdownTarget, RoleRefusal, Span, TokenKind, TokenModifiers,
    inline_nodes, inline_plain_text,
};
use rinx_markdown::{
    Autolink, Link, LinkTarget, ZeroBasedSpan, normalize_link, normalize_link_text,
};

use super::attributes::Attributes;
use super::inlines::{InlineText, Lowered};
use crate::blocks::refusal_diagnostic;

/// The schemes of the addresses that `[text](address)` leads to as written:
/// MyST-Parser's default `url_schemes`. As there, their case counts.
const URL_SCHEMES: [&str; 4] = ["http", "https", "mailto", "ftp"];

/// Whether `destination` starts with one of [`URL_SCHEMES`].
fn has_url_scheme(destination: &str) -> bool {
    destination
        .split_once(':')
        .is_some_and(|(scheme, _)| URL_SCHEMES.contains(&scheme))
}

/// Where the destination of a link leads.
#[derive(Debug, PartialEq, Eq)]
enum Destination {
    /// To an address, whatever the project has.
    Address(LinkAddress),
    /// To something that the index has to find.
    Project(MarkdownTarget),
}

impl Destination {
    /// The address `destination`. One that no link may lead to names a path,
    /// which nothing has: it is reported as such, and linked nowhere.
    fn address(destination: &str) -> Self {
        LinkAddress::new(&normalize_link(destination)).map_or_else(
            || Self::Project(MarkdownTarget::Path(FragmentedPath::new(destination))),
            Self::Address,
        )
    }
}

/// What `destination` names in this project or in an inventory, or `None` for
/// an address to be linked as written, by MyST-Parser's order (`render_link`).
///
/// `is_autolink` is whether it stands for itself, mostly in angle brackets, where an unknown
/// scheme makes it an address: `<tel:123>`.
fn project_target(destination: &str, is_autolink: bool) -> Option<MarkdownTarget> {
    if !destination.starts_with('#') && has_url_scheme(destination) {
        return None;
    }
    let destination = readable(destination);
    if let Some(name) = destination.strip_prefix('#') {
        return Some(MarkdownTarget::Name(name.to_string()));
    }
    let target = match destination.split_once(':') {
        Some(("inv", filter)) => {
            let (parts, name) = filter.split_once('#').unwrap_or((filter, ""));
            MarkdownTarget::Inventory(InventoryFilter::new(parts, name))
        }
        Some(("path", path)) => MarkdownTarget::File(path.to_string()),
        Some(("project", path)) => path.strip_prefix('#').map_or_else(
            || MarkdownTarget::Document(FragmentedPath::new(path)),
            |name| MarkdownTarget::Name(name.to_string()),
        ),
        _ if is_autolink => return None,
        _ => MarkdownTarget::Path(FragmentedPath::new(&destination)),
    };
    Some(target)
}

/// `destination` with its percent-encoding undone, as the names of pages and
/// labels are written — but not where that would make it one no link may lead
/// to, `java%73cript:`.
fn readable(destination: &str) -> String {
    let normalized = normalize_link(destination);
    let readable = normalize_link_text(&normalized);
    if LinkAddress::new(&readable).is_some() {
        readable
    } else {
        normalized
    }
}

/// The report of a destination written at `span` that no link may lead to.
///
/// To the grammar such a link is ordinary text, as to markdown-it, so its
/// quotes and dashes are typeset: Sphinx shows it like that as well.
pub(super) fn refused_destination(span: Option<Span>) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::LinkRefusedDestination,
        "no link may lead to a script, a local file or a page made of data; \
         shown as written",
        span,
    )
}

impl InlineText<'_> {
    /// The `link` written at `written`: a hyperlink when it leads to an
    /// address outside of the project.
    pub(super) fn link(&self, link: &Link, written: ZeroBasedSpan) -> Lowered<'static> {
        if !self.can_afford(&link.target) {
            return Lowered::Node(self.refused(written, RoleRefusal::LinkTotalExceeded));
        }
        self.record_destination(&link.target);
        self.attributed(&link.attributes, |mut attributes| {
            let text = self.nodes(&link.content);
            let title = title(&mut attributes, || advisory_title(&link.target));
            let destination = self.destination(link.target.destination(), false, &attributes);
            Lowered::Node(match destination {
                Destination::Project(target) => {
                    self.markdown_link(target, text, title, attributes, written)
                }
                Destination::Address(uri) => InlineNode::Hyperlink {
                    text,
                    target: HyperlinkTarget::Uri {
                        uri,
                        title,
                        attributes: address_attributes(attributes),
                    },
                    span: self.span(written),
                },
            })
        })
    }

    /// The `autolink` written at `written`. One that leads into the project has
    /// no text of its own, so it shows the title of what it reaches.
    pub(super) fn autolink(&self, autolink: &Autolink, written: ZeroBasedSpan) -> Lowered<'static> {
        self.attributed(&autolink.attributes, |mut attributes| {
            let title = title(&mut attributes, || None);
            let destination = self.destination(&autolink.destination(), true, &attributes);
            Lowered::Node(match destination {
                Destination::Project(target) => {
                    self.markdown_link(target, Vec::new(), title, attributes, written)
                }
                Destination::Address(uri) => InlineNode::Hyperlink {
                    text: vec![InlineNode::Text(autolink.text().into_owned())],
                    target: HyperlinkTarget::Autolink {
                        uri,
                        title,
                        attributes: address_attributes(attributes),
                    },
                    span: self.span(written),
                },
            })
        })
    }

    /// Where `destination` leads: to its [`project_target`], unless the library
    /// says that every link leads to its address as written, or the class
    /// `external` among `attributes` does of this one.
    fn destination(
        &self,
        destination: &str,
        is_autolink: bool,
        attributes: &Attributes<'_>,
    ) -> Destination {
        let is_external = self.ctx.myst_config().all_links_external
            || attributes.classes.iter().any(|class| class == "external");
        let target = (!is_external).then(|| project_target(destination, is_autolink));
        target
            .flatten()
            .map(|target| self.ctx.markdown_inclusion().link_target(target))
            .map_or_else(|| Destination::address(destination), Destination::Project)
    }

    /// The link to `target` written at `written`.
    fn markdown_link(
        &self,
        target: MarkdownTarget,
        text: Vec<InlineNode>,
        title: Option<AdvisoryTitle>,
        mut attributes: Attributes<'_>,
        written: ZeroBasedSpan,
    ) -> InlineNode {
        let classes = std::mem::take(&mut attributes.classes);
        attributes.finish("a link into the project");
        InlineNode::MarkdownLink(Box::new(MarkdownLink {
            text,
            target,
            title,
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
        let nodes = self.nodes(&link.content);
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

/// What `attributes` say of a link to an address.
fn address_attributes(mut attributes: Attributes<'_>) -> Option<Box<LinkAttributes>> {
    let mut value = |name| Some(attributes.take(&[name])?.value.clone());
    let (target, rel) = (value("target"), value("rel"));
    let classes = std::mem::take(&mut attributes.classes);
    attributes.finish("a link");
    let own = LinkAttributes {
        classes,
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
    use rinx_ast::Node;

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
    fn test_has_url_scheme_compares_what_stands_before_the_first_colon() {
        // Given
        let destinations = ["https://e.org", "HTTPS://e.org", "https", "a:https:", ""];

        // When / Then
        assert_eq!(
            destinations.map(has_url_scheme),
            [true, false, false, false, false]
        );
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
    fn test_project_target_tells_what_a_destination_names() {
        // Given
        let name = |name: &str| Some(MarkdownTarget::Name(name.to_string()));
        let document = |path| Some(MarkdownTarget::Document(FragmentedPath::new(path)));
        let path = |path| Some(MarkdownTarget::Path(FragmentedPath::new(path)));
        let file = |path: &str| Some(MarkdownTarget::File(path.to_string()));
        let listing =
            |parts, name| Some(MarkdownTarget::Inventory(InventoryFilter::new(parts, name)));
        let cases = [
            ("https://e.org#a", None),
            ("#https://e.org", name("https://e.org")),
            ("#", name("")),
            ("#a%20b#c", name("a b#c")),
            ("#ü", name("ü")),
            ("project:#a", name("a")),
            ("project:a.md", document("a.md")),
            ("project:a.md#b", document("a.md#b")),
            ("path:a%20b.txt#c", file("a b.txt#c")),
            ("inv:#a", listing("", "a")),
            ("inv:key:py:function#a.*", listing("key:py:function", "a.*")),
            ("inv:key", listing("key", "")),
            ("a.md#b", path("a.md#b")),
            ("", path("")),
            ("HTTPS://e.org", path("HTTPS://e.org")),
            ("tel:123", path("tel:123")),
        ];

        // When / Then
        for (destination, target) in cases {
            assert_eq!(project_target(destination, false), target, "{destination}");
        }
    }

    #[test]
    fn test_project_target_takes_an_unknown_scheme_in_an_autolink_for_an_address() {
        // Given
        let cases = [("tel:123", false), ("inv:#a", true), ("project:#a", true)];

        // When / Then
        for (destination, is_target) in cases {
            let target = project_target(destination, true);
            assert_eq!(target.is_some(), is_target, "{destination}");
        }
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
    fn test_readable_keeps_an_encoding_that_hides_a_script() {
        // Given
        let cases = [
            ("a%20b", "a b"),
            ("a b", "a b"),
            ("%C3%BC", "ü"),
            ("java%73cript:x", "java%73cript:x"),
        ];

        // When / Then
        for (destination, expected) in cases {
            assert_eq!(readable(destination), expected);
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
