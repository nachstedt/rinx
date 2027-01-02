//! What a document wrote that leads somewhere in the project — its
//! cross-references and `.. toctree::` entries — owned, so a reader can keep
//! them without the document and resolve them later, against whatever the
//! project index has become.
//!
//! Where a reference leads is a question of the whole project (a label two
//! documents define leads nowhere, a domain role searches every scope), so a
//! document can only record what it *wrote*. [`UseResolver`] answers where
//! each use leads exactly as [`ReferenceResolver`] would for the page: it is
//! one, holding no page — every scope a resolution needs travels with the
//! reference instead. That is what an editor's "find all references" asks of
//! each document it holds no parse of.

use std::collections::BTreeSet;

use rinx_ast::{
    AnchorIdAllocator, AnonymousLinks, Child, Directive, Document, HyperlinkTarget, ImageTarget,
    InlineNode, LinkDestination, MarkdownTarget, Namespace, Node, NonEmptyVector, SourceMap, Span,
    SubstitutionKind, TargetName, TocEntry, WrittenDestinations, explicit_targets, for_each_child,
    inline_nodes, walk_nodes,
};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_scope::{DocumentScopes, Scope};

use crate::config::SiteConfig;
use crate::numbering::Numbering;
use crate::resolution::{DomainObjectResolver, EntityResolver, LinkPlaces, OptionResolver};
use crate::{ReferenceResolver, ReferenceTarget};

/// One place a document leads into the project from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenUse {
    /// A cross-reference resolved against the project index.
    Reference {
        node: InlineNode,
        /// The scope it is written in, for a reference resolved in one — a
        /// domain role, `:option:` or `:any:` — and `None` for every other.
        scope: Option<Scope>,
        span: Span,
        /// Where a link of Markdown has its destination, which can be in a link
        /// definition elsewhere.
        destination: Option<Span>,
    },
    /// An entry of a `.. toctree::`.
    TocEntry { entry: TocEntry, span: Span },
    /// A named reference — `name_`, `` `text <name_>`_ `` or
    /// `` `text <name_>`__ ``, or an alias target's `.. _a: name_` or
    /// `.. __: name_` — with the names it passes through in its own
    /// document, from the one written to the one it lands on.
    NamedReference {
        chain: NonEmptyVector<TargetName>,
        span: Span,
    },
    /// An anonymous reference, `` `text`__ ``, whose target is an alias: it
    /// writes no name itself, and passes through `chain` from the name the
    /// target writes.
    AnonymousReference {
        chain: NonEmptyVector<TargetName>,
        span: Span,
    },
}

impl WrittenUse {
    /// Where it was written, which for an image is its `:target:` — in an `.. include::`d fragment when the span
    /// names a file.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Reference { span, .. }
            | Self::TocEntry { span, .. }
            | Self::NamedReference { span, .. }
            | Self::AnonymousReference { span, .. } => *span,
        }
    }
}

