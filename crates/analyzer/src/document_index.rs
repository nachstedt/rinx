use std::collections::BTreeSet;

use rinx_ast::{
    Child, Directive, Document, DocumentAnchors, IndexEntry, InlineNode, Named, Node, SourceMap,
    TargetName, collect_toctrees, duplicate_explicit_targets, explicit_targets, for_each_child,
    for_each_inline_list, inline_nodes,
};
use rinx_index::{
    DefinitionKey, DefinitionSites, EquationLocation, GenIndexEntry, GenIndexRedirect,
    GenIndexRedirectKind, ProjectIndex, TermLocation,
};
use rinx_scope::DocumentScopes;

use super::definition_spans::DefinitionSpans;
use super::document_duplicates::contest_duplicates;
use super::domain_object_index::index_domain_object;
use super::entity_update_index::index_entity_updates;
use super::equation_numbering::number_equations;
use super::label_aliases::index_label_aliases;
use super::linked_headings::headings_by_slug;
use super::numbering_steps::collect_numbering;
use super::outline::build_document_outline;

/// Analyzes a single `Document` and returns a local `ProjectIndex`.
///
/// This records the document itself and extracts targets, document titles, the document's section outline,
/// glossary terms and equation numbers. The `nav_tree` is not
/// populated here — it is built globally by [`build_project_index()`].
#[must_use]
pub fn analyze(doc: &Document) -> ProjectIndex {
    analyze_with_sites(doc, None).0
}

/// [`analyze`]'s index together with where each definition it names was
/// written — kept apart because a Bazel build writes the index, and a
/// position in it would re-render every page whenever a line moved. A name's
/// own characters are found in `source_map`, which only the process that
/// parsed `doc` has.
#[must_use]
pub(crate) fn analyze_with_sites(
    doc: &Document,
    source_map: Option<&SourceMap>,
) -> (ProjectIndex, DefinitionSites) {
    let (index, spans) = analyze_with_definitions(doc, source_map);
    (index, spans.into_sites(doc))
}

/// [`analyze`]'s index together with every definition the walk recorded, in
/// the order it met them. A glossary term, equation label, domain object or
/// entity id the document defines twice is contested in the index
/// ([`contest_duplicates`]), and its definitions are what the parse warns
/// about (`crate::report_duplicate_definitions`).
pub(crate) fn analyze_with_definitions<'m>(
    doc: &Document,
    source_map: Option<&'m SourceMap>,
) -> (ProjectIndex, DefinitionSpans<'m>) {
    let mut index = ProjectIndex::default();
    let mut spans = DefinitionSpans::new(source_map);
    index.documents.insert(doc.path.clone());
    if doc.is_left_out_of_search() {
        index.no_search_documents.insert(doc.path.clone());
    }
    let mut found_title = false;
    for node in &doc.nodes {
        if !found_title && let Node::Heading { level: 1, text, .. } = node {
            index
                .document_titles
                .insert(doc.path.clone(), rinx_ast::inline_plain_text(text));
            found_title = true;
        }
    }
    let anchors = DocumentAnchors::of(&doc.nodes);
    record_section_spans(&doc.nodes, &anchors, &mut spans);
    let analysis = build_document_outline(&doc.nodes, &anchors);
    if !analysis.outline.is_empty() {
        index
            .document_outlines
            .insert(doc.path.clone(), analysis.outline);
    }
    if let Some(title) = analysis.title {
        index.title_headings.insert(doc.path.clone(), title);
    }
    let slugs = headings_by_slug(&doc.nodes, &anchors);
    if !slugs.is_empty() {
        index.heading_slugs.insert(doc.path.clone(), slugs);
    }

    // Each toctree is paired with the section it was written inside, which the
    // outline pass computed in the same walk — the renderer needs both to put
    // a toctree's entries where the author wrote the directive.
    let toctrees: Vec<rinx_index::DocumentToctree> = collect_toctrees(&doc.nodes)
        .into_iter()
        .cloned()
        .zip(
            analysis
                .toctree_sections
                .into_iter()
                .chain(std::iter::repeat(None)),
        )
        .map(|(toctree, section)| rinx_index::DocumentToctree { toctree, section })
        .collect();
    if !toctrees.is_empty() {
        index.toctrees.insert(doc.path.clone(), toctrees);
    }

    index_internal_targets(
        &doc.nodes, &anchors, &doc.path, &mut index, &mut spans, source_map,
    );
    let scopes = DocumentScopes::of(&doc.nodes);
    index_nodes(
        &doc.nodes, &doc.path, &mut index, &mut spans, &scopes, &anchors,
    );
    index_inline_index_entries(&doc.nodes, &doc.path, &mut index);
    let numbering = collect_numbering(doc, &anchors);
    if !numbering.steps.is_empty() {
        index
            .numbering_steps
            .insert(doc.path.clone(), numbering.steps);
    }
    index.numref_targets.extend(numbering.targets);
    // Once every label's own title, anchor and number subject is recorded.
    index_label_aliases(&doc.nodes, &anchors, &doc.path, &mut index);
    for (label, number) in number_equations(doc) {
        let anchor = anchors.equation(&label).unwrap_or_default();
        let location = EquationLocation::new(doc.path.clone(), number, anchor);
        index.equations.insert(label, location);
    }
    contest_duplicates(&spans.duplicates(), &doc.path, &mut index);
    // Last, once everything a justification may name is recorded.
    index_entity_updates(doc, &anchors, &scopes, &mut index);
    (index, spans)
}

