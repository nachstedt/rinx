//! Hyperlink rendering.

use std::fmt::Write as _;

use rinx_ast::{AdvisoryTitle, HyperlinkTarget, LinkDestination, NonEmptyVector, Span, TargetName};
use rinx_index::{DocumentHyperlinkTargets, NamesView};

use super::reference::label_reference_target;
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget};

/// The attributes of a hyperlink's `<a>`, escaped: it leads to the destination
/// written in it (`` `text <destination>`_ ``, `[text](uri "title")`), or to the
/// target its name stands for in this document — see
/// [`DocumentHyperlinkTargets`]. `None` for a name that leads nowhere, which is
/// reported as a broken link.
pub(super) fn hyperlink_attributes(
    target: &HyperlinkTarget,
    span: Option<Span>,
    document_targets: &DocumentHyperlinkTargets,
    broken_links: &mut Vec<BrokenLink>,
) -> Option<String> {
    let (href, title, written) = match target {
        HyperlinkTarget::Uri {
            uri,
            title,
            attributes,
        }
        | HyperlinkTarget::Autolink {
            uri,
            title,
            attributes,
        } => (uri.as_str(), title.as_ref(), attributes.as_deref()),
        HyperlinkTarget::Embedded {
            destination: LinkDestination::Uri(uri),
            ..
        } => (uri.as_str(), None, None),
        HyperlinkTarget::Reference(name)
        | HyperlinkTarget::Embedded {
            destination: LinkDestination::Name(name),
            ..
        } => {
            let Some(href) = document_targets.href(name) else {
                broken_links.push(BrokenLink {
                    kind: BrokenLinkKind::missed_hyperlink(document_targets, name),
                    target: name.as_str().to_string(),
                    span,
                });
                return None;
            };
            (href, None, None)
        }
    };
    let written = written.cloned().unwrap_or_default();
    let mut attributes = String::new();
    if !written.classes.is_empty() {
        push_attribute(&mut attributes, "class", &written.classes.join(" "));
    }
    push_attribute(&mut attributes, "href", href);
    let others = [
        ("title", title.map(AdvisoryTitle::as_str)),
        ("target", written.target.as_deref()),
        ("rel", written.rel.as_deref()),
    ];
    for (name, value) in others {
        if let Some(value) = value {
            push_attribute(&mut attributes, name, value);
        }
    }
    Some(attributes)
}

/// Adds the attribute `name` with `value`, which is escaped, to `attributes`.
fn push_attribute(attributes: &mut String, name: &str, value: &str) {
    if !attributes.is_empty() {
        attributes.push(' ');
    }
    let value = html_escape::encode_double_quoted_attribute(value);
    let _ = write!(attributes, "{name}=\"{value}\"");
}

