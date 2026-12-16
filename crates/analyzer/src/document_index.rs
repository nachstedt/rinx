use std::collections::BTreeSet;

use rinx_ast::{
    Directive, Document, ExplicitTargetKind, IndexEntry, InlineNode, Named, Node, SourceMap,
    TableRow, TargetName, allocate_section_ids, duplicate_explicit_targets, explicit_targets,
    for_each_inline_list,
};
use rinx_index::{
    DefinitionKey, DefinitionSites, EntityUpdateRecord, EquationLocation, GenIndexEntry,
    GenIndexRedirect, GenIndexRedirectKind, ProjectIndex,
};
use rinx_scope::DocumentScopes;

use super::definition_spans::DefinitionSpans;
use super::domain_object_index::index_domain_object;
use super::equation_numbering::number_equations;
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
    let mut index = ProjectIndex::default();
    let mut spans = DefinitionSpans::new(source_map);
    index.documents.insert(doc.path.clone());
    let mut found_title = false;
    for node in &doc.nodes {
        if !found_title && let Node::Heading { level: 1, text, .. } = node {
            index
                .document_titles
                .insert(doc.path.clone(), rinx_ast::inline_plain_text(text));
            found_title = true;
        }
    }
    record_section_spans(&doc.nodes, &mut spans);
    let analysis = build_document_outline(&doc.nodes);
    if !analysis.outline.is_empty() {
        index
            .document_outlines
            .insert(doc.path.clone(), analysis.outline);
    }

    // Each toctree is paired with the section it was written inside, which the
    // outline pass computed in the same walk — the renderer needs both to put
    // a toctree's entries where the author wrote the directive.
    let toctrees: Vec<rinx_index::DocumentToctree> = doc
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::Directive {
                directive: Directive::Toctree(toctree),
                ..
            } => Some(toctree.clone()),
            _ => None,
        })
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

    index_internal_targets(&doc.nodes, &doc.path, &mut index, &mut spans, source_map);
    index_nodes(
        &doc.nodes,
        &doc.path,
        &mut index,
        &mut spans,
        &DocumentScopes::of(&doc.nodes),
    );
    index_inline_index_entries(&doc.nodes, &doc.path, &mut index);
    let numbering = collect_numbering(doc);
    if !numbering.steps.is_empty() {
        index
            .numbering_steps
            .insert(doc.path.clone(), numbering.steps);
    }
    index.numref_targets.extend(numbering.targets);
    for (label, number) in number_equations(doc) {
        index
            .equations
            .insert(label, EquationLocation::new(doc.path.clone(), number));
    }
    let sites = spans.into_sites(doc);
    (index, sites)
}