/// Every cross-reference, named or anonymous reference and `.. toctree::`
/// entry written in `doc` with a span, in document order — those spliced in
/// from an `.. include::`d fragment included, since the including document
/// resolves them.
///
/// An alias target's line is found in `source_map`, which only the process
/// that parsed `doc` has.
///
/// Found by the walk the language server finds the one under the cursor by,
/// so "every use" and "the use here" cover the same nodes. A named reference
/// is followed through the aliases the document writes here, while the
/// document is at hand: it resolves within its own document only.
///
/// A use in the text of a substitution is listed for each copy that a reference
/// has of it, in the scope it is resolved in there, and once, after all others,
/// when none has: the definition writes it all the same.
#[must_use]
pub fn written_uses(doc: &Document, source_map: &SourceMap) -> Vec<WrittenUse> {
    let scopes = DocumentScopes::of(&doc.nodes);
    let written = WrittenDestinations::of(&explicit_targets(&doc.nodes));
    // Which target an anonymous reference is paired with is all that is asked;
    // the ids of the internal ones are the page's, not this list's.
    let anonymous = AnonymousLinks::of(&doc.nodes, &mut AnchorIdAllocator::new());
    let named = |name: &TargetName, span: Option<Span>| {
        Some(WrittenUse::NamedReference {
            chain: written.alias_chain(name)?,
            span: span?,
        })
    };
    let inline_use = |inline: &InlineNode| match inline {
        InlineNode::Hyperlink {
            target:
                HyperlinkTarget::Reference(name)
                | HyperlinkTarget::Embedded {
                    destination: LinkDestination::Name(name),
                    ..
                },
            span,
            ..
        }
        | InlineNode::AnonymousHyperlink {
            target: LinkDestination::Name(name),
            span,
            ..
        } => named(name, *span),
        InlineNode::AnonymousReference { span, .. } => {
            let Some(LinkDestination::Name(name)) = anonymous.destination_of(inline) else {
                return None;
            };
            Some(WrittenUse::AnonymousReference {
                chain: written.alias_chain(name)?,
                span: (*span)?,
            })
        }
        _ => written_reference(inline, &scopes, source_map),
    };
    let mut uses = Vec::new();
    let mut in_definitions = Vec::new();
    walk_nodes(&doc.nodes, &mut |node| {
        if let Some((name, span)) = image_target(node, source_map) {
            uses.extend(named(name, Some(span)));
        }
        if let Node::Directive {
            directive: Directive::SubstitutionDefinition(definition),
            ..
        } = node
        {
            in_definitions.extend(inline_nodes(definition.text()).filter_map(inline_use));
        }
        if let Node::Target {
            destination: Some(LinkDestination::Name(name)),
            block,
            ..
        }
        | Node::AnonymousTarget {
            destination: Some(LinkDestination::Name(name)),
            block,
        } = node
        {
            uses.extend(named(name, block.and_then(|id| source_map.block_lines(id))));
        }
        if let Node::Directive {
            directive: Directive::Toctree(toctree),
            ..
        } = node
        {
            uses.extend(toctree.entries.iter().filter_map(|entry| {
                Some(WrittenUse::TocEntry {
                    entry: entry.clone(),
                    span: entry.span()?,
                })
            }));
        }
        for_each_child(node, &mut |child| {
            if let Child::Inline(inlines) = child {
                uses.extend(inline_nodes(inlines).filter_map(inline_use));
            }
        });
    });
    let copied: BTreeSet<Span> = uses.iter().map(WrittenUse::span).collect();
    in_definitions.retain(|written| !copied.contains(&written.span()));
    uses.extend(in_definitions);
    uses
}

/// The name that the picture `node` is, or that the substitution it defines is,
/// has as its `:target:`, and where: on the directive's line where the
/// `source_map` does not know the option's value.
///
/// It is resolved as a `` `name`_ `` is.
fn image_target<'n>(node: &'n Node, source_map: &SourceMap) -> Option<(&'n TargetName, Span)> {
    let Node::Directive { directive, .. } = node else {
        return None;
    };
    let image = match directive {
        Directive::Image(image) => image,
        Directive::Figure(figure) => &figure.image,
        Directive::SubstitutionDefinition(definition) => match &definition.kind {
            SubstitutionKind::Image(image) => image,
            _ => return None,
        },
        _ => return None,
    };
    let Some(ImageTarget::Reference(name)) = &image.target else {
        return None;
    };
    let span = image.span?;
    Some((name, source_map.link_destination(span).unwrap_or(span)))
}

/// `inline` as a use, when it is a cross-reference with a span.
fn written_reference(
    inline: &InlineNode,
    scopes: &DocumentScopes<'_>,
    source_map: &SourceMap,
) -> Option<WrittenUse> {
    let scope = match inline {
        InlineNode::DomainObjectReference { .. }
        | InlineNode::OptionReference { .. }
        | InlineNode::AnyReference { .. } => Some(scopes.scope_at(inline).clone()),
        InlineNode::Reference { .. }
        | InlineNode::DocReference { .. }
        | InlineNode::TermReference { .. }
        | InlineNode::NumberReference { .. }
        | InlineNode::EquationReference { .. }
        | InlineNode::EntityReference { .. } => None,
        InlineNode::MarkdownLink(link) if !matches!(link.target, MarkdownTarget::File(_)) => None,
        _ => return None,
    };
    let span = inline.span()?;
    Some(WrittenUse::Reference {
        node: inline.clone(),
        scope,
        span,
        destination: source_map.link_destination(span),
    })
}