/// Records the labels, `:name:`s and entity ids `nodes` define as `:ref:`
/// targets of `doc_path`, wherever they are nested, where each was written,
/// and the anchor of a label whose own name something else on the page is
/// anchored by.
///
/// A name the document defines twice defines nothing: it is recorded as
/// contested, with this document its one claimant, so a `:ref:` to it is
/// ambiguous rather than linked to whichever definition came last — and the
/// fold treats it exactly as a name two documents define
/// (`docs/decisions/039-duplicate-definitions.md`). It still leads an editor
/// to its first definition. An external target (`.. _name: https://…`) is
/// local to its document in docutils, so it stays out of the project index:
/// the renderer reads it from the document it is written in. An alias of one of the
/// document's own places is [`index_label_aliases`]' to record.
fn index_internal_targets(
    nodes: &[Node],
    anchors: &DocumentAnchors,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    source_map: Option<&SourceMap>,
) {
    let targets = explicit_targets(nodes);
    let duplicates = duplicate_explicit_targets(&targets);
    let mut placed: BTreeSet<&TargetName> = BTreeSet::new();
    for target in &targets {
        if target.destination().is_some() {
            continue;
        }
        if duplicates.contains_key(&target.name) {
            index
                .ambiguous_definitions
                .targets
                .entry(target.name.clone())
                .or_default()
                .insert(doc_path.to_string());
        } else {
            index
                .targets
                .insert(target.name.clone(), doc_path.to_string());
            let anchor = anchors.target(&target.name);
            if anchor != target.name.as_str() {
                index
                    .target_anchors
                    .insert(target.name.clone(), anchor.to_string());
            }
        }
        if placed.insert(&target.name) {
            spans.record_at(
                DefinitionKey::Label(target.name.clone()),
                target.definition_span(source_map),
                target.name_span(source_map),
            );
        }
    }
}

/// Records where each section's title stands, by the id its anchor is —
/// from [`DocumentAnchors`], which the outline and the renderer's headings
/// read too, so the three cannot name a section differently.
fn record_section_spans(
    nodes: &[Node],
    anchors: &DocumentAnchors,
    spans: &mut DefinitionSpans<'_>,
) {
    for (position, id) in anchors.sections() {
        if let Some(Node::Heading { block, .. }) = nodes.get(*position) {
            let lines = spans.block_lines(*block);
            spans.record(DefinitionKey::Section(id.clone()), lines);
        }
    }
}

/// Records the entries of a `.. index::` directive or an `:index:` role for
/// the general index page: each term linking to `id` on `doc_path`, and each
/// `see:`/`seealso:` as a redirect, which links nowhere.
///
/// The one place an [`IndexEntry`] becomes general-index data, so the
/// directive and the role cannot record the same entry differently.
fn index_genindex_entries(
    entries: &[IndexEntry],
    id: &str,
    doc_path: &str,
    index: &mut ProjectIndex,
) {
    for entry in entries {
        match entry {
            IndexEntry::Term {
                primary,
                subentry,
                main,
            } => index.genindex_entries.push(GenIndexEntry {
                primary: primary.clone(),
                subentry: subentry.clone(),
                index_key: None,
                main: *main,
                doc_path: doc_path.to_string(),
                anchor: id.to_string(),
            }),
            IndexEntry::See { entry, target } => index.genindex_redirects.push(GenIndexRedirect {
                primary: entry.clone(),
                kind: GenIndexRedirectKind::See,
                target: target.clone(),
            }),
            IndexEntry::SeeAlso { entry, target } => {
                index.genindex_redirects.push(GenIndexRedirect {
                    primary: entry.clone(),
                    kind: GenIndexRedirectKind::SeeAlso,
                    target: target.clone(),
                });
            }
        }
    }
}