/// Where a named reference passing through `chain` in the page at
/// `doc_path` leads, when it is a label: the last name, an internal target of
/// that page. `None` for a section, which
/// is no label, and for every reference the page draws broken.
pub(crate) fn named_reference_target(
    names: NamesView<'_>,
    chain: &NonEmptyVector<TargetName>,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    let label = chain.as_slice().last()?;
    if names
        .target(label)
        .is_none_or(|defined| defined != doc_path)
    {
        return None;
    }
    Some(label_reference_target(
        names,
        label,
        label.as_str(),
        doc_path,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{LinkState, LinkWriter};
    use crate::test_support::{names_mut, seen};
    use rinx_ast::{AdvisoryTitle, Document, LinkAddress, Node, TargetName};
    use rinx_index::ProjectIndex;

    /// Renders a reference to `target` shown as `display`, written in a
    /// document at `page.rst` holding `nodes`, against `index`.
    fn render(
        display: &str,
        target: &HyperlinkTarget,
        nodes: Vec<Node>,
        index: &ProjectIndex,
    ) -> (String, Vec<BrokenLink>) {
        let doc = Document::new("page.rst".to_string(), nodes);
        let anchors = rinx_ast::DocumentAnchors::of(&doc.nodes);
        let document_targets = DocumentHyperlinkTargets::collect(&doc, seen(index), &anchors);
        let mut broken_links = Vec::new();
        let attributes = hyperlink_attributes(target, None, &document_targets, &mut broken_links);
        let mut html = String::new();
        let mut writer = LinkWriter::new(&mut html, LinkState::Outside);
        match attributes {
            Some(attributes) => writer.write_link(format_args!("{attributes}"), display),
            None => writer.write_broken_link("#", display),
        }
        (html, broken_links)
    }

    #[test]
    fn test_hyperlink_attributes_direct_http_uri() {
        // When
        let (html, _) = render(
            "Click here",
            &HyperlinkTarget::embedded(LinkDestination::Uri("https://example.com".to_string())),
            Vec::new(),
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"https://example.com\">Click here</a>");
    }

    #[test]
    fn test_hyperlink_attributes_direct_mailto_uri() {
        // When
        let (html, _) = render(
            "Email us",
            &HyperlinkTarget::embedded(LinkDestination::Uri(
                "mailto:hello@example.com".to_string(),
            )),
            Vec::new(),
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"mailto:hello@example.com\">Email us</a>");
    }

    #[test]
    fn test_hyperlink_attributes_are_those_written_and_escaped() {
        // Given
        let own = rinx_ast::LinkAttributes {
            classes: vec!["a".to_string(), "\"b\"".to_string()],
            target: Some("_blank".to_string()),
            rel: Some("\" onclick=\"x".to_string()),
        };
        let uri = LinkAddress::new("/u").expect("an address");
        let target = HyperlinkTarget::Autolink {
            uri,
            title: AdvisoryTitle::new("T"),
            attributes: own.boxed(),
        };

        // When
        let (html, _) = render("t", &target, Vec::new(), &ProjectIndex::default());

        // Then
        assert_eq!(
            html,
            "<a class=\"a &quot;b&quot;\" href=\"/u\" title=\"T\" target=\"_blank\" \
             rel=\"&quot; onclick=&quot;x\">t</a>"
        );
    }

    #[test]
    fn test_push_attribute_separates_and_escapes() {
        // Given
        let mut attributes = String::new();

        // When
        push_attribute(&mut attributes, "a", "1");
        push_attribute(&mut attributes, "b", "\"&");

        // Then
        assert_eq!(attributes, "a=\"1\" b=\"&quot;&amp;\"");
    }

    #[test]
    fn test_hyperlink_attributes_of_a_link_that_names_nothing() {
        // Given
        for (title, expected) in [
            (None, "<a href=\"/a?b&amp;c\">a</a>"),
            (
                Some("\"b\"\n<c>"),
                "<a href=\"/a?b&amp;c\" title=\"&quot;b&quot;\n&lt;c&gt;\">a</a>",
            ),
        ] {
            let target = HyperlinkTarget::Uri {
                uri: LinkAddress::new("/a?b&c").expect("an address"),
                title: title.and_then(AdvisoryTitle::new),
                attributes: None,
            };

            // When
            let (html, broken) = render("a", &target, Vec::new(), &ProjectIndex::default());

            // Then
            assert_eq!(html, expected);
            assert_eq!(broken, []);
        }
    }

    #[test]
    fn test_hyperlink_attributes_of_an_address() {
        // Given
        let target =
            HyperlinkTarget::autolink(LinkAddress::new("mailto:a@b.org").expect("an address"));

        // When
        let (html, broken) = render("a@b.org", &target, Vec::new(), &ProjectIndex::default());

        // Then
        assert_eq!(html, "<a href=\"mailto:a@b.org\">a@b.org</a>");
        assert_eq!(broken, []);
    }

    #[test]
    fn test_hyperlink_attributes_reports_a_name_given_two_urls_as_ambiguous() {
        // Given
        let external = |uri: &str| Node::Target {
            name: TargetName::new("ext").into(),
            destination: Some(rinx_ast::LinkDestination::Uri(uri.to_string())),
            block: None,
        };
        let nodes = vec![external("https://a.example"), external("https://b.example")];

        // When
        let (html, broken) = render(
            "ext",
            &HyperlinkTarget::Reference(TargetName::new("ext")),
            nodes,
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">ext</a>");
        assert_eq!(
            broken[0].kind,
            BrokenLinkKind::AmbiguousTarget {
                documents: vec!["page.rst".to_string()]
            }
        );
    }

    #[test]
    fn test_hyperlink_attributes_documents_own_external_target() {
        // Given
        let nodes = vec![Node::Target {
            name: TargetName::new("Python").into(),
            destination: Some(rinx_ast::LinkDestination::Uri(
                "https://python.org".to_string(),
            )),
            block: None,
        }];

        // When
        let (html, _) = render(
            "Python",
            &HyperlinkTarget::Reference(TargetName::new("Python")),
            nodes,
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"https://python.org\">Python</a>");
    }

    #[test]
    fn test_hyperlink_attributes_label_of_this_document() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("my-label"), "page.rst".to_string());

        // When
        let (html, broken_links) = render(
            "See below",
            &HyperlinkTarget::Reference(TargetName::new("my-label")),
            Vec::new(),
            &index,
        );

        // Then
        assert_eq!(html, "<a href=\"#my-label\">See below</a>");
        assert!(broken_links.is_empty());
    }

    #[test]
    fn test_hyperlink_attributes_section_title_of_this_document() {
        // Given
        let nodes = vec![Node::Heading {
            slug: None,
            name: None,
            level: 1,
            text: vec![rinx_ast::InlineNode::Text("Getting Started".to_string())],
            block: None,
            classes: Vec::new(),
        }];

        // When
        let (html, _) = render(
            "Getting Started",
            &HyperlinkTarget::Reference(TargetName::new("Getting Started")),
            nodes,
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"#getting-started\">Getting Started</a>");
    }

    #[test]
    fn test_hyperlink_attributes_breaks_on_a_label_of_another_document() {
        // Given — CPython's `hashlib.rst` writes `constants`_ for a label in
        // another document; docutils, and so Sphinx, reports it unknown.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("constants"), "other.rst".to_string());

        // When
        let (html, broken_links) = render(
            "constants",
            &HyperlinkTarget::Reference(TargetName::new("constants")),
            Vec::new(),
            &index,
        );

        // Then
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">constants</a>");
        assert_eq!(broken_links.len(), 1);
    }

    #[test]
    fn test_hyperlink_attributes_broken_link_when_not_found() {
        // When
        let (html, broken_links) = render(
            "No target",
            &HyperlinkTarget::Reference(TargetName::new("no-target")),
            Vec::new(),
            &ProjectIndex::default(),
        );

        // Then
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">No target</a>");
        assert_eq!(
            broken_links,
            vec![BrokenLink {
                kind: BrokenLinkKind::Hyperlink,
                target: "no-target".to_string(),
                span: None,
            }]
        );
    }
}