/// Answers where the uses one document wrote lead, against one project
/// index, as rendering that document's page would.
pub struct UseResolver<'a> {
    resolver: ReferenceResolver<'a>,
}

impl<'a> UseResolver<'a> {
    /// A resolver for the uses the document `doc_path` wrote, against
    /// `index`, under the site's `config` and entity `schema`.
    #[must_use]
    pub fn new(
        doc_path: &'a str,
        index: &'a ProjectIndex,
        config: &'a SiteConfig,
        schema: &'a EntitySchema,
    ) -> Self {
        let names = index.names_seen_from(&Namespace::UNNAMED);
        Self {
            resolver: ReferenceResolver {
                index,
                names,
                doc_path,
                domains: DomainObjectResolver::new(names),
                options: OptionResolver::new(names),
                entities: EntityResolver::new(index, schema),
                numbering: Numbering::without_captions(config),
                scopes: DocumentScopes::of(&[]),
                places: LinkPlaces::new(names, None),
            },
        }
    }

    /// Where the reference `node`, which is resolved in no scope, leads.
    #[must_use]
    pub fn target_of(&self, node: &InlineNode) -> Option<ReferenceTarget> {
        crate::inline::reference_target(node, &self.resolver)
    }

    /// Where `written` leads: what [`ReferenceResolver::resolve`] answers for
    /// a reference — nothing for a broken one — and what
    /// [`ReferenceResolver::toc_entry_targets`] answers for an entry.
    #[must_use]
    pub fn targets(&self, written: &WrittenUse) -> Vec<ReferenceTarget> {
        match written {
            WrittenUse::Reference {
                node,
                scope: Some(scope),
                ..
            } => crate::inline::scoped_reference_target(node, scope, &self.resolver)
                .into_iter()
                .collect(),
            WrittenUse::Reference {
                node, scope: None, ..
            } => self.target_of(node).into_iter().collect(),
            WrittenUse::TocEntry { entry, .. } => self.resolver.toc_entry_targets(entry),
            WrittenUse::NamedReference { chain, .. }
            | WrittenUse::AnonymousReference { chain, .. } => {
                crate::inline::named_reference_target(
                    self.resolver.names,
                    chain,
                    self.resolver.doc_path,
                )
                .into_iter()
                .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;

    use rinx_ast::{FileId, ObjectType, Position, PyObjectType, TargetName};

    /// What the parsed document wrote, its alias targets' lines
    /// found in the source map beside it.
    fn uses_of(parsed: &rinx_parser::Parsed) -> Vec<WrittenUse> {
        written_uses(&parsed.document, &parsed.source_map)
    }

    /// The spans' first lines of every use written in `text`.
    fn use_lines(text: &str) -> Vec<u32> {
        uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ))
        .iter()
        .map(|written| written.span().start.line)
        .collect()
    }

    #[test]
    fn test_written_uses_lists_every_reference_in_document_order() {
        // Given
        let text = "See :ref:`install` and :doc:`setup`.\n\n.. note::\n\n   And :term:`API`.\n";

        // When / Then
        assert_eq!(use_lines(text), vec![1, 1, 5]);
    }

    #[test]
    fn test_written_uses_skips_what_leads_outside_the_index() {
        // Given — a hyperlink, a download and a literal
        let text = "`site <https://example.org>`_ :download:`a.zip` ``ref``\n";

        // When / Then
        assert!(use_lines(text).is_empty());
    }

    #[test]
    fn test_written_uses_lists_markdown_links_but_those_to_files() {
        // Given
        let text = "[](#a)\n[](b.md)\n[](path:c.txt)\n[](inv:#d)\n<https://e.org>\n";

        // When
        let uses = uses_of(&rinx_parser::parse(
            "index.md",
            text,
            &rinx_parser::ParseCtx::default(),
        ));

        // Then
        let lines: Vec<u32> = uses.iter().map(|one| one.span().start.line).collect();
        assert_eq!(lines, [1, 2, 4]);
    }

    #[test]
    fn test_written_uses_lists_the_target_of_an_image_at_its_option() {
        // Given
        let text = ".. image:: a.png\n   :target: b_\n\n.. figure:: a.png\n   :target: b_\n\n\
                    .. |i| image:: a.png\n   :target: `b`_\n\n|i| |i|\n\n\
                    .. image:: a.png\n   :target: https://e.org\n\n.. _b:\n\nB\n";

        // When / Then
        assert_eq!(use_lines(text), [2, 5, 8]);
    }

    #[test]
    fn test_written_uses_lists_the_text_of_a_substitution_used_or_not() {
        // Given — `s` used twice, itself and through `t`, and `u` never
        let text = ".. |s| replace:: :ref:`a`\n.. |t| replace:: |s| :py:func:`f`\n\
                    .. |u| replace:: :ref:`b` :any:`c`\n\n|s| |t|\n";

        // When / Then
        assert_eq!(use_lines(text), [1, 1, 2, 3, 3]);
    }

    #[test]
    fn test_written_uses_lists_each_toctree_entry() {
        // Given
        let text = ".. toctree::\n   :maxdepth: 2\n\n   intro\n   Setup <setup>\n";

        // When
        let uses = uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ));