/// Records the general-index entries the inline roles make, each linking to
/// the anchor the parser minted for it: a registry role's Sphinx
/// `single: <group>; <text>`, filed under the registry's group
/// (`Python Enhancement Proposals`, `RFC`, …) with the text the link shows
/// without a title, fragment included; and an `:index:` role's own entries.
///
/// Walks with the inline walker the parser numbered the anchors with, rather
/// than [`index_nodes`], so an entry exists for exactly the roles that have
/// an anchor.
fn index_inline_index_entries(nodes: &[Node], doc_path: &str, index: &mut ProjectIndex) {
    for_each_inline_list(nodes, &mut |list| {
        for node in inline_nodes(list) {
            match node {
                InlineNode::RegistryReference {
                    target, index_id, ..
                } => index.genindex_entries.push(GenIndexEntry {
                    primary: target.registry().index_group().to_string(),
                    subentry: Some(target.display_text()),
                    index_key: None,
                    main: false,
                    doc_path: doc_path.to_string(),
                    anchor: index_id.clone(),
                }),
                InlineNode::IndexReference {
                    entries, index_id, ..
                } => index_genindex_entries(entries, index_id, doc_path, index),
                _ => {}
            }
        }
    });
}

/// Records one entity and its link target. Its sections are body content,
/// which [`index_nodes`] descends into as into any other container.
fn index_entity(
    entity: &rinx_ast::EntityBody,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
) {
    super::entity_index::index_entity(entity, doc_path, index);
    spans.record_named(
        DefinitionKey::Entity(entity.id.value().clone()),
        entity.span,
        &entity.id,
    );
    // An entity is also an ordinary link target, so `:ref:` reaches one without
    // any role being declared — which is what makes a schema's roles optional
    // sugar rather than an obligation. `index_internal_targets` records it as
    // one; its anchor is not its name, so a `:ref:` must be told where it is.
    let name = TargetName::new(entity.id.value().as_str());
    index
        .target_anchors
        .insert(name, rinx_ast::entity_anchor(entity.id.value().as_str()));
}

/// Recursively registers targets, glossary terms, domain objects and every
/// other definition found anywhere in `nodes` — in a list item, a table cell,
/// a block quote, a glossary definition or a directive body, not just at the
/// document's top level — since a definition nested in a container still
/// needs to be indexed for cross-references to resolve, exactly like it's
/// still rendered with a working anchor.
///
/// What each construct contributes is [`index_node`]'s; where its children
/// are is [`for_each_child`]'s, whose match is exhaustive, so a container
/// added later is descended into here without anyone remembering to.
///
/// `scopes` holds the names every domain object in the document is qualified
/// to — computed once, in one walk, by [`DocumentScopes`], so the keys indexed
/// here and the anchor `id`s the renderer writes come from the same answer;
/// `anchors` is the same for a glossary term's.
pub(super) fn index_nodes(
    nodes: &[Node],
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
    anchors: &DocumentAnchors,
) {
    record_target_titles(nodes, index);
    for node in nodes {
        index_node(node, doc_path, index, spans, scopes, anchors);
        for_each_child(node, &mut |child| {
            if let Child::Nodes(children) = child {
                index_nodes(children, doc_path, index, spans, scopes, anchors);
            }
        });
    }
}

/// Records what `node` itself defines, without descending into its children
/// — [`index_nodes`] does that, for every container alike. A node defining
/// nothing of its own, such as a list or an admonition, records nothing.
fn index_node(
    node: &Node,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
    anchors: &DocumentAnchors,
) {
    let Node::Directive { directive, block } = node else {
        return;
    };
    match directive {
        Directive::Entity(entity) => index_entity(entity, doc_path, index, spans),
        Directive::Glossary { entries, .. } => {
            index_glossary(entries, doc_path, index, spans, anchors);
        }
        Directive::Index { entries, id } => index_genindex_entries(entries, id, doc_path, index),
        Directive::DomainObject { object } => {
            let lines = spans.block_lines(*block);
            index_domain_object(object, lines, doc_path, index, spans, scopes);
        }
        Directive::Sectnum(options) => index_sectnum(options, doc_path, index),
        // The equation itself is numbered by its own document-order pass
        // (`number_equations`); only where its label stands is recorded
        // here, with every other definition's.
        Directive::Math {
            label: Some(label),
            span,
            ..
        } => spans.record_named(DefinitionKey::Equation(label.value().clone()), *span, label),
        // A `:name:` (a figure's, a table's, a dropdown's, …) is recorded
        // with every other target, by `index_internal_targets`, and a body by
        // `index_nodes`. An entity update waits for all of these, which its
        // body may refer to (`index_entity_updates`). Nothing else here
        // defines anything of its own.
        _ => {}
    }
}

