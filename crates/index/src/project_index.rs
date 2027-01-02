use crate::ambiguous_definitions::merge_claims;
use crate::{
    DefinedNames, DocumentNumbers, DocumentOutline, DocumentToctree, DomainIndex, ElementNumbers,
    EntityFieldHistory, EntityRecord, EntityUpdateRecord, ExternalInventory, GenIndexEntry,
    GenIndexRedirect, LinkedHeading, ModuleEntry, NamesByNamespace, NamesView, NumberingStep,
    UnprefixedTypes,
};
use rinx_ast::{
    AttributeValue, EntityId, ModuleName, Namespace, ObjectName, SectnumOptions, SiteModule,
    WrittenIn, module_of, module_root,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// The names of a namespace that defines none.
static NOTHING: LazyLock<DefinedNames> = LazyLock::new(DefinedNames::default);

/// A global symbol table built from all documents in the project.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectIndex {
    /// The names the documents define. A reference reads them through
    /// [`Self::names_seen_from`]. Per-document data, so it merges.
    pub names: NamesByNamespace,
    /// The namespace of each document that has one with a name. Per-document
    /// data, so it merges. Read through [`Self::namespace_of`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub document_namespaces: BTreeMap<String, Namespace>,
    /// Maps document paths to their top-level title.
    pub document_titles: BTreeMap<String, String>,
    /// Every document's path, titled or not.
    ///
    /// `document_titles` lists only documents that open with a heading, and a
    /// `:doc:` must reach the others too — Sphinx shows those as
    /// `<no title>`. Read through [`Self::find_document`], which also accepts
    /// a titled document an older index recorded only in `document_titles`.
    /// Per-document data, so it merges.
    #[serde(default)]
    pub documents: BTreeSet<String>,
    /// The documents that open with `:no-search:`, whose titles and terms a
    /// search leaves out ([`rinx_ast::Document::is_left_out_of_search`]).
    ///
    /// Written only where there is one, so an index without any keeps its
    /// bytes. Per-document data, so it merges.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub no_search_documents: BTreeSet<String>,
    /// Each document's `.. toctree::` directives, in document order, with
    /// their entries still unexpanded — a `:glob:` is stored as a pattern.
    ///
    /// This is the navigation *graph*, stored instead of a pre-flattened tree
    /// so that each toctree's own options travel with its own entries. It is
    /// per-document, so it merges, which is what lets the language server fold
    /// one analysis per document into an index whose navigation is current.
    #[serde(default)]
    pub toctrees: BTreeMap<String, Vec<DocumentToctree>>,
    /// The documents nothing else references, in sorted order — the roots
    /// navigation, page order and section numbering all start from.
    ///
    /// Project-wide rather than per-document, so like `page_order` it is
    /// recomputed by `build_project_index` and not merged.
    #[serde(default)]
    pub root_documents: Vec<String>,
    /// Every document in reading order — a depth-first walk of the toctree
    /// graph from the roots, first visit winning. Prev/next links are a
    /// position in this rather than two stored strings per document, so they
    /// cannot disagree with the order they came from.
    ///
    /// Project-wide, so it is recomputed rather than merged. A document no
    /// toctree reaches is absent, which is what gives an orphan no neighbours.
    #[serde(default)]
    pub page_order: Vec<String>,
    /// The `:numbered:` section numbers, keyed by document path. Project-wide
    /// — a number depends on the whole toctree graph, not on one document — so
    /// it is recomputed rather than merged.
    #[serde(default)]
    pub section_numbers: BTreeMap<String, DocumentNumbers>,
    /// Each document's heading hierarchy, so a toctree in *another* document
    /// can list this one's sections. Per-document data, so unlike `page_order`
    /// it merges — see [`DocumentOutline`].
    #[serde(default)]
    pub document_outlines: BTreeMap<String, DocumentOutline>,
    /// The headings of each Markdown document by their slugs, for a link such
    /// as `[](page.md#slug)`. Only documents that have any are here, so a site
    /// without Markdown keeps its bytes. Per-document data, so it merges.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub heading_slugs: BTreeMap<String, BTreeMap<String, LinkedHeading>>,
    /// The heading that is the title of a whole document, and so no section of
    /// its outline. A project's index has it only of a document that a Markdown
    /// link names together with a place in it. Which those are takes the whole
    /// project, so it is recomputed rather than merged.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub title_headings: BTreeMap<String, LinkedHeading>,
    /// The files the site serves for download that a path in a Markdown link
    /// names, from the source root. A build input as far as the files go, so it
    /// is set once the index is built, and never merged.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub linked_files: BTreeSet<String>,
    /// The module whose files are at the source root, as every document says
    /// ([`Document::site_module`](rinx_ast::Document::site_module)).
    #[serde(default, skip_serializing_if = "SiteModule::is_unnamed")]
    pub site_module: SiteModule,
    /// Entries for the site-wide general index page, accumulated (not
    /// deduplicated) across every document — the same term legitimately
    /// appearing from multiple locations is expected, not an error.
    #[serde(default)]
    pub genindex_entries: Vec<GenIndexEntry>,
    /// The general index's `see:`/`seealso:` entries, which link nowhere and
    /// so are kept apart from `genindex_entries`. Accumulated like them.
    #[serde(default)]
    pub genindex_redirects: Vec<GenIndexRedirect>,
    /// Each document's `numfig` numbering walk: its captioned elements and
    /// its toctrees, in document order. Per-document, so it merges — see
    /// [`NumberingStep`].
    #[serde(default)]
    pub numbering_steps: BTreeMap<String, Vec<NumberingStep>>,
    /// The number `numfig` gave each document's captioned elements, keyed by
    /// document path. Project-wide — Sphinx numbers across the toctree, so one
    /// figure's number depends on every document read before it — and so,
    /// like `section_numbers`, recomputed rather than merged.
    #[serde(default)]
    pub element_numbers: BTreeMap<String, ElementNumbers>,
    /// Each document's own `.. sectnum::`/`.. section-numbering::` options,
    /// keyed by document path — the last one found in that document if it
    /// wrote more than one. Per-document data, so unlike `section_numbers`
    /// (which this feeds, alongside `:numbered:` toctrees) it merges. See
    /// `rinx_analyzer::section_numbering` for how the two combine —
    /// an ancestor `:numbered:` toctree always wins over a document's own
    /// `.. sectnum::`.
    #[serde(default)]
    pub sectnum: BTreeMap<String, SectnumOptions>,
    /// Every entity in the project, keyed by its id.
    ///
    /// Per-document data, so it merges — and a merge that finds one id twice
    /// reports it, the way a duplicate glossary term is reported. This is the
    /// entity *graph*: each record carries only its own outgoing edges, which
    /// is what lets the language server fold each document's entities in on
    /// their own.
    #[serde(default)]
    pub entities: BTreeMap<EntityId, EntityRecord>,
    /// The ids that two or more documents declare, with those documents, which
    /// `entities` therefore leaves out — as
    /// [`DefinedNames::ambiguous_definitions`] does for names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub contested_entities: BTreeMap<EntityId, BTreeSet<String>>,
    /// Which entities point *at* each entity, keyed by the target's id and
    /// then by the back-link's name.
    ///
    /// Project-wide rather than per-document, because an entity's incoming
    /// edges come from documents it has never heard of. So, like `page_order`
    /// and `section_numbers`, this is recomputed by `build_project_index`
    /// rather than merged — storing it per document would be storing a
    /// conclusion that only the whole graph can reach.
    #[serde(default)]
    pub entity_backlinks: BTreeMap<EntityId, BTreeMap<String, Vec<EntityId>>>,
    /// Every `.. entity-update::`/`.. needextend::` in the project, collected
    /// per document. Accumulated, not deduplicated, like `genindex_entries`:
    /// two authors extending the same entities is expected, and order
    /// matters, so nothing here collapses duplicates. Sorted into canonical,
    /// deterministic application order by
    /// `rinx_analyzer::apply_entity_updates` the first time the full
    /// index is built — every [`crate::AppliedFieldUpdate`]/
    /// [`crate::AppliedRelationUpdate`]'s `update_index` refers to a position
    /// in *this* vector.
    #[serde(default)]
    pub entity_updates: Vec<EntityUpdateRecord>,
    /// The derived, non-destructive result of applying every entity update —
    /// never merged, always recomputed globally, exactly like
    /// `entity_backlinks`. `entities` itself is never touched by this: read
    /// through [`Self::effective_attribute`]/
    /// [`Self::effective_relation_targets`] rather than directly, or an
    /// update's effect will be invisible to you.
    #[serde(default)]
    pub entity_update_history: BTreeMap<EntityId, EntityFieldHistory>,
    /// The other sites' inventories this one links into, in the order the
    /// build declared them — which is the order a reference with no
    /// inventory named searches them in, so the first listing a target wins.
    ///
    /// A build input rather than anything a document says, so it is neither
    /// per-document nor derived: set once when the index is built and never
    /// merged.
    #[serde(default)]
    pub external_inventories: Vec<ExternalInventory>,
    /// The types a reference finds in those without naming one (the site's
    /// `unprefixed_types`). A build input like `external_inventories`, set once
    /// when the index is built and never merged.
    #[serde(default, skip_serializing_if = "UnprefixedTypes::is_default")]
    pub unprefixed_types: UnprefixedTypes,
    /// The domain index pages the site writes (`rinx_site`'s
    /// `domain_indices`). A build input like `external_inventories`, set once
    /// when the index is built and never merged.
    #[serde(default)]
    pub domain_indices: BTreeSet<DomainIndex>,
    /// Whether the site has a search (`rinx_site`'s `search`): every page
    /// offers it, and `search.html` exists for `:ref:` to link. A build input
    /// like `domain_indices`, never merged.
    #[serde(default)]
    pub search: bool,
}

