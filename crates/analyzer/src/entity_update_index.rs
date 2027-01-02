//! Recording a document's `.. entity-update::` directives in the project
//! index, each with a body that can be read without the document around it.
//!
//! An entity's template shows the justification of every update made to it,
//! which another document may have written. What that document alone knows
//! about the body therefore travels with it: the scope it starts in, how many
//! captioned elements precede it, the numbers of its equations without a
//! label, and where its `` `name`_ `` and `` `text`__ `` references lead,
//! which docutils resolves among the targets of their own document only.
//! Everything else a body refers to is found in the project index.

use rinx_ast::{
    AnonymousLinks, Child, ChildMut, Directive, Document, DocumentAnchors, EnumerableElement,
    HyperlinkTarget, ImageOptions, ImageTarget, InlineNode, LinkDestination, Namespace, Node,
    enumerable_elements, for_each_child, for_each_child_mut, for_each_inline_node_mut,
    inline_nodes, walk_nodes,
};
use rinx_index::{DocumentHyperlinkTargets, EntityUpdateRecord, ProjectIndex};
use rinx_scope::DocumentScopes;

/// Records every entity update of `doc`, in document order.
///
/// `index` must already hold every other thing the document defines, since a
/// body's references are resolved against it.
pub(super) fn index_entity_updates(
    doc: &Document,
    anchors: &DocumentAnchors,
    scopes: &DocumentScopes,
    index: &mut ProjectIndex,
) {
    let mut updates = Vec::new();
    walk_nodes(&doc.nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::EntityUpdate(update),
            ..
        } = node
        {
            updates.push(&**update);
        }
    });
    if updates.is_empty() {
        return;
    }
    let targets =
        DocumentHyperlinkTargets::collect(doc, index.names_seen_from(&Namespace::UNNAMED), anchors);
    // The same call the page makes, so an internal target's id is the page's.
    let anonymous = AnonymousLinks::of(&doc.nodes, &mut anchors.allocator());
    let captioned = enumerable_elements(&doc.nodes);
    for update in updates {
        let mut destinations = Vec::new();
        collect_anonymous_destinations(&update.body, &anonymous, &mut destinations);
        let mut recorded = update.clone();
        BodyLinks {
            targets: &targets,
            anonymous: destinations.into_iter(),
        }
        .settle(&mut recorded.body);
        index.entity_updates.push(EntityUpdateRecord {
            doc_path: doc.path.clone(),
            update: recorded,
            scope: scopes.body_scope(update).clone(),
            captions_before: captions_before(&captioned, &update.body),
            unlabelled_equations: anchors.unlabelled_equations_in(&update.body),
        });
    }
}

/// The position in `captioned`, the document's captioned elements, of the
/// first one in `body`, a part of it — 0 for a body without any.
fn captions_before(captioned: &[EnumerableElement<'_>], body: &[Node]) -> usize {
    enumerable_elements(body)
        .first()
        .and_then(|first| {
            captioned
                .iter()
                .position(|element| std::ptr::eq(element.directive, first.directive))
        })
        .unwrap_or_default()
}

/// Adds the destination `links` gives each anonymous reference in `nodes`, in
/// the order they are written.
fn collect_anonymous_destinations(
    nodes: &[Node],
    links: &AnonymousLinks,
    destinations: &mut Vec<Option<LinkDestination>>,
) {
    for node in nodes {
        for_each_child(node, &mut |child| match child {
            Child::Nodes(children) => collect_anonymous_destinations(children, links, destinations),
            Child::Inline(inlines) => destinations.extend(
                inline_nodes(inlines)
                    .filter(|inline| matches!(inline, InlineNode::AnonymousReference { .. }))
                    .map(|reference| links.destination_of(reference).cloned()),
            ),
        });
    }
}

/// Where the references of one update's body lead that only its document can
/// say.
struct BodyLinks<'a> {
    targets: &'a DocumentHyperlinkTargets,
    /// The destination of each anonymous reference still to be met, in the
    /// order they are written.
    anonymous: std::vec::IntoIter<Option<LinkDestination>>,
}