/// Records every term of a glossary, where each was written, and its entry in
/// the general index: Sphinx's `('single', term, id, 'main', index_key)`. Its
/// id is `anchors`', which the page writes.
fn index_glossary(
    entries: &[rinx_ast::GlossaryEntry],
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    anchors: &DocumentAnchors,
) {
    for term in entries.iter().flat_map(|entry| &entry.terms) {
        let anchor = anchors.term(&term.name).unwrap_or_default();
        index
            .glossary_terms
            .insert(term.name.clone(), TermLocation::new(doc_path, anchor));
        let lines = spans.block_lines(term.block);
        spans.record(DefinitionKey::Term(term.name.clone()), lines);
        // Nothing to list, which Sphinx reports as an invalid entry.
        if term.name.as_str().is_empty() {
            continue;
        }
        let (primary, subentry) = rinx_ast::split_single_index_value(term.name.as_str());
        index.genindex_entries.push(GenIndexEntry {
            primary,
            subentry,
            index_key: term.index_key.clone(),
            main: true,
            doc_path: doc_path.to_string(),
            anchor: anchor.to_string(),
        });
    }
}

/// Records the title a `:ref:` with no explicit title shows for each target:
/// the heading an internal target is written directly above, or the caption
/// of a figure, table, code block or diagram, or a rubric — for the targets
/// above it and for its own `:name:` alike, as Sphinx takes them.
///
/// Follows docutils' `PropagateTargets`: consecutive targets chain onto the
/// same element, across a directive that leaves none
/// ([`Node::hands_targets_on`]), and anything else in between — including a comment, which
/// docutils counts as invisible and so will not move a target onto — ends
/// the chain. A target with a URI names a URL rather than what follows it,
/// so it ends the chain too. An element with no title leaves its targets
/// without one. Called once per node list by [`index_nodes`], which is what
/// makes an element inside a directive body count as well.
fn record_target_titles(nodes: &[Node], index: &mut ProjectIndex) {
    let mut pending: Vec<&TargetName> = Vec::new();
    for node in nodes {
        if node.hands_targets_on() {
            if let Node::Target { name, .. } = node {
                pending.push(name.value());
            }
            continue;
        }
        let (own_name, title) = element_title(node);
        if let Some(title) = title {
            for name in pending.drain(..).chain(own_name) {
                index.target_titles.insert(name.clone(), title.clone());
            }
        }
        pending.clear();
    }
}

/// The title a `:ref:` to `node` shows, paired with the `:name:` the node
/// makes a target of itself — `(None, None)` for anything with neither.
fn element_title(node: &Node) -> (Option<&TargetName>, Option<String>) {
    match node {
        Node::Heading { text, .. } => (None, Some(rinx_ast::inline_plain_text(text))),
        Node::Directive {
            directive: Directive::Figure(figure),
            ..
        } => (
            figure.image.name.as_ref().map(Named::value),
            figure.caption.as_deref().map(rinx_ast::inline_plain_text),
        ),
        Node::Directive {
            directive:
                Directive::Table { title, name, .. } | Directive::DataTable { title, name, .. },
            ..
        } => (
            name.as_ref().map(Named::value),
            title.as_deref().map(rinx_ast::inline_plain_text),
        ),
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } => (
            block.name.as_ref().map(Named::value),
            block.caption.as_deref().map(rinx_ast::inline_plain_text),
        ),
        Node::Directive {
            directive: Directive::Uml(uml),
            ..
        } => (
            uml.name.as_ref().map(Named::value),
            uml.caption.as_deref().map(rinx_ast::inline_plain_text),
        ),
        Node::Directive {
            directive: Directive::Rubric(rubric),
            ..
        } => (
            rubric.name.as_ref().map(Named::value),
            Some(rinx_ast::inline_plain_text(&rubric.title)),
        ),
        _ => (None, None),
    }
}

/// Records a document's `.. sectnum::` options.
///
/// A `.. sectnum::` numbers its whole document regardless of where it's
/// written, so this is called from anywhere `index_nodes` finds one, not just
/// the document's top level — matching docutils, which treats it as a
/// document-wide switch, not a positional marker. When a document writes more
/// than one, the last visited (document order) wins, simply from
/// `BTreeMap::insert` overwriting the earlier one.
fn index_sectnum(options: &rinx_ast::SectnumOptions, doc_path: &str, index: &mut ProjectIndex) {
    index.sectnum.insert(doc_path.to_string(), options.clone());
}

/// Tests, split by topic into sibling modules rather than kept inline:
/// [`targets_and_titles_tests`] for the plain target/title/glossary walk,
/// [`container_tests`] for what is written inside each kind of container,
/// [`domain_object_tests`] for the scope-qualified domain-object keys,
/// [`index_entry_tests`] for the `.. index::` directive,
/// [`definition_sites_tests`] for where each definition was written, and
/// [`duplicate_definitions_tests`] for a name the document defines twice.
#[cfg(test)]
mod container_tests;
#[cfg(test)]
mod definition_sites_tests;
#[cfg(test)]
mod domain_object_tests;
#[cfg(test)]
mod duplicate_definitions_tests;
#[cfg(test)]
mod index_entry_tests;
#[cfg(test)]
mod targets_and_titles_tests;