impl ProjectIndex {
    /// The names a reference written in `namespace` finds.
    #[must_use]
    pub fn names_seen_from(&self, namespace: &Namespace) -> NamesView<'_> {
        NamesView::new(self, self.names.0.get(namespace).unwrap_or(&NOTHING))
    }

    /// The names a reference written in the document at `doc_path` finds.
    #[must_use]
    pub fn names_seen_in(&self, doc_path: &str) -> NamesView<'_> {
        self.names_seen_from(self.namespace_of(doc_path))
    }

    /// The namespace that the document at `doc_path` defines its names in.
    #[must_use]
    pub fn namespace_of(&self, doc_path: &str) -> &Namespace {
        const UNNAMED: &Namespace = &Namespace::UNNAMED;
        self.document_namespaces.get(doc_path).unwrap_or(UNNAMED)
    }

    /// The names every namespace defines, for what lists those of the whole
    /// site. A reference is resolved by [`Self::names_seen_from`].
    pub fn names_by_namespace(&self) -> impl Iterator<Item = (&Namespace, &DefinedNames)> {
        self.names.0.iter()
    }

    /// The namespace called `name` and its names, or `None` if no document has it.
    pub(crate) fn namespace_called(&self, name: &str) -> Option<(&Namespace, &DefinedNames)> {
        let mut named = self.names.0.iter();
        named.find(|(it, _)| it.name() == Some(name))
    }

    /// The names of the namespace called `name`, or `None` if no document has it.
    pub(crate) fn names_called(&self, name: &str) -> Option<&DefinedNames> {
        self.namespace_called(name).map(|(_, names)| names)
    }

    /// Whether a document has the namespace called `name`.
    #[must_use]
    pub fn has_namespace(&self, name: &str) -> bool {
        self.names_called(name).is_some()
    }

    /// The names that `namespace` defines, to add to them.
    pub fn names_mut(&mut self, namespace: &Namespace) -> &mut DefinedNames {
        self.names.0.entry(namespace.clone()).or_default()
    }

    /// Records `names` as those that the document at `doc_path` of `namespace`
    /// defines.
    pub fn define_names(&mut self, doc_path: &str, namespace: &Namespace, names: DefinedNames) {
        if *namespace != Namespace::UNNAMED {
            let namespaces = &mut self.document_namespaces;
            namespaces.insert(doc_path.to_string(), namespace.clone());
        }
        self.names_mut(namespace).merge(names);
    }

    /// What the module index says of the module `name` that the document at
    /// `doc_path` describes.
    #[must_use]
    pub fn module_of_document(&self, name: &ObjectName, doc_path: &str) -> Option<&ModuleEntry> {
        let names = self.names.0.get(self.namespace_of(doc_path))?;
        let entry = names.modules.get(name)?;
        (entry.doc_path == doc_path).then_some(entry)
    }

    /// The name of every domain object of the site, once for each namespace that has
    /// one. Those that a namespace contests as every type it has are not among
    /// them.
    pub fn object_names(&self) -> impl Iterator<Item = &ObjectName> {
        let namespaces = self.names.0.values();
        namespaces.flat_map(|names| names.domain_objects.keys())
    }

    /// The name of every domain object that a namespace contests as at least one
    /// type.
    pub fn contested_object_names(&self) -> impl Iterator<Item = &ObjectName> {
        let namespaces = self.names.0.values();
        namespaces.flat_map(|names| names.ambiguous_definitions.domain_objects.keys())
    }

    /// The namespace whose names the site lists in its `objects.inv` as they are
    /// written, where another one has the same.
    ///
    /// That is the one of the module whose files are at the source root. Where its
    /// documents all have another one, it is that, as it is the one of the project
    /// then.
    #[must_use]
    pub fn site_namespace(&self) -> Namespace {
        let of_module = self.site_module.name().map(ModuleName::as_str);
        let of_module = Namespace::try_from(of_module.unwrap_or_default().to_string())
            .unwrap_or(Namespace::UNNAMED);
        let own = self
            .documents
            .iter()
            .filter(|path| module_of(path).is_none());
        let own: BTreeSet<&Namespace> = own.map(|path| self.namespace_of(path)).collect();
        match own.first() {
            Some(only) if own.len() == 1 => (*only).clone(),
            _ => of_module,
        }
    }

    /// What decides where a path written in the document at `doc_path` starts.
    #[must_use]
    pub fn written_in<'a>(&'a self, doc_path: &'a str) -> WrittenIn<'a> {
        self.site_module.written_in(doc_path)
    }

    /// Whether the site has a page or a linked file of the module `name`, whose own
    /// files are not at the source root.
    #[must_use]
    pub fn has_module(&self, name: &str) -> bool {
        let root = module_root(name);
        let has_one = |paths: &BTreeSet<String>| {
            let first = paths.range(root.clone()..).next();
            first.is_some_and(|path| path.starts_with(&root))
        };
        has_one(&self.documents) || has_one(&self.linked_files)
    }

    /// The document at `doc_path`, its path with its suffix, borrowed from
    /// the index, or `None` when this site has no such document.
    #[must_use]
    pub fn find_document(&self, doc_path: &str) -> Option<&str> {
        self.documents
            .get(doc_path)
            .or_else(|| {
                self.document_titles
                    .get_key_value(doc_path)
                    .map(|(path, _)| path)
            })
            .map(String::as_str)
    }

    /// The title of the document at `doc_path`, or `None` for a document with
    /// no heading — or no such document.
    #[must_use]
    pub fn document_title(&self, doc_path: &str) -> Option<&str> {
        self.document_titles.get(doc_path).map(String::as_str)
    }

    /// The current value of one attribute on one entity, after every applied
    /// `.. entity-update::`/`.. needextend::` — the entity's own declared
    /// value when nothing touched this field, else the derived history's
    /// current value.
    ///
    /// Never mutates anything: `entities[id].attributes` stays exactly as
    /// authored. Every reader of an entity's attribute values — the built-in
    /// rendering, a custom template, `EntitySubject`'s filter evaluation —
    /// must go through this rather than `entities` directly, or an update's
    /// effect will be invisible to it. See
    /// `docs/decisions/019-entity-update.md`.
    #[must_use]
    pub fn effective_attribute(&self, id: &EntityId, field: &str) -> Option<&AttributeValue> {
        if let Some(history) = self
            .entity_update_history
            .get(id)
            .and_then(|h| h.attributes.get(field))
        {
            return history.current.as_ref();
        }
        self.entities.get(id)?.attributes.get(field)
    }

    /// The current outgoing targets of one relation on one entity, after
    /// every applied `.. entity-update::`/`.. needextend::` — same rule as
    /// [`Self::effective_attribute`].
    #[must_use]
    pub fn effective_relation_targets(&self, id: &EntityId, relation: &str) -> &[EntityId] {
        if let Some(history) = self
            .entity_update_history
            .get(id)
            .and_then(|h| h.relations.get(relation))
        {
            return &history.current;
        }
        self.entities.get(id).map_or(&[], |r| r.targets(relation))
    }

    /// Whether the general index lists anything — a linked entry or a
    /// `see:`/`seealso:` redirect — and so whether pages link to it.
    #[must_use]
    pub fn has_genindex_entries(&self) -> bool {
        !self.genindex_entries.is_empty() || !self.genindex_redirects.is_empty()
    }

    /// Merges another `ProjectIndex` into this one.
    ///
    /// Per-document data is carried over. The names merge within their
    /// namespace ([`DefinedNames`]), and entities by the same rule: what
    /// several documents claim is defined by none, so the result is the same
    /// whichever order the documents arrive in.
    pub fn merge(&mut self, other: Self) {
        for (namespace, names) in other.names.0 {
            self.names_mut(&namespace).merge(names);
        }
        self.document_namespaces.extend(other.document_namespaces);
        merge_claims(
            &mut self.entities,
            &mut self.contested_entities,
            other.entities,
            other.contested_entities,
            |record| record.doc_path.as_str(),
            |record| record.doc_path,
        );

        self.document_titles.extend(other.document_titles);
        self.documents.extend(other.documents);
        self.no_search_documents.extend(other.no_search_documents);
        self.document_outlines.extend(other.document_outlines);
        self.heading_slugs.extend(other.heading_slugs);
        self.toctrees.extend(other.toctrees);
        self.genindex_entries.extend(other.genindex_entries);
        self.genindex_redirects.extend(other.genindex_redirects);
        self.sectnum.extend(other.sectnum);
        self.numbering_steps.extend(other.numbering_steps);
        // Accumulates like `genindex_entries`; applying it is a later phase's
        // job, not this merge's.
        self.entity_updates.extend(other.entity_updates);
        if !other.site_module.is_unnamed() {
            self.site_module = other.site_module;
        }
        // root_documents, page_order, section_numbers, element_numbers,
        // entity_backlinks, entity_update_history and title_headings are built globally
        // from the whole graph, so they are recomputed rather than merged;
        // external_inventories, unprefixed_types, domain_indices, search and linked_files depend on
        // build inputs no document contributes to, so they are kept as they are
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        Defined, labels_in, names_in, names_mut, names_of, namespace, requirement_record, seen,
    };
    use crate::{AmbiguousDefinitions, TermLocation};
    use rinx_ast::{ObjectType, PyObjectType, TargetName, TermName};

    #[test]
    fn test_has_module_looks_at_pages_and_linked_files() {
        // Given
        let mut index = ProjectIndex::default();
        for doc in ["a.rst", "_external/b/a.rst"] {
            index.documents.insert(doc.to_string());
        }
        index.linked_files.insert("_external/c/a.csv".to_string());

        // When / Then
        assert!(index.has_module("b"));
        assert!(index.has_module("c"));
        assert!(!index.has_module("a"));
    }

    #[test]
    fn test_written_in_knows_the_module_at_the_source_root() {
        // Given
        let index = ProjectIndex {
            site_module: ModuleName::new("maindocs").ok().into(),
            ..ProjectIndex::default()
        };

        // When
        let written_in = index.written_in("_external/extdocs/a.rst");

        // Then
        assert_eq!(written_in.doc_path(), "_external/extdocs/a.rst");
        assert_eq!(written_in.site_module(), Some("maindocs"));
    }

    #[test]
    fn test_merge_carries_toctrees_and_outlines_from_the_other_index() {
        // Given — an index merged with a freshly analyzed document. Both
        // fields must survive, or a page renders navigation the edited
        // document no longer describes.
        let mut stale = ProjectIndex::default();
        stale.toctrees.insert(
            "index.rst".to_string(),
            vec![crate::DocumentToctree {
                toctree: rinx_ast::Toctree::default(),
                place: crate::ToctreePlace::default(),
            }],
        );

        let mut fresh = ProjectIndex::default();
        fresh.toctrees.insert(
            "guide.rst".to_string(),
            vec![crate::DocumentToctree {
                toctree: rinx_ast::Toctree::default(),
                place: crate::ToctreePlace::default(),
            }],
        );
        fresh.document_outlines.insert(
            "guide.rst".to_string(),
            crate::DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![crate::OutlineSection {
                    title: "Setup".to_string(),
                    id: rinx_ast::SectionId::from_title("Setup"),
                    children: Vec::new(),
                }],
            },
        );

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(
            names_of(&stale).ambiguous_definitions,
            AmbiguousDefinitions::default()
        );
        assert!(stale.toctrees.contains_key("index.rst"));
        assert!(stale.toctrees.contains_key("guide.rst"));
        assert_eq!(stale.document_outlines["guide.rst"].sections.len(), 1);
    }

    #[test]
    fn test_merge_carries_slugs_but_no_title_headings_or_linked_files() {
        // Given
        let heading = LinkedHeading {
            id: "setup".to_string(),
            title: "Setup".to_string(),
        };
        let mut fresh = ProjectIndex::default();
        fresh.heading_slugs.insert(
            "guide.md".to_string(),
            [("setup".to_string(), heading.clone())].into(),
        );
        fresh
            .title_headings
            .insert("guide.md".to_string(), heading.clone());
        fresh.linked_files.insert("notes.txt".to_string());
        let mut index = ProjectIndex::default();

        // When
        index.merge(fresh);

        // Then
        assert_eq!(index.heading_slugs["guide.md"]["setup"], heading);
        assert!(index.title_headings.is_empty());
        assert!(index.linked_files.is_empty());
    }

    #[test]
    fn test_an_index_without_markdown_holds_nothing_for_its_links() {
        // Given
        let index = ProjectIndex::default();

        // When
        let json = serde_json::to_string(&index).unwrap();

        // Then
        for field in ["heading_slugs", "title_headings", "linked_files"] {
            assert!(!json.contains(field), "{field}");
        }
    }

    #[test]
    fn test_merge_carries_numbering_input_but_not_numbers() {
        // Given a stale index holding numbers, and a fresh document's analysis
        let mut stale = ProjectIndex::default();
        let mut numbers = crate::ElementNumbers::default();
        numbers.set(0, vec![1]);
        stale
            .element_numbers
            .insert("index.rst".to_string(), numbers);

        let mut fresh = ProjectIndex::default();
        fresh.numbering_steps.insert(
            "guide.rst".to_string(),
            vec![crate::NumberingStep::Element {
                kind: rinx_ast::EnumerableKind::Figure,
                sections: Vec::new(),
            }],
        );
        names_mut(&mut fresh).numref_targets.insert(
            TargetName::new("fig"),
            crate::NumrefTarget {
                doc_path: "guide.rst".to_string(),
                subject: crate::NumrefSubject::Element {
                    ordinal: 0,
                    kind: rinx_ast::EnumerableKind::Figure,
                },
            },
        );
        let mut fresh_numbers = crate::ElementNumbers::default();
        fresh_numbers.set(0, vec![9]);
        fresh
            .element_numbers
            .insert("guide.rst".to_string(), fresh_numbers);

        // When
        stale.merge(fresh);

        // Then — the input merges; the project-wide numbers are recomputed
        assert!(stale.numbering_steps.contains_key("guide.rst"));
        assert!(
            names_of(&stale)
                .numref_targets
                .contains_key(&TargetName::new("fig"))
        );
        assert!(!stale.element_numbers.contains_key("guide.rst"));
        assert!(stale.element_numbers.contains_key("index.rst"));
    }

    #[test]
    fn test_merge_carries_sectnum_options_from_the_other_index() {
        // Given
        let mut stale = ProjectIndex::default();
        let mut fresh = ProjectIndex::default();
        fresh
            .sectnum
            .insert("guide.rst".to_string(), SectnumOptions::default());

        // When
        stale.merge(fresh);

        // Then
        assert!(stale.sectnum.contains_key("guide.rst"));
    }

    #[test]
    fn test_merge_carries_the_documents_of_the_other_index() {
        // Given — a stale index and a fresh analysis of a titleless page
        let mut stale = ProjectIndex::default();
        stale.documents.insert("index.rst".to_string());
        let mut fresh = ProjectIndex::default();
        fresh.documents.insert("notes.rst".to_string());

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(stale.find_document("index.rst"), Some("index.rst"));
        assert_eq!(stale.find_document("notes.rst"), Some("notes.rst"));
    }

    #[test]
    fn test_find_document_knows_a_titled_document_from_an_older_index() {
        // Given — an index written before `documents` existed
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("guide.rst".to_string(), "Guide".to_string());

        // When / Then
        assert_eq!(index.find_document("guide.rst"), Some("guide.rst"));
        assert_eq!(index.find_document("missing.rst"), None);
    }

    #[test]
    fn test_document_title_is_none_for_a_titleless_document() {
        // Given
        let mut index = ProjectIndex::default();
        index.documents.insert("notes.rst".to_string());
        index
            .document_titles
            .insert("guide.rst".to_string(), "Guide".to_string());

        // When / Then
        assert_eq!(index.document_title("guide.rst"), Some("Guide"));
        assert_eq!(index.document_title("notes.rst"), None);
    }

    #[test]
    fn test_merge_keeps_the_external_inventories_of_the_base_index() {
        // Given — a stale index that knows an inventory, and a fresh
        // single-document analysis that never does
        let mut stale = ProjectIndex {
            external_inventories: vec![ExternalInventory::new(
                rinx_inventory::InventoryName::new("python").unwrap(),
                "https://docs.python.org/3/".to_string(),
                rinx_inventory::Inventory::default(),
            )],
            unprefixed_types: UnprefixedTypes::not_disabled(&["std:doc"]),
            ..ProjectIndex::default()
        };
        let fresh = ProjectIndex::default();

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(stale.external_inventories.len(), 1);
        assert!(stale.unprefixed_types.allows("py:class"));
    }

    #[test]
    fn test_merge_keeps_whether_the_base_index_has_search() {
        // Given
        let mut index = ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        };

        // When — a document's analysis, which knows of no setting
        index.merge(ProjectIndex::default());

        // Then
        assert!(index.search);
    }

    #[test]
    fn test_an_index_written_without_search_reads_as_having_none() {
        // Given
        let json = r#"{"names":{},"document_titles":{}}"#;

        // When
        let index: ProjectIndex = serde_json::from_str(json).unwrap();

        // Then
        assert!(!index.search);
    }

    #[test]
    fn test_no_search_documents_merge_and_are_written_only_where_there_are_any() {
        // Given
        let mut index = ProjectIndex::default();
        let mut left_out = ProjectIndex::default();
        left_out.no_search_documents.insert("a.rst".to_string());
        assert!(
            !serde_json::to_string(&index)
                .unwrap()
                .contains("no_search_documents")
        );

        // When
        index.merge(left_out);
        let read: ProjectIndex =
            serde_json::from_str(&serde_json::to_string(&index).unwrap()).unwrap();

        // Then
        assert_eq!(
            read.no_search_documents,
            BTreeSet::from(["a.rst".to_string()])
        );
    }

    #[test]
    fn test_merge_combines_indices_without_error() {
        // Given
        let mut idx1 = ProjectIndex::default();
        let idx2 = ProjectIndex::default();

        // When
        idx1.merge(idx2);

        // Then
        // Since we don't have fields to assert equality on right now,
        // we just ensure the execution path is hit without issues.
        let _ = format!("{idx1:?}");
    }

    #[test]
    fn test_merge_accumulates_genindex_entries_from_two_documents() {
        // Given
        let mut idx1 = ProjectIndex::default();
        idx1.genindex_entries.push(GenIndexEntry {
            primary: "foo".to_string(),
            subentry: None,
            index_key: None,
            main: false,
            doc_path: "a.rst".to_string(),
            anchor: "index-0".to_string(),
        });

        let mut idx2 = ProjectIndex::default();
        idx2.genindex_entries.push(GenIndexEntry {
            primary: "foo".to_string(),
            subentry: None,
            index_key: None,
            main: false,
            doc_path: "b.rst".to_string(),
            anchor: "index-0".to_string(),
        });

        // When
        idx1.merge(idx2);

        // Then — both locations kept, no dedup and nothing contested
        assert_eq!(
            names_of(&idx1).ambiguous_definitions,
            AmbiguousDefinitions::default()
        );
        assert_eq!(idx1.genindex_entries.len(), 2);
    }

    #[test]
    fn test_has_genindex_entries_counts_entries_and_redirects() {
        // Given
        let empty = ProjectIndex::default();
        let mut with_redirect = ProjectIndex::default();
        with_redirect.genindex_redirects.push(GenIndexRedirect {
            primary: "goto".to_string(),
            kind: crate::GenIndexRedirectKind::See,
            target: "jump".to_string(),
        });
        let mut with_entry = ProjectIndex::default();
        with_entry.genindex_entries.push(GenIndexEntry {
            primary: "foo".to_string(),
            subentry: None,
            index_key: None,
            main: false,
            doc_path: "a.rst".to_string(),
            anchor: "index-0".to_string(),
        });

        // When / Then
        assert!(!empty.has_genindex_entries());
        assert!(with_redirect.has_genindex_entries());
        assert!(with_entry.has_genindex_entries());
    }

    #[test]
    fn test_merge_accumulates_genindex_redirects_from_two_documents() {
        // Given
        let redirect = GenIndexRedirect {
            primary: "goto".to_string(),
            kind: crate::GenIndexRedirectKind::See,
            target: "jump".to_string(),
        };
        let mut idx1 = ProjectIndex::default();
        idx1.genindex_redirects.push(redirect.clone());
        let mut idx2 = ProjectIndex::default();
        idx2.genindex_redirects.push(redirect);

        // When
        idx1.merge(idx2);

        // Then — both kept, as entries are
        assert_eq!(
            names_of(&idx1).ambiguous_definitions,
            AmbiguousDefinitions::default()
        );
        assert_eq!(idx1.genindex_redirects.len(), 2);
    }

    #[test]
    fn test_project_index_round_trips_through_json() {
        // Given — a populated index exercising every field
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("section-1"), "api.rst".to_string());
        index
            .document_titles
            .insert("api.rst".to_string(), "API".to_string());
        index.root_documents.push("api.rst".to_string());
        index.page_order.push("api.rst".to_string());
        index.toctrees.insert(
            "api.rst".to_string(),
            vec![DocumentToctree {
                toctree: rinx_ast::Toctree::default(),
                place: crate::ToctreePlace::default(),
            }],
        );
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "greet",
            "api.rst",
        );
        index.genindex_entries.push(GenIndexEntry {
            primary: "greet (function)".to_string(),
            subentry: None,
            index_key: None,
            main: false,
            doc_path: "api.rst".to_string(),
            anchor: "py:function:greet".to_string(),
        });
        index.sectnum.insert(
            "api.rst".to_string(),
            SectnumOptions {
                prefix: "Appendix ".to_string(),
                ..SectnumOptions::default()
            },
        );
        index.entity_updates.push(crate::EntityUpdateRecord {
            doc_path: "api.rst".to_string(),
            update: rinx_ast::EntityUpdate::new(
                rinx_ast::EntityUpdateSource::EntityUpdate,
                rinx_ast::UpdateTarget {
                    candidate_id: EntityId::new("REQ_001").ok().map(Into::into),
                    filter: None,
                    raw: "REQ_001".to_string(),
                },
            ),
            scope: rinx_scope::Scope::default(),
            captions_before: 0,
            unlabelled_equations: Vec::new(),
        });

        // When — serialize and deserialize
        let json = serde_json::to_string(&index).unwrap();
        let deserialized: ProjectIndex = serde_json::from_str(&json).unwrap();

        // Then — round-trips correctly
        assert_eq!(deserialized, index);
    }

    #[test]
    fn test_project_index_deserializes_when_optional_fields_are_missing() {
        // Given — a JSON blob only carrying the two non-`#[serde(default)]`
        // fields, matching an older on-disk `.index` format written before
        // the toctree graph, glossary terms, domain objects and genindex
        // entries existed.
        let json = r#"{"names":{},"document_titles": {}}"#;

        // When
        let index: ProjectIndex = serde_json::from_str(json).unwrap();

        // Then — missing fields default to empty rather than failing to parse
        assert!(index.toctrees.is_empty());
        assert!(index.root_documents.is_empty());
        assert!(index.page_order.is_empty());
        assert!(names_of(&index).glossary_terms.is_empty());
        assert!(names_of(&index).domain_objects.is_empty());
        assert!(index.genindex_entries.is_empty());
        assert!(index.sectnum.is_empty());
        assert!(index.entity_updates.is_empty());
        assert!(index.entity_update_history.is_empty());
    }

    #[test]
    fn test_effective_attribute_falls_back_to_the_record_when_untouched() {
        // Given — no history entry at all for this entity
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_001").unwrap();
        index.entities.insert(id.clone(), requirement_record());

        // When
        let value = index.effective_attribute(&id, "status");

        // Then
        assert_eq!(value, Some(&AttributeValue::String("open".to_string())));
    }

    #[test]
    fn test_effective_attribute_prefers_the_history_current_value() {
        // Given — an update has touched `status`
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_001").unwrap();
        index.entities.insert(id.clone(), requirement_record());
        let mut history = EntityFieldHistory::default();
        history.attributes.insert(
            "status".to_string(),
            crate::AttributeFieldHistory {
                original: Some(AttributeValue::String("open".to_string())),
                applied: Vec::new(),
                current: Some(AttributeValue::String("closed".to_string())),
            },
        );
        index.entity_update_history.insert(id.clone(), history);

        // When
        let value = index.effective_attribute(&id, "status");

        // Then — the record itself is never touched
        assert_eq!(value, Some(&AttributeValue::String("closed".to_string())));
        assert_eq!(
            index.entities[&id].attributes["status"],
            AttributeValue::String("open".to_string())
        );
    }

    #[test]
    fn test_effective_attribute_is_none_when_the_history_cleared_the_field() {
        // Given
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_001").unwrap();
        index.entities.insert(id.clone(), requirement_record());
        let mut history = EntityFieldHistory::default();
        history.attributes.insert(
            "status".to_string(),
            crate::AttributeFieldHistory {
                original: Some(AttributeValue::String("open".to_string())),
                applied: Vec::new(),
                current: None,
            },
        );
        index.entity_update_history.insert(id.clone(), history);

        // When
        let value = index.effective_attribute(&id, "status");

        // Then
        assert_eq!(value, None);
    }

    #[test]
    fn test_effective_relation_targets_falls_back_to_the_record_when_untouched() {
        // Given
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_001").unwrap();
        index.entities.insert(id.clone(), requirement_record());

        // When
        let targets = index.effective_relation_targets(&id, "links");

        // Then
        assert_eq!(targets, [EntityId::new("SPEC_001").unwrap()]);
    }

    #[test]
    fn test_effective_relation_targets_prefers_the_history_current_targets() {
        // Given
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_001").unwrap();
        index.entities.insert(id.clone(), requirement_record());
        let mut history = EntityFieldHistory::default();
        history.relations.insert(
            "links".to_string(),
            crate::RelationFieldHistory {
                original: vec![EntityId::new("SPEC_001").unwrap()],
                applied: Vec::new(),
                current: vec![
                    EntityId::new("SPEC_001").unwrap(),
                    EntityId::new("SPEC_002").unwrap(),
                ],
            },
        );
        index.entity_update_history.insert(id.clone(), history);

        // When
        let targets = index.effective_relation_targets(&id, "links");

        // Then — the record itself is never touched
        assert_eq!(
            targets,
            [
                EntityId::new("SPEC_001").unwrap(),
                EntityId::new("SPEC_002").unwrap()
            ]
        );
        assert_eq!(
            index.entities[&id].outgoing["links"],
            [EntityId::new("SPEC_001").unwrap()]
        );
    }

    #[test]
    fn test_effective_attribute_is_none_for_an_entity_that_does_not_exist() {
        // Given
        let index = ProjectIndex::default();
        let id = EntityId::new("REQ_999").unwrap();

        // When / Then
        assert_eq!(index.effective_attribute(&id, "status"), None);
    }

    #[test]
    fn test_merge_accumulates_entity_updates_from_both_indices() {
        // Given
        let mut stale = ProjectIndex::default();
        stale.entity_updates.push(crate::EntityUpdateRecord {
            doc_path: "a.rst".to_string(),
            update: rinx_ast::EntityUpdate::new(
                rinx_ast::EntityUpdateSource::EntityUpdate,
                rinx_ast::UpdateTarget {
                    candidate_id: EntityId::new("REQ_001").ok().map(Into::into),
                    filter: None,
                    raw: "REQ_001".to_string(),
                },
            ),
            scope: rinx_scope::Scope::default(),
            captions_before: 0,
            unlabelled_equations: Vec::new(),
        });
        let mut fresh = ProjectIndex::default();
        fresh.entity_updates.push(crate::EntityUpdateRecord {
            doc_path: "b.rst".to_string(),
            update: rinx_ast::EntityUpdate::new(
                rinx_ast::EntityUpdateSource::NeedExtend,
                rinx_ast::UpdateTarget {
                    candidate_id: EntityId::new("REQ_002").ok().map(Into::into),
                    filter: None,
                    raw: "REQ_002".to_string(),
                },
            ),
            scope: rinx_scope::Scope::default(),
            captions_before: 0,
            unlabelled_equations: Vec::new(),
        });

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(stale.entity_updates.len(), 2);
    }

    /// An index of the document `doc_path` of `namespace`, which defines `label`.
    fn labelled(namespace: &str, doc_path: &str, label: &str) -> ProjectIndex {
        labels_in(&[(namespace, doc_path, label)])
    }

    /// `parts` merged in order.
    fn merged(parts: &[&ProjectIndex]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for part in parts {
            index.merge((*part).clone());
        }
        index
    }

    #[test]
    fn test_merge_contests_a_name_within_its_namespace_only_in_any_order() {
        // Given — `setup` twice without a namespace, and once in `extdocs`
        let (a, b) = (
            labelled("", "a.rst", "setup"),
            labelled("", "b.rst", "setup"),
        );
        let other = labelled("extdocs", "c.rst", "setup");

        // When
        let index = merged(&[&a, &b, &other]);

        // Then
        for order in [[&other, &a, &b], [&b, &other, &a]] {
            assert_eq!(merged(&order), index);
        }
        assert_eq!(merged(&[&a, &merged(&[&b, &other])]), index);
        let extdocs = Namespace::try_from("extdocs".to_string()).unwrap();
        let setup = TargetName::new("setup");
        let found = |namespace| {
            let label = index.names_seen_from(namespace).own_label(&setup);
            label.map(crate::Label::doc_path)
        };
        assert_eq!(found(&Namespace::UNNAMED), None);
        assert_eq!(found(&extdocs), Some("c.rst"));
        let contested = seen(&index).own_contested_label(&setup).map(BTreeSet::len);
        assert_eq!(contested, Some(2));
    }

    #[test]
    fn test_the_namespace_is_written_once_for_all_its_names() {
        // Given
        let (a, b) = (
            labelled("extdocs", "a.rst", "a"),
            labelled("extdocs", "b.rst", "b"),
        );
        let index = merged(&[&a, &b]);

        // When
        let json = serde_json::to_string(&index).unwrap();

        // Then
        let names = serde_json::to_string(&index.names).unwrap();
        assert_eq!(names.matches("extdocs").count(), 1, "{names}");
        assert_eq!(serde_json::from_str::<ProjectIndex>(&json).unwrap(), index);
    }

    #[test]
    fn test_define_names_keeps_all_names_by_namespace() {
        // Given
        let mut names = DefinedNames::default();
        let (label, term) = (TargetName::new("setup"), TermName::new("API"));
        names.targets.insert(label.clone(), "a.rst".to_string());
        let location = TermLocation::new("a.rst", "term-API");
        names.glossary_terms.insert(term.clone(), location);
        let mut index = ProjectIndex::default();

        // When
        index.define_names("a.rst", &namespace("extdocs"), names);

        // Then
        assert_eq!(*index.namespace_of("a.rst"), namespace("extdocs"));
        assert_eq!(*index.namespace_of("b.rst"), Namespace::UNNAMED);
        assert!(index.has_namespace("extdocs") && !index.has_namespace("other"));
        let there = index.names_seen_in("a.rst");
        assert!(there.own_label(&label).is_some() && there.own_terms().any(|(it, _)| *it == term));
        assert!(seen(&index).own_label(&label).is_none() && seen(&index).own_terms().count() == 0);
    }

    #[test]
    fn test_the_site_s_namespace_is_its_module_s_or_the_only_one_of_its_documents() {
        for (documents, expected) in [
            (&[("maindocs", "a"), ("sensor", "b")][..], "maindocs"),
            (&[("sensor", "a"), ("sensor", "b")][..], "sensor"),
            (&[("sensor", "a"), ("motor", "b")][..], "maindocs"),
            (
                &[("sensor", "a"), ("extdocs", "_external/extdocs/b")][..],
                "sensor",
            ),
            (&[("extdocs", "_external/extdocs/b")][..], "maindocs"),
        ] {
            // Given
            let labels: Vec<_> = documents
                .iter()
                .map(|(of, path)| (*of, *path, "x"))
                .collect();
            let index = ProjectIndex {
                site_module: ModuleName::new("maindocs").ok().into(),
                ..labels_in(&labels)
            };

            // When / Then
            assert_eq!(index.site_namespace(), namespace(expected), "{documents:?}");
        }
        assert_eq!(ProjectIndex::default().site_namespace(), Namespace::UNNAMED);
    }

    #[test]
    fn test_module_of_document_tells_two_of_one_name_apart() {
        // Given
        let mut index = ProjectIndex::default();
        let abc = ObjectName::new("abc");
        for (of, doc_path) in [("a", "a.rst"), ("b", "b.rst")] {
            let mut names = DefinedNames::default();
            names
                .modules
                .insert(abc.clone(), ModuleEntry::new(doc_path));
            index.define_names(doc_path, &namespace(of), names);
        }

        // When / Then
        for doc_path in ["a.rst", "b.rst"] {
            let entry = index.module_of_document(&abc, doc_path).unwrap();
            assert_eq!(entry.doc_path, doc_path);
        }
        assert_eq!(index.module_of_document(&abc, "c.rst"), None);
    }

    #[test]
    fn test_object_names_are_those_of_every_namespace() {
        // Given
        let index = names_in(
            &[
                ("a", "a", Defined::Class("A")),
                ("b", "b", Defined::Class("B")),
                ("b", "b", Defined::Class("C")),
                ("b", "b2", Defined::Class("C")),
            ],
            &[],
        );

        // When
        let defined: Vec<_> = index.object_names().map(ObjectName::as_str).collect();
        let contested: Vec<_> = index
            .contested_object_names()
            .map(ObjectName::as_str)
            .collect();

        // Then
        assert_eq!(defined, ["A", "B"]);
        assert_eq!(contested, ["C"]);
    }
}