impl BodyLinks<'_> {
    /// Writes into every such reference in `nodes` the URI it leads to. One
    /// that leads nowhere stays as written, to be reported as such.
    fn settle(&mut self, nodes: &mut [Node]) {
        for node in nodes {
            match node {
                Node::Directive {
                    directive: Directive::Image(image),
                    ..
                } => self.settle_image(image),
                Node::Directive {
                    directive: Directive::Figure(figure),
                    ..
                } => self.settle_image(&mut figure.image),
                _ => {}
            }
            for_each_child_mut(node, &mut |child| match child {
                ChildMut::Nodes(children) => self.settle(children),
                ChildMut::Inline(inlines) => {
                    for_each_inline_node_mut(inlines, &mut |inline| self.settle_inline(inline));
                }
            });
        }
    }

    /// [`Self::settle`] for one inline node, without the content it holds.
    fn settle_inline(&mut self, inline: &mut InlineNode) {
        match inline {
            InlineNode::Hyperlink { target, .. } => {
                let written = match &*target {
                    HyperlinkTarget::Reference(name) => LinkDestination::Name(name.clone()),
                    HyperlinkTarget::Embedded { destination, .. } => destination.clone(),
                    // It leads where it says, whatever its document defines.
                    HyperlinkTarget::Uri { .. } | HyperlinkTarget::Autolink { .. } => return,
                };
                if let Some(uri) = self.targets.destination_href(&written) {
                    *target = HyperlinkTarget::embedded(LinkDestination::Uri(uri.to_string()));
                }
            }
            InlineNode::AnonymousHyperlink { target, .. } => {
                if let Some(uri) = self.targets.destination_href(target).map(str::to_string) {
                    *target = LinkDestination::Uri(uri);
                }
            }
            InlineNode::AnonymousReference { text, span } => {
                let Some(destination) = self.anonymous.next().flatten() else {
                    return;
                };
                let target = self
                    .targets
                    .destination_href(&destination)
                    .map(|uri| LinkDestination::Uri(uri.to_string()))
                    .unwrap_or(destination);
                *inline = InlineNode::AnonymousHyperlink {
                    text: std::mem::take(text),
                    target,
                    span: *span,
                };
            }
            InlineNode::InlineImage(image) => self.settle_image(image),
            _ => {}
        }
    }

    /// [`Self::settle`] for an image's `:target:`.
    fn settle_image(&self, image: &mut ImageOptions) {
        if let Some(ImageTarget::Reference(name)) = &image.target
            && let Some(uri) = self.targets.href(name)
        {
            image.target = Some(ImageTarget::Uri(uri.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use rinx_ast::inline_plain_text;

    use super::*;

    /// The records of the document `source`, written at `page.rst`.
    fn records(source: &str) -> Vec<EntityUpdateRecord> {
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;
        crate::analyze(&doc).entity_updates
    }

    /// The text and URI of every hyperlink in `nodes` that carries its URI.
    fn settled_links(nodes: &[Node]) -> Vec<(String, String)> {
        let mut found = Vec::new();
        rinx_ast::for_each_inline_list(nodes, &mut |inlines| {
            for inline in inline_nodes(inlines) {
                if let InlineNode::Hyperlink {
                    target:
                        HyperlinkTarget::Embedded {
                            destination: LinkDestination::Uri(uri),
                            ..
                        },
                    ..
                }
                | InlineNode::AnonymousHyperlink {
                    target: LinkDestination::Uri(uri),
                    ..
                } = inline
                {
                    let text = inline_plain_text(std::slice::from_ref(inline));
                    found.push((text, uri.clone()));
                }
            }
        });
        found
    }

    fn pair(text: &str, uri: &str) -> (String, String) {
        (text.to_string(), uri.to_string())
    }

    #[test]
    fn test_index_entity_updates_records_the_scope_each_body_starts_in() {
        // Given
        let source = "\
.. entity-update:: REQ_001

   Before.

.. py:module:: pkg

.. entity-update:: REQ_002

   After.
";

        // When
        let records = records(source);

        // Then
        let qualified: Vec<String> = records
            .iter()
            .map(|record| record.scope.python.qualify("foo").qualified_name)
            .collect();
        assert_eq!(qualified, ["foo", "pkg.foo"]);
    }

    #[test]
    fn test_index_entity_updates_settles_references_to_the_documents_own_targets() {
        // Given
        let source = "\
.. _ext: https://ext.example
.. _alias: ext_

.. _label:

Section
-------

See `first`__.

.. entity-update:: REQ_001

   ext_, alias_, label_, `text <ext_>`_, `anon <alias_>`__, `second`__ and `third`__.

   - Section_ and `kept <https://kept.example>`_

__ https://first.example
__ ext_
.. __:

Last.
";

        // When
        let records = records(source);

        // Then
        assert_eq!(
            settled_links(&records[0].update.body),
            [
                pair("ext", "https://ext.example"),
                pair("alias", "https://ext.example"),
                pair("label", "#label"),
                pair("text", "https://ext.example"),
                pair("anon", "https://ext.example"),
                pair("second", "https://ext.example"),
                pair("third", "#target-1"),
                pair("Section", "#section"),
                pair("kept", "https://kept.example"),
            ]
        );
    }

    #[test]
    fn test_index_entity_updates_counts_the_captions_before_each_body() {
        // Given
        let source = "\
.. figure:: a.png

   One

.. entity-update:: REQ_001

   No caption.

.. entity-update:: REQ_002

   .. figure:: b.png

   .. figure:: c.png

      Two

.. entity-update:: REQ_003

   .. figure:: d.png

      Three
";

        // When
        let records = records(source);

        // Then
        let before: Vec<usize> = records.iter().map(|r| r.captions_before).collect();
        assert_eq!(before, [0, 1, 2]);
    }

    #[test]
    fn test_index_entity_updates_records_the_equations_numbered_without_a_label() {
        // Given
        let config = "[myst]\nenable_extensions = [\"amsmath\"]\n";
        let config = rinx_parser::load_parser_config(config).expect("a valid configuration");
        let ctx = rinx_parser::ParseCtx::default().with_parser_config(&config);
        let equation = r"\begin{align}a\end{align}";
        let source = format!(
            "{equation}\n\n```{{entity-update}} REQ_001\n{equation}\n```\n\n\
             ```{{entity-update}} REQ_002\nNone.\n```\n"
        );
        let doc = rinx_parser::parse("page.md", &source, &ctx).document;

        // When
        let records = crate::analyze(&doc).entity_updates;

        // Then
        let found: Vec<Vec<_>> = records
            .iter()
            .map(|record| {
                let equations = record.unlabelled_equations.iter();
                equations.map(|it| (it.number, it.id.as_str())).collect()
            })
            .collect();
        assert_eq!(found, [vec![(2, "equation-1")], vec![]]);
    }

    #[test]
    fn test_index_entity_updates_leaves_a_reference_that_leads_nowhere_as_written() {
        // Given
        let source = ".. entity-update:: REQ_001\n\n   nowhere_ and `none`__.\n";

        // When
        let records = records(source);

        // Then
        let Node::Paragraph { content: text, .. } = &records[0].update.body[0] else {
            panic!("{:?}", records[0].update.body);
        };
        assert!(matches!(
            text[0],
            InlineNode::Hyperlink {
                target: HyperlinkTarget::Reference(_),
                ..
            }
        ));
        assert!(matches!(text[2], InlineNode::AnonymousReference { .. }));
    }

    #[test]
    fn test_settle_leaves_a_link_that_names_nothing_as_written() {
        // Given
        let written = HyperlinkTarget::Uri {
            uri: rinx_ast::LinkAddress::new("ext").expect("an address"),
            title: rinx_ast::AdvisoryTitle::new("Title"),
            attributes: None,
        };
        let mut nodes = vec![Node::paragraph(vec![InlineNode::Hyperlink {
            text: vec![InlineNode::Text("ext".to_string())],
            target: written.clone(),
            span: None,
        }])];
        let as_written = nodes.clone();
        let mut links = BodyLinks {
            targets: &DocumentHyperlinkTargets::default(),
            anonymous: Vec::new().into_iter(),
        };

        // When
        links.settle(&mut nodes);

        // Then
        assert_eq!(nodes, as_written);
    }

    #[test]
    fn test_index_entity_updates_settles_the_target_of_every_kind_of_image() {
        // Given
        let source = "\
.. _ext: https://ext.example

.. |icon| image:: i.png
   :target: ext_

.. entity-update:: REQ_001

   .. image:: a.png
      :target: ext_

   .. figure:: b.png
      :target: ext_

      An |icon|
";

        // When
        let records = records(source);

        // Then
        let body = &records[0].update.body;
        let mut targets = Vec::new();
        for node in body {
            match node {
                Node::Directive {
                    directive: Directive::Image(image),
                    ..
                } => targets.push(image.target.clone()),
                Node::Directive {
                    directive: Directive::Figure(figure),
                    ..
                } => targets.push(figure.image.target.clone()),
                _ => {}
            }
        }
        rinx_ast::for_each_inline_list(body, &mut |inlines| {
            for inline in inlines {
                if let InlineNode::InlineImage(image) = inline {
                    targets.push(image.target.clone());
                }
            }
        });
        let uri = Some(ImageTarget::Uri("https://ext.example".to_string()));
        assert_eq!(targets, [uri.clone(), uri.clone(), uri]);
    }

    #[test]
    fn test_settle_reaches_references_inside_nested_markup() {
        // Given
        let source = "\
.. _ext: https://ext.example

.. entity-update:: REQ_001

   ext_ and `second`__.

__ https://second.example
";
        let mut doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;
        rinx_ast::for_each_inline_list_mut(&mut doc.nodes, &mut |inlines| {
            let content = std::mem::take(inlines);
            *inlines = vec![InlineNode::Strong(vec![InlineNode::Emphasis(content)])];
        });

        // When
        let records = crate::analyze(&doc).entity_updates;

        // Then
        assert_eq!(
            settled_links(&records[0].update.body),
            [
                pair("ext", "https://ext.example"),
                pair("second", "https://second.example"),
            ]
        );
    }
}
