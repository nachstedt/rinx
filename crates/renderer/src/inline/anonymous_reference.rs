//! Anonymous (`__`-suffixed) reference and hyperlink rendering.

use rinx_ast::{LinkDestination, Span};
use rinx_index::DocumentHyperlinkTargets;

use crate::link::LinkWriter;
use crate::{BrokenLink, BrokenLinkKind};

/// Renders an anonymous `__` reference to `destination`, the one of the
/// anonymous target it is paired with. Without one, the document has fewer
/// targets than references, and the text is written as a broken link.
pub(super) fn render_inline_anonymous_reference(
    html: &mut LinkWriter<'_>,
    text: &str,
    span: Option<Span>,
    destination: Option<&LinkDestination>,
    document_targets: &DocumentHyperlinkTargets,
    broken_links: &mut Vec<BrokenLink>,
) {
    let Some(destination) = destination else {
        write_broken_link(html, text);
        broken_links.push(BrokenLink {
            kind: BrokenLinkKind::AnonymousReference,
            target: text.to_string(),
            span,
        });
        return;
    };
    render_destination(
        html,
        text,
        destination,
        span,
        document_targets,
        broken_links,
    );
}

/// Renders an anonymous hyperlink (`` `text <destination>`__ ``), which
/// carries its destination and so consumes no anonymous target.
pub(super) fn render_inline_anonymous_hyperlink(
    html: &mut LinkWriter<'_>,
    text: &str,
    destination: &LinkDestination,
    span: Option<Span>,
    document_targets: &DocumentHyperlinkTargets,
    broken_links: &mut Vec<BrokenLink>,
) {
    render_destination(
        html,
        text,
        destination,
        span,
        document_targets,
        broken_links,
    );
}

/// Links `text` to `destination`, following an alias within the document —
/// reported as a broken hyperlink when the name it aliases is not there, or
/// as an ambiguous one when the document defines that name twice.
fn render_destination(
    html: &mut LinkWriter<'_>,
    text: &str,
    destination: &LinkDestination,
    span: Option<Span>,
    document_targets: &DocumentHyperlinkTargets,
    broken_links: &mut Vec<BrokenLink>,
) {
    if let Some(href) = document_targets.destination_href(destination) {
        let text_escaped = html_escape::encode_text(text);
        let href_attr = html_escape::encode_double_quoted_attribute(href);
        html.write_link(format_args!("href=\"{href_attr}\""), text_escaped);
        return;
    }
    write_broken_link(html, text);
    let (kind, target) = match destination {
        LinkDestination::Uri(uri) => (BrokenLinkKind::Hyperlink, uri.clone()),
        LinkDestination::Name(name) => (
            BrokenLinkKind::missed_hyperlink(document_targets, name),
            name.as_str().to_string(),
        ),
    };
    broken_links.push(BrokenLink { kind, target, span });
}

fn write_broken_link(html: &mut LinkWriter<'_>, text: &str) {
    let text_escaped = html_escape::encode_text(text);
    html.write_link(
        format_args!("href=\"#\" class=\"broken-link\""),
        text_escaped,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;

    #[test]
    fn test_render_inline_anonymous_hyperlink_reports_an_alias_of_a_duplicate_as_ambiguous() {
        // Given — `docs` is defined twice in its document.
        let label = || rinx_ast::Node::Target {
            name: rinx_ast::TargetName::new("docs").into(),
            destination: None,
            block: None,
        };
        let doc = rinx_ast::Document::new("page.rst".to_string(), vec![label(), label()]);
        let targets = DocumentHyperlinkTargets::collect(
            &doc,
            &rinx_index::ProjectIndex::default(),
            &rinx_ast::DocumentAnchors::default(),
        );
        let span = Span::new(rinx_ast::Position::new(3, 1), rinx_ast::Position::new(3, 9));
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_anonymous_hyperlink(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            "the docs",
            &LinkDestination::Name(rinx_ast::TargetName::new("docs")),
            Some(span),
            &targets,
            &mut broken_links,
        );

        // Then
        assert_eq!(broken_links[0].span, Some(span));
        assert!(matches!(
            broken_links[0].kind,
            BrokenLinkKind::AmbiguousTarget { .. }
        ));
    }

    #[test]
    fn test_render_inline_anonymous_reference_links_its_destination() {
        // Given
        let destination = LinkDestination::Uri("https://example.com".to_string());
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_anonymous_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            "link text",
            None,
            Some(&destination),
            &DocumentHyperlinkTargets::default(),
            &mut broken_links,
        );

        // Then
        assert_eq!(html, "<a href=\"https://example.com\">link text</a>");
        assert!(broken_links.is_empty(), "{broken_links:?}");
    }

    #[test]
    fn test_render_inline_anonymous_reference_is_broken_without_a_destination() {
        // Given
        let mut html = String::new();
        let mut broken_links = Vec::new();

        // When
        render_inline_anonymous_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            "broken",
            None,
            None,
            &DocumentHyperlinkTargets::default(),
            &mut broken_links,
        );

        // Then
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">broken</a>");
        assert_eq!(
            broken_links,
            vec![BrokenLink {
                kind: BrokenLinkKind::AnonymousReference,
                target: "broken".to_string(),
                span: None,
            }]
        );
    }
}