/// Records the labels, `:name:`s and entity ids `nodes` define as `:ref:`
/// targets of `doc_path`, wherever they are nested, and where each was
/// written.
///
/// A name the document defines twice defines nothing: it is recorded as
/// contested, with this document its one claimant, so a `:ref:` to it is
/// ambiguous rather than linked to whichever definition came last — and the
/// fold treats it exactly as a name two documents define
/// (`docs/decisions/039-duplicate-definitions.md`). It still leads an editor
/// to its first definition. An external target (`.. _name: https://…`) is
/// local to its document in docutils, so it stays out of the project index:
/// the renderer reads it from the document it is written in.
fn index_internal_targets(
    nodes: &[Node],
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    source_map: Option<&SourceMap>,
) {
    let targets = explicit_targets(nodes);
    let duplicates = duplicate_explicit_targets(&targets);
    let mut placed: BTreeSet<&TargetName> = BTreeSet::new();
    for target in &targets {
        if matches!(target.kind, ExplicitTargetKind::Destination(_)) {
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
/// from [`allocate_section_ids`], the call the outline and the renderer's
/// headings make, so the three cannot name a section differently.
fn record_section_spans(nodes: &[Node], spans: &mut DefinitionSpans<'_>) {
    for (position, id) in allocate_section_ids(nodes) {
        if let Some(Node::Heading { block, .. }) = nodes.get(position) {
            let lines = spans.block_lines(*block);
            spans.record(DefinitionKey::Section(id), lines);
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
        for node in list {
            match node {
                InlineNode::RegistryReference {
                    target, index_id, ..
                } => index.genindex_entries.push(GenIndexEntry {
                    primary: target.registry().index_group().to_string(),
                    subentry: Some(target.display_text()),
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

/// Records a `.. entity-update::`/`.. needextend::` so `apply_entity_updates`
/// can act on it once every document is merged, and indexes its body as
/// ordinary content belonging to this document — a target or entity written
/// in the justification is reached exactly as a dropdown's body is.
fn index_entity_update(
    update: &rinx_ast::EntityUpdate,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
) {
    index.entity_updates.push(EntityUpdateRecord {
        doc_path: doc_path.to_string(),
        update: update.clone(),
    });
    index_nodes(&update.body, doc_path, index, spans, scopes);
}

/// Records one entity, its link target, and everything inside its sections.
fn index_entity_and_its_sections(
    entity: &rinx_ast::EntityBody,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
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
        .insert(name, rinx_index::entity_anchor(entity.id.value().as_str()));
    // Every section is body content and may hold definitions of its own — a
    // target, a nested entity, a glossary. Recursing keeps this walk mirroring
    // `render_nodes`, as the module doc requires.
    for section in &entity.sections {
        index_nodes(&section.body, doc_path, index, spans, scopes);
    }
}

/// Recursively registers targets, glossary terms, and domain objects found
/// anywhere in `nodes`, including inside table cells, list items, and
/// directive bodies — not just at the document's top level. This mirrors
/// the recursion shape `render_nodes` (in the renderer crate) uses, since a
/// definition nested in a container still needs to be indexed for
/// cross-references to resolve, exactly like it's still rendered with a
/// working anchor.
///
/// `scopes` holds the names every domain object in the document is qualified
/// to — computed once, in one walk, by [`DocumentScopes`], so the keys indexed
/// here and the anchor `id`s the renderer writes come from the same answer.
pub(super) fn index_nodes(
    nodes: &[Node],
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
) {
    record_target_titles(nodes, index);
    for node in nodes {
        match node {
            Node::Directive { directive: Directive::Entity(entity), .. } => {
                index_entity_and_its_sections(entity, doc_path, index, spans, scopes);
            }
            Node::Directive { directive: Directive::EntityUpdate(update), .. } => {
                index_entity_update(update, doc_path, index, spans, scopes);
            }
            Node::Directive { directive: Directive::Glossary { entries, .. }, .. } => {
                index_glossary(entries, doc_path, index, spans);
            }
            Node::Directive { directive: Directive::Index { entries, id }, .. } => {
                index_genindex_entries(entries, id, doc_path, index);
            }
            Node::Directive { directive: Directive::DomainObject { object }, block } => {
                index_domain_object(object, spans.block_lines(*block), doc_path, index, spans, scopes);
            }
            Node::Directive { directive:
                directive @ (Directive::Admonition { .. }
                | Directive::VersionChange { .. }
                | Directive::EntitySection { .. }
                | Directive::SeeAlso { .. }
                // A grid carries no `:name:` of its own, so unlike a
                // dropdown it reaches none of the name-bearing arms — but its
                // body is still this document's content, and a target,
                // section or entity written in a cell belongs to the
                // document exactly as if it had been written outside one.
                | Directive::Grid(_)
                | Directive::GridItem(_)), .. } => index_body_only_directive(directive, doc_path, index, spans, scopes),
            Node::BulletList { items, .. } | Node::EnumeratedList { items, .. } => {
                for item in items {
                    index_nodes(&item.nodes, doc_path, index, spans, scopes);
                }
            }
            Node::DefinitionList { items } => {
                for item in items {
                    index_nodes(&item.definition, doc_path, index, spans, scopes);
                }
            }
            Node::Table {
                header_rows,
                body_rows, ..
            }
            | Node::Directive { directive: Directive::Table {
                header_rows,
                body_rows,
                ..
            }, .. } => {
                index_table_rows(header_rows.iter().chain(body_rows), doc_path, index, spans, scopes);
            }
            Node::Directive { directive: Directive::DataTable { rows, .. }, .. } => {
                index_table_rows(rows, doc_path, index, spans, scopes);
            }
            // A figure's legend and a dropdown's body are ordinary content,
            // whose definitions belong to this document exactly as if they
            // had been written outside them. Their `:name:` is recorded with
            // every other target, by `index_internal_targets`.
            Node::Directive { directive: Directive::Figure(figure), .. } => {
                index_nodes(&figure.legend, doc_path, index, spans, scopes);
            }
            Node::Directive { directive: Directive::Dropdown(dropdown), .. } => {
                index_nodes(&dropdown.body, doc_path, index, spans, scopes);
            }
            Node::Directive { directive: Directive::Sectnum(options), .. } => index_sectnum(options, doc_path, index),
            // The equation itself is numbered by its own document-order pass
            // (`number_equations`); only where its label stands is recorded
            // here, with every other definition's.
            Node::Directive { directive: Directive::Math {
                label: Some(label),
                span,
                ..
            }, .. } => spans.record_named(DefinitionKey::Equation(label.value().clone()), *span, label),
            _ => {}
        }
    }
}

/// Records every term of a glossary, and where each was written.
fn index_glossary(
    entries: &[rinx_ast::GlossaryEntry],
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
) {
    for term in entries.iter().flat_map(|entry| &entry.terms) {
        let name = TargetName::new(&term.text);
        index
            .glossary_terms
            .insert(name.clone(), doc_path.to_string());
        let lines = spans.block_lines(term.block);
        spans.record(DefinitionKey::Term(name), lines);
    }
}

/// Records the title a `:ref:` with no explicit title shows for each target:
/// the heading an internal target is written directly above, or the caption
/// of a figure, table or code block — for the targets above it and for its
/// own `:name:` alike, as Sphinx takes them.
///
/// Follows docutils' `PropagateTargets`: consecutive targets chain onto the
/// same element, and anything else in between — including a comment, which
/// docutils counts as invisible and so will not move a target onto — ends
/// the chain. A target with a URI names a URL rather than what follows it,
/// so it ends the chain too. An element with no title leaves its targets
/// without one. Called once per node list by [`index_nodes`], which is what
/// makes an element inside a directive body count as well.
fn record_target_titles(nodes: &[Node], index: &mut ProjectIndex) {
    let mut pending: Vec<&TargetName> = Vec::new();
    for node in nodes {
        if let Node::Target {
            name,
            destination: None,
            ..
        } = node
        {
            pending.push(name.value());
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
        } => (name.as_ref().map(Named::value), title.clone()),
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } => (block.name.as_ref().map(Named::value), block.caption.clone()),
        _ => (None, None),
    }
}

/// Recurses into the body of a directive that contributes nothing of its own
/// to the index, but whose content is still ordinary content belonging to
/// this document — a target, section or entity written inside one of these
/// must still be reached.
///
/// Split out of [`index_nodes`] because these arms were the bulk of what made
/// that match too long. Any other directive is a no-op here rather than a
/// panic: the caller's match decides which ones arrive, and duplicating that
/// list would be a second place to keep in step.
fn index_body_only_directive(
    directive: &Directive,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
) {
    let body = match directive {
        Directive::Admonition { body, .. }
        | Directive::VersionChange { body, .. }
        | Directive::EntitySection { body, .. }
        | Directive::SeeAlso { body } => body,
        Directive::Grid(grid) => &grid.body,
        Directive::GridItem(item) => &item.body,
        _ => return,
    };
    index_nodes(body, doc_path, index, spans, scopes);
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

/// Indexes every row's cells, recursing into their content. Shared by grid
/// tables, `.. table::`, and the data-table directives, whose rows otherwise
/// arrive in different shapes (a `Vec<TableRow>` split into header/body, or
/// one flat `Vec<TableRow>` with a separate header-row count).
fn index_table_rows<'a>(
    rows: impl IntoIterator<Item = &'a TableRow>,
    doc_path: &str,
    index: &mut ProjectIndex,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
) {
    for row in rows {
        for cell in &row.cells {
            index_nodes(&cell.content, doc_path, index, spans, scopes);
        }
    }
}

/// Tests, split by topic into sibling modules rather than kept inline:
/// [`targets_and_titles_tests`] for the plain target/title/glossary walk,
/// [`domain_object_tests`] for the scope-qualified domain-object keys,
/// [`index_entry_tests`] for the `.. index::` directive, and
/// [`definition_sites_tests`] for where each definition was written.
#[cfg(test)]
mod definition_sites_tests;
#[cfg(test)]
mod domain_object_tests;
#[cfg(test)]
mod index_entry_tests;
#[cfg(test)]
mod targets_and_titles_tests;