        // Then
        assert!(
            uses.iter()
                .all(|written| matches!(written, WrittenUse::TocEntry { .. }))
        );
        assert_eq!(use_lines(text), vec![4, 5]);
    }

    #[test]
    fn test_written_uses_keeps_the_scope_of_a_scoped_reference_only() {
        // Given
        let text = ".. py:currentmodule:: pkg\n\n:py:func:`run` and :ref:`install`\n";

        // When
        let uses = uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ));

        // Then
        let mut pkg = Scope::default();
        pkg.python.set_module("pkg");
        let scopes: Vec<Option<Scope>> = uses
            .into_iter()
            .map(|written| match written {
                WrittenUse::Reference { scope, .. } => scope,
                _ => None,
            })
            .collect();
        assert_eq!(scopes, vec![Some(pkg), None]);
    }

    #[test]
    fn test_written_uses_keeps_the_file_of_a_reference_spliced_in() {
        // Given — a span counting lines in an included fragment
        let mut document = rinx_parser::parse(
            "index.rst",
            "See :ref:`install`.\n",
            &rinx_parser::ParseCtx::default(),
        )
        .document;
        let Node::Paragraph {
            content: inlines, ..
        } = &mut document.nodes[0]
        else {
            unreachable!()
        };
        let span = inlines[1].span().unwrap();
        inlines[1] = inlines[1]
            .clone()
            .with_span(Some(span.with_file(Some(FileId::new(0)))));

        // When
        let uses = written_uses(&document, &SourceMap::default());

        // Then
        assert_eq!(uses.len(), 1);
        assert_eq!(uses[0].span().file, Some(FileId::new(0)));
    }

    /// An index defining the function `pkg.run` in `api.rst`, the function
    /// `other.run` there too, and the label `install` in `setup.rst`.
    fn index() -> ProjectIndex {
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "pkg.run",
            "api.rst",
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "other.run",
            "api.rst",
        );
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "setup.rst".to_string());
        index
            .document_titles
            .insert("setup.rst".to_string(), "Setup".to_string());
        index
    }

    #[test]
    fn test_targets_are_what_the_page_s_resolver_answers_for_every_use() {
        // Given — references in two module scopes, a label, a document, a
        // toctree entry and a broken reference
        let text = ".. py:currentmodule:: pkg\n\n:py:func:`run` :ref:`install`\n\n\
                    .. py:currentmodule:: other\n\n:py:func:`run` :doc:`setup` :ref:`ghost`\n\n\
                    .. toctree::\n\n   setup\n";
        let document =
            rinx_parser::parse("index.rst", text, &rinx_parser::ParseCtx::default()).document;
        let index = index();
        let config = SiteConfig::default();
        let schema = EntitySchema::empty_ref();
        let page = ReferenceResolver::new(&document, &index, &config, schema);
        let uses_resolver = UseResolver::new("index.rst", &index, &config, schema);

        // When
        let uses = written_uses(&document, &SourceMap::default());

        // Then
        let mut references = Vec::new();
        walk_nodes(&document.nodes, &mut |node| {
            for_each_child(node, &mut |child| {
                if let Child::Inline(inlines) = child {
                    references.extend(inlines.iter().filter(|inline| inline.span().is_some()));
                }
            });
        });
        let (resolved, entries): (Vec<_>, Vec<_>) = uses
            .iter()
            .partition(|written| matches!(written, WrittenUse::Reference { .. }));
        assert_eq!(resolved.len(), 5);
        for (written, reference) in resolved.iter().zip(&references) {
            assert_eq!(
                uses_resolver.targets(written),
                page.resolve(reference).into_iter().collect::<Vec<_>>()
            );
        }
        let titles: Vec<String> = resolved
            .iter()
            .flat_map(|written| uses_resolver.targets(written))
            .map(|target| target.title)
            .collect();
        assert_eq!(titles, vec!["pkg.run", "install", "other.run", "Setup"]);
        assert_eq!(
            entries
                .iter()
                .flat_map(|written| uses_resolver.targets(written))
                .map(|target| target.title)
                .collect::<Vec<_>>(),
            vec!["Setup"]
        );
    }

    #[test]
    fn test_span_is_where_the_use_was_written() {
        // Given
        let uses = uses_of(&rinx_parser::parse(
            "index.rst",
            "See :ref:`install`.\n",
            &rinx_parser::ParseCtx::default(),
        ));

        // When / Then
        assert_eq!(uses[0].span().start, Position::new(1, 5));
    }

    /// The chain of every named reference written in `text`, in order.
    fn named_chains(text: &str) -> Vec<Vec<String>> {
        uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ))
        .into_iter()
        .filter_map(|written| match written {
            WrittenUse::NamedReference { chain, .. } => Some(
                chain
                    .as_slice()
                    .iter()
                    .map(|name| name.as_str().to_string())
                    .collect(),
            ),
            _ => None,
        })
        .collect()
    }

    #[test]
    fn test_written_uses_lists_every_named_reference_form() {
        // Given — a bare name, a quoted one, an embedded alias and an alias
        // target, and an embedded URI, which names nothing
        let text = ".. _install:\n\nSee install_, `Install`_, `the guide <install_>`_ \
                    and `site <https://example.org>`_.\n\n.. _setup: install_\n";

        // When / Then — the three in the paragraph, then the alias target
        assert_eq!(named_chains(text), vec![vec!["install"]; 4]);
    }

    #[test]
    fn test_written_uses_follows_a_named_reference_through_its_aliases() {
        // Given — `docs_` names `guide`, which names `install`
        let text = ".. _install:\n\nSee docs_.\n\n.. _docs: guide_\n.. _guide: install_\n";

        // When / Then — the reference, then each alias target
        assert_eq!(
            named_chains(text),
            vec![
                vec!["docs", "guide", "install"],
                vec!["guide", "install"],
                vec!["install"],
            ]
        );
    }

    #[test]
    fn test_written_uses_leads_a_label_above_an_alias_through_it() {
        // Given
        let text = "See a_ and b_.\n\n.. _a:\n.. _docs: install_\n\n\
                    .. _b:\n.. _python: https://python.org\n";

        // When / Then — `a_` and the alias's own line; `.. _a:` writes no name
        assert_eq!(
            named_chains(text),
            vec![vec!["a", "install"], vec!["install"]]
        );
    }

    #[test]
    fn test_written_uses_lists_every_anonymous_form_of_an_alias() {
        // Given — an embedded alias, and both forms of an anonymous target
        let text = "`the guide <docs_>`__\n\n.. __: install_\n\n__ `install`_\n\n\
                    .. _docs: install_\n";

        // When / Then
        assert_eq!(
            named_chains(text),
            vec![
                vec!["docs", "install"],
                vec!["install"],
                vec!["install"],
                vec!["install"],
            ]
        );
        assert_eq!(use_lines(text), vec![1, 3, 5, 7]);
    }

    #[test]
    fn test_written_uses_leads_an_anonymous_reference_through_its_target() {
        // Given — the first is paired with a URL, the second with an alias,
        // the third with a target above one, the fourth with a place, and
        // the fifth with nothing
        let text = "`a`__ `b`__ `c`__ `d`__ `e`__\n\n__ https://a.example\n\n__ docs_\n\n\
                    __\n.. _docs: install_\n\n__\n\nText.\n";

        // When
        let chains: Vec<(u32, Vec<String>)> = uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ))
        .into_iter()
        .filter_map(|written| match written {
            WrittenUse::AnonymousReference { chain, span } => Some((
                span.start.column,
                chain
                    .as_slice()
                    .iter()
                    .map(|name| name.as_str().to_string())
                    .collect(),
            )),
            _ => None,
        })
        .collect();

        // Then
        assert_eq!(
            chains,
            vec![
                (7, vec!["docs".to_string(), "install".to_string()]),
                (13, vec!["install".to_string()]),
            ]
        );
    }

    #[test]
    fn test_written_uses_skips_a_name_leading_to_a_uri_or_round_a_cycle() {
        // Given
        let text = "See python_ and loop_.\n\n.. _python: https://python.org\n\
                    .. _loop: back_\n.. _back: loop_\n";

        // When / Then
        assert!(named_chains(text).is_empty());
    }

    /// The titles `targets` gives each named reference of `text`, written in
    /// `index.rst` and resolved against `index`.
    fn named_titles(text: &str, index: &ProjectIndex) -> Vec<Vec<String>> {
        let config = SiteConfig::default();
        let resolver = UseResolver::new("index.rst", index, &config, EntitySchema::empty_ref());
        uses_of(&rinx_parser::parse(
            "index.rst",
            text,
            &rinx_parser::ParseCtx::default(),
        ))
        .iter()
        .filter(|written| matches!(written, WrittenUse::NamedReference { .. }))
        .map(|written| {
            resolver
                .targets(written)
                .into_iter()
                .map(|target| format!("{:?}", target.definition))
                .collect()
        })
        .collect()
    }

    #[test]
    fn test_targets_of_a_named_reference_are_the_label_of_its_own_page() {
        // Given — `install` is this page's, `setup` another's
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "index.rst".to_string());
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("setup"), "setup.rst".to_string());

        // When
        let titles = named_titles("install_ and setup_ and `Intro`_\n", &index);

        // Then — `setup_` resolves in its own page only, and `Intro` is no label
        assert_eq!(
            titles,
            vec![
                vec![format!(
                    "{:?}",
                    Some(rinx_index::DefinitionKey::Label(TargetName::new("install")))
                )],
                vec![],
                vec![],
            ]
        );
    }

    #[test]
    fn test_targets_of_a_named_reference_are_none_through_an_alias_the_page_also_labels() {
        // Given — `docs` is both an alias and an internal target of the page,
        // so the reference has two destinations and the page draws it broken
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "index.rst".to_string());

        // When
        let titles = named_titles(
            "See docs_.\n\n.. _docs: install_\n\n.. _docs:\n\nText.\n",
            &index,
        );

        // Then — the reference is no use of anything; the alias line still
        // names `install`
        assert_eq!(
            titles,
            vec![vec![format!(
                "{:?}",
                Some(rinx_index::DefinitionKey::Label(TargetName::new("install")))
            )]]
        );
    }
}
