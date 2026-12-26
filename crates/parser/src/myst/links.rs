//! What a link's or an image's destination means.
//!
//! MyST-Parser decides it in `render_link`. The parser sees only the text, so
//! what stands for a page, a file or a label is not looked up here.

use rinx_ast::{
    AdvisoryTitle, AssetUri, Diagnostic, DiagnosticCode, HyperlinkTarget, ImageOptions, InlineNode,
    LinkAddress, RoleRefusal, Span, TokenKind, TokenModifiers, UnsupportedMarkdown, inline_nodes,
    inline_plain_text,
};
use rinx_markdown::{
    Autolink, AutolinkKind, Link, LinkTarget, ZeroBasedSpan, normalize_link, normalize_link_text,
};

use super::inlines::InlineText;
use crate::blocks::refusal_diagnostic;

/// The schemes of the addresses that `[text](address)` leads to as written:
/// MyST-Parser's default `url_schemes`. As there, their case counts.
const URL_SCHEMES: [&str; 4] = ["http", "https", "mailto", "ftp"];

/// The schemes with which an autolink names something of this project or of an
/// inventory.
const PROJECT_SCHEMES: [&str; 3] = ["inv", "path", "project"];

/// Whether `destination` starts with one of `schemes`.
fn has_scheme(destination: &str, schemes: &[&str]) -> bool {
    let scheme = destination.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| schemes.contains(&scheme))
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
    pub(super) fn link(&self, link: &Link, written: ZeroBasedSpan) -> InlineNode {
        let destination = link.target.destination();
        if !self.all_lead_outside() && !has_scheme(destination, &URL_SCHEMES) {
            let refusal = RoleRefusal::UnsupportedMarkdown(UnsupportedMarkdown::ProjectLink);
            return self.refused(written, refusal);
        }
        let Some(uri) = LinkAddress::new(&normalize_link(destination)) else {
            let refusal = RoleRefusal::UnsupportedMarkdown(UnsupportedMarkdown::ProjectLink);
            return self.refused(written, refusal);
        };
        if !self.can_afford(&link.target) {
            return self.refused(written, RoleRefusal::LinkTotalExceeded);
        }
        self.record_destination(&link.target);
        InlineNode::Hyperlink {
            text: self.nodes(&link.content),
            target: HyperlinkTarget::Uri {
                uri,
                title: advisory_title(&link.target),
            },
            span: self.span(written),
        }
    }

    /// The `autolink` written at `written`.
    pub(super) fn autolink(&self, autolink: &Autolink, written: ZeroBasedSpan) -> InlineNode {
        let destination = autolink.destination();
        if !self.all_lead_outside() && has_scheme(&destination, &PROJECT_SCHEMES) {
            let refusal = RoleRefusal::UnsupportedMarkdown(UnsupportedMarkdown::ProjectLink);
            return self.refused(written, refusal);
        }
        let Some(uri) = LinkAddress::new(&normalize_link(&destination)) else {
            let refusal = RoleRefusal::UnsupportedMarkdown(UnsupportedMarkdown::ProjectLink);
            return self.refused(written, refusal);
        };
        InlineNode::Hyperlink {
            text: vec![InlineNode::Text(autolink_text(autolink))],
            target: HyperlinkTarget::Autolink { uri },
            span: self.span(written),
        }
    }

    /// Whether the library says that every link leads to its address as written.
    const fn all_lead_outside(&self) -> bool {
        self.ctx.parser_config().myst.all_links_external
    }

    /// The image written as `link` at `written`.
    ///
    /// The path of a file is not percent-encoded, as it names a file of the
    /// project and the page encodes it. MyST-Parser encodes it here, and Sphinx
    /// does not find `my image.png`.
    pub(super) fn image(&self, link: &Link, written: ZeroBasedSpan) -> InlineNode {
        let destination = link.target.destination();
        if destination.trim().is_empty() {
            return self.refused(written, RoleRefusal::ImageWithoutAddress);
        }
        if !self.can_afford(&link.target) {
            return self.refused(written, RoleRefusal::LinkTotalExceeded);
        }
        self.record_destination(&link.target);
        InlineNode::InlineImage(Box::new(ImageOptions {
            alt: Some(self.description(link)),
            title: advisory_title(&link.target),
            span: self.span(written),
            ..ImageOptions::new(image_uri(destination))
        }))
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

    /// Whether what `target` copies out of a link definition still fits in the
    /// document.
    fn can_afford(&self, target: &LinkTarget) -> bool {
        match target {
            LinkTarget::Inline { .. } => true,
            LinkTarget::Reference { definition, .. } => self.state.spend_on_link(definition),
        }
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

/// What `autolink` shows: its address, readable.
pub(super) fn autolink_text(autolink: &Autolink) -> String {
    match autolink.kind {
        AutolinkKind::Url => normalize_link_text(&autolink.address),
        AutolinkKind::Email => autolink.address.clone(),
    }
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
    use crate::myst::test_support::{inlines, reported, text};
    use crate::{ParseCtx, load_parser_config, parse};
    use rinx_ast::Node;

    /// The hyperlink to `uri` showing `content`, without its place.
    fn hyperlink(content: Vec<InlineNode>, uri: &str, title: Option<&str>) -> InlineNode {
        InlineNode::Hyperlink {
            text: content,
            target: HyperlinkTarget::Uri {
                uri: LinkAddress::new(uri).expect("an address"),
                title: title.and_then(AdvisoryTitle::new),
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

    #[test]
    fn test_has_scheme_compares_what_stands_before_the_first_colon() {
        // Given
        let destinations = ["https://e.org", "HTTPS://e.org", "https", "a:https:", ""];

        // When / Then
        assert_eq!(
            destinations.map(|destination| has_scheme(destination, &URL_SCHEMES)),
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
    fn test_a_link_into_the_project_is_shown_as_written_and_reported() {
        // Given
        let links = [
            "[a *b*](c.md#d \"e\")",
            "[](#a)",
            "[a]()",
            "[a](HTTPS://e.org)",
            "<project:a.md>",
            "<inv:#a>",
            "<path:a.txt>",
        ];

        for link in links {
            // When
            let nodes = inlines(&format!("x {link} y"));

            // Then
            assert_eq!(nodes, [text("x "), text(link), text(" y")]);
            assert_eq!(
                reported(&format!("x {link} y")),
                [("markdown.unsupported", 1, 3)]
            );
        }
        assert_eq!(
            inlines("[a][b]\n\n[b]: c.md"),
            [text("[a][b]")],
            "a reference is no copy of its definition"
        );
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
                    target: HyperlinkTarget::Uri { uri, .. } | HyperlinkTarget::Autolink { uri },
                    ..
                } => Some(uri.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(addresses, ["b.md#c", "#d", "inv:#e"]);
        assert!(document.diagnostics.is_empty());
    }

    #[test]
    fn test_an_image_that_no_address_may_lead_to_is_a_missing_file() {
        // Given / When / Then
        assert_eq!(
            image_uri("javascript://a"),
            AssetUri::Document("javascript://a".to_string())
        );
    }

    #[test]
    fn test_an_autolink_shows_its_address_without_typography() {
        // Given
        let autolink = |shown: &str, uri: &str| InlineNode::Hyperlink {
            text: vec![text(shown)],
            target: HyperlinkTarget::Autolink {
                uri: LinkAddress::new(uri).expect("an address"),
            },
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
