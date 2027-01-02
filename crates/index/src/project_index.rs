use crate::ambiguous_definitions::{AmbiguousDefinitions, merge_claims};
use crate::{
    AliasedTarget, DefinitionKey, DocumentNumbers, DocumentOutline, DocumentToctree, DomainIndex,
    ElementNumbers, EntityFieldHistory, EntityRecord, EntityUpdateRecord, EquationLocation,
    ExternalInventory, GenIndexEntry, GenIndexRedirect, LinkedHeading, ModuleEntry, NumberingStep,
    NumrefTarget, TermLocation, UnprefixedTypes,
};
use rinx_ast::{
    AttributeValue, EntityId, ObjectName, ObjectType, SectnumOptions, SiteModule, TargetName,
    TermName, WrittenIn, module_root,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A global symbol table built from all documents in the project.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectIndex {
    /// Maps every internal target — a `.. _label:`, a `:name:`, an entity —
    /// to the path of the document defining it.
    ///
    /// External targets (`.. _name: https://…`) are not here: docutils keeps
    /// one local to the document that writes it, so two documents may give
    /// one name different URLs, and the renderer reads them from the
    /// document itself. A target leading to one of the document's own places
    /// is here, as in Sphinx ([`Self::target_aliases`]).
    pub targets: BTreeMap<TargetName, String>,
    /// Maps an internal target to the title of the section it labels — the
    /// text a `:ref:` written without an explicit title shows, as in Sphinx.
    ///
    /// Only a target written directly above a heading has one; any other
    /// target is absent, and a bare `:ref:` to it falls back to the label.
    /// Read through [`Self::target_title`], which knows an entity's title from
    /// its record. Per-document data, so it merges like `targets`.
    #[serde(default)]
    pub target_titles: BTreeMap<TargetName, String>,
    /// The anchor a target renders with, for the targets whose anchor is not
    /// simply their name — an entity's is `entity-<id>`, in the id's own case,
    /// and a label's is its name as docutils spells an id (`my-label` for
    /// `My label`), with a number after it when something else on its page
    /// holds that one (`rinx_ast::DocumentAnchors`).
    ///
    /// Read through [`Self::target_anchor`], never directly: that is the one
    /// place a `:ref:` link and a written `objects.inv` entry learn where a
    /// target is, so they cannot disagree. Per-document data, so it merges.
    #[serde(default)]
    pub target_anchors: BTreeMap<TargetName, String>,
    /// The targets that are aliases (`.. _docs: install_`), each with what it
    /// leads to in its document. An alias is a target like any other, with
    /// its title and anchor recorded under its own name; this says which
    /// definition a reference to it reaches ([`Self::target_definition`]).
    /// Per-document data, so it merges.
    #[serde(default)]
    pub target_aliases: BTreeMap<TargetName, AliasedTarget>,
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
    /// Where each glossary term is defined, by its name as its glossary
    /// spells it: Sphinx's inventory, general index and first lookup keep the
    /// case. A `:term:` may be written in another, so look one up through
    /// [`Self::find_term`].
    #[serde(default)]
    pub glossary_terms: BTreeMap<TermName, TermLocation>,
    /// Maps a domain object's qualified name (e.g. `xmlrpc.client.fault`) to
    /// every object type it's been defined under and the document path
    /// containing that `Directive::DomainObject` definition. Keyed by name
    /// first (rather than baking the object type into a single flat key)
    /// so a reference can be resolved against any of the object types real
    /// Sphinx treats as mutually aliasable for the same name (see
    /// [`ObjectType::role_alias_candidates`]) — e.g. `CPython` documents
    /// `Fault` via `.. class::` but references it via `:exc:`.
    ///
    /// The key is an [`ObjectName`], the name as its definition spelled it:
    /// Sphinx keys these names case-sensitively, so `PyObject_Malloc` and
    /// `PyObject_MALLOC` are two objects, and a written `objects.inv` names
    /// each as it was written.
    #[serde(default)]
    pub domain_objects: BTreeMap<ObjectName, BTreeMap<ObjectType, String>>,
    /// Every indexed `.. py:module::`, keyed like `domain_objects` so a
    /// resolved `:mod:` finds its entry by the name it resolved to.
    /// Per-document data, merged last-writer-wins like `domain_objects`. A
    /// module written with `:no-index:` is absent, as it is from Sphinx's own
    /// `modules`.
    #[serde(default)]
    pub modules: BTreeMap<ObjectName, ModuleEntry>,
    /// Entries for the site-wide general index page, accumulated (not
    /// deduplicated) across every document — the same term legitimately
    /// appearing from multiple locations is expected, not an error.
    #[serde(default)]
    pub genindex_entries: Vec<GenIndexEntry>,
    /// The general index's `see:`/`seealso:` entries, which link nowhere and
    /// so are kept apart from `genindex_entries`. Accumulated like them.
    #[serde(default)]
    pub genindex_redirects: Vec<GenIndexRedirect>,
    /// Maps a `.. math::` label to the document defining it and the equation
    /// number it was given, so an `:eq:` in any document can render that
    /// number as its link text. See [`EquationLocation`] for the numbering
    /// rules.
    #[serde(default)]
    pub equations: BTreeMap<TargetName, EquationLocation>,
    /// Each document's `numfig` numbering walk: its captioned elements and
    /// its toctrees, in document order. Per-document, so it merges — see
    /// [`NumberingStep`].
    #[serde(default)]
    pub numbering_steps: BTreeMap<String, Vec<NumberingStep>>,
    /// What each label a `:numref:` may name points at. Per-document data,
    /// merged like `targets`.
    #[serde(default)]
    pub numref_targets: BTreeMap<TargetName, NumrefTarget>,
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
    /// The definitions two or more documents claim, which the families above
    /// therefore leave out — see [`AmbiguousDefinitions`].
    #[serde(default, skip_serializing_if = "AmbiguousDefinitions::is_empty")]
    pub ambiguous_definitions: AmbiguousDefinitions,
}

impl ProjectIndex {
    /// Registers a domain object's definition under its qualified name,
    /// keyed further by its own object type — shared by
    /// `analyzer::index_domain_object` and by tests, so both always agree on
    /// how a `domain_objects` entry is shaped. Last-writer-wins if the same
    /// `(qualified_name, object_type)` pair is inserted twice.
    pub fn insert_domain_object(
        &mut self,
        object_type: ObjectType,
        qualified_name: &str,
        doc_path: impl Into<String>,
    ) {
        self.domain_objects
            .entry(ObjectName::new(qualified_name))
            .or_default()
            .insert(object_type, doc_path.into());
    }

    /// The equation that has `name` as its `:name:` and as its label, so that a
    /// target and an equation of that name are one thing.
    #[must_use]
    pub fn named_equation(&self, name: &TargetName) -> Option<&EquationLocation> {
        self.equations
            .get(name)
            .filter(|equation| equation.is_labelled_by_name)
    }

    /// The fragment a link to the internal target `name` uses: the anchor
    /// recorded for it, or else the normalized name itself, which is the `id`
    /// of every label whose name is spelled like one already.
    #[must_use]
    pub fn target_anchor<'a>(&'a self, name: &'a TargetName) -> &'a str {
        self.target_anchors
            .get(name)
            .map_or(name.as_str(), String::as_str)
    }

    /// The entity that the target `name` leads to, by its id: the entity's own
    /// target or an alias of it.
    #[must_use]
    pub fn target_entity(&self, name: &TargetName) -> Option<(&EntityId, &EntityRecord)> {
        // A target's name is lowercased, so only the anchor has the id as written.
        let id = EntityId::new(rinx_ast::entity_of_anchor(self.target_anchor(name))?).ok()?;
        let (id, record) = self.entities.get_key_value(&id)?;
        (self.targets.get(name) == Some(&record.doc_path)).then_some((id, record))
    }

    /// What a reference to the target `name` shows that has no text of its own:
    /// for an entity what a role shows ([`EntityRecord::display_text`]), else
    /// the title of what the target labels, if it has one.
    #[must_use]
    pub fn target_title(&self, name: &TargetName) -> Option<&str> {
        match self.target_entity(name) {
            Some((id, record)) => Some(record.display_text(id)),
            None => self.target_titles.get(name).map(String::as_str),
        }
    }

    /// The definition a reference to the target `name` reaches: the label
    /// itself, or what it is an alias of.
    #[must_use]
    pub fn target_definition(&self, name: &TargetName) -> DefinitionKey {
        self.target_aliases.get(name).map_or_else(
            || DefinitionKey::Label(name.clone()),
            AliasedTarget::definition,
        )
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
    /// Per-document data is carried over, and every family of definitions is
    /// merged by [`merge_claims`]'s rule: a name one document defines is
    /// defined, a name several documents claim is moved to
    /// [`Self::ambiguous_definitions`] and defined by none — so the result is
    /// the same whichever order the documents arrive in. Data attached to a
    /// label (its title, anchor and `:numref:` subject) leaves with it.
    pub fn merge(&mut self, other: Self) {
        let mut contested = std::mem::take(&mut self.ambiguous_definitions);
        let incoming = other.ambiguous_definitions;
        merge_claims(
            &mut self.targets,
            &mut contested.targets,
            other.targets,
            incoming.targets,
            String::as_str,
            std::convert::identity,
        );
        merge_claims(
            &mut self.glossary_terms,
            &mut contested.glossary_terms,
            other.glossary_terms,
            incoming.glossary_terms,
            |location| location.doc_path.as_str(),
            |location| (location.doc_path, location.anchor),
        );
        merge_claims(
            &mut self.equations,
            &mut contested.equations,
            other.equations,
            incoming.equations,
            |location| location.doc_path.as_str(),
            |location| location.doc_path,
        );
        merge_claims(
            &mut self.entities,
            &mut contested.entities,
            other.entities,
            incoming.entities,
            |record| record.doc_path.as_str(),
            |record| record.doc_path,
        );
        self.merge_domain_objects(
            &mut contested,
            other.domain_objects,
            incoming.domain_objects,
        );

        self.target_titles.extend(other.target_titles);
        self.target_anchors.extend(other.target_anchors);
        self.target_aliases.extend(other.target_aliases);
        self.numref_targets.extend(other.numref_targets);
        self.modules.extend(other.modules);
        self.target_titles
            .retain(|name, _| !contested.targets.contains_key(name));
        self.target_anchors
            .retain(|name, _| !contested.targets.contains_key(name));
        self.target_aliases
            .retain(|name, _| !contested.targets.contains_key(name));
        self.numref_targets
            .retain(|name, _| !contested.targets.contains_key(name));
        self.modules.retain(|name, _| {
            contested
                .domain_object(name, ObjectType::Py(rinx_ast::PyObjectType::Module))
                .is_none()
        });
        self.ambiguous_definitions = contested;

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

    /// [`Self::merge`]'s step for domain objects, whose definitions are keyed
    /// by name *and* object type: [`merge_claims`] runs on each incoming
    /// name's map of object types, so a merge costs what it brings in rather
    /// than what the index already holds.
    fn merge_domain_objects(
        &mut self,
        contested: &mut AmbiguousDefinitions,
        mut incoming: BTreeMap<ObjectName, BTreeMap<ObjectType, String>>,
        mut incoming_contested: BTreeMap<ObjectName, BTreeMap<ObjectType, BTreeSet<String>>>,
    ) {
        let names: BTreeSet<ObjectName> = incoming
            .keys()
            .chain(incoming_contested.keys())
            .cloned()
            .collect();
        for name in names {
            let defined = self.domain_objects.entry(name.clone()).or_default();
            let claimed = contested.domain_objects.entry(name.clone()).or_default();
            merge_claims(
                defined,
                claimed,
                incoming.remove(&name).unwrap_or_default(),
                incoming_contested.remove(&name).unwrap_or_default(),
                String::as_str,
                std::convert::identity,
            );
            let (none_defined, none_claimed) = (defined.is_empty(), claimed.is_empty());
            if none_defined {
                self.domain_objects.remove(&name);
            }
            if none_claimed {
                contested.domain_objects.remove(&name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{CObjectType, Domain, ModuleName, PyObjectType};

    /// Looks up a domain object by the pre-refactor flat `"domain:objtype:name"`
    /// key shape (e.g. `"py:function:greet"`), so test expectations can stay
    /// expressed as a single string instead of repeating two-level map
    /// navigation at every call site below. Duplicated from
    /// `rinx_analyzer`'s own test-only helper of the same name — that
    /// copy backs `analyze()`/`build_project_index()` tests which stay in
    /// `analyzer`, this one backs `ProjectIndex`-only tests.
    fn lookup_domain_object<'a>(index: &'a ProjectIndex, flat_key: &str) -> Option<&'a String> {
        let mut parts = flat_key.splitn(3, ':');
        let domain: Domain = parts.next()?.parse().ok()?;
        let objtype_str = parts.next()?;
        let name = parts.next()?;
        let object_type = ObjectType::from_directive_name(domain, objtype_str)?;
        index
            .domain_objects
            .get(&ObjectName::new(name))?
            .get(&object_type)
    }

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

    /// An index with the target `name`, defined in `doc_path` with `anchor`, and
    /// the entity `REQ_1` of `reqs.rst`, called `title`.
    fn index_with_entity(
        name: &str,
        doc_path: &str,
        anchor: &str,
        title: Option<&str>,
    ) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        let record = EntityRecord {
            title: title.map(str::to_string),
            doc_path: "reqs.rst".to_string(),
            ..requirement_record()
        };
        index
            .entities
            .insert(EntityId::new("REQ_1").unwrap(), record);
        let name = TargetName::new(name);
        index.targets.insert(name.clone(), doc_path.to_string());
        index.target_anchors.insert(name, anchor.to_string());
        index
    }

    #[test]
    fn test_target_entity_is_what_the_anchor_names_in_the_same_document() {
        for (name, doc_path, anchor, expected) in [
            ("REQ_1", "reqs.rst", "entity-REQ_1", Some("REQ_1")),
            ("alias", "reqs.rst", "entity-REQ_1", Some("REQ_1")),
            ("entity-REQ_1", "other.rst", "entity-REQ_1", None),
            ("entity-x", "reqs.rst", "entity-x", None),
            ("REQ_1", "reqs.rst", "req-1", None),
        ] {
            // Given
            let index = index_with_entity(name, doc_path, anchor, None);

            // When
            let found = index.target_entity(&TargetName::new(name));

            // Then
            let found = found.map(|(id, _)| id.as_str());
            assert_eq!(found, expected, "{name} at {doc_path}#{anchor}");
        }
    }

    #[test]
    fn test_target_title_of_an_entity_is_its_title_or_its_id() {
        for (title, expected) in [(Some("The lid"), "The lid"), (None, "REQ_1")] {
            // Given
            let index = index_with_entity("REQ_1", "reqs.rst", "entity-REQ_1", title);

            // When / Then
            let name = TargetName::new("REQ_1");
            assert_eq!(index.target_title(&name), Some(expected));
        }
    }

    #[test]
    fn test_target_title_of_another_target_is_the_recorded_one() {
        // Given
        let mut index = ProjectIndex::default();
        let name = TargetName::new("install");
        index
            .target_titles
            .insert(name.clone(), "Installing".to_string());

        // When / Then
        assert_eq!(index.target_title(&name), Some("Installing"));
        assert_eq!(index.target_title(&TargetName::new("bare")), None);
    }

    #[test]
    fn test_named_equation_is_one_labelled_by_its_name() {
        // Given
        let mut index = ProjectIndex::default();
        let location = EquationLocation::new("math.rst", 1, "equation-a");
        let named = EquationLocation {
            is_labelled_by_name: true,
            ..location.clone()
        };
        index.equations.insert(TargetName::new("a"), location);
        index.equations.insert(TargetName::new("b"), named.clone());

        // When / Then
        assert_eq!(index.named_equation(&TargetName::new("a")), None);
        assert_eq!(index.named_equation(&TargetName::new("b")), Some(&named));
    }

    #[test]
    fn test_lookup_domain_object_finds_inserted_entry() {
        // Given
        let mut index = ProjectIndex::default();
        index.insert_domain_object(ObjectType::Py(PyObjectType::Function), "greet", "api.rst");

        // When / Then
        assert_eq!(
            lookup_domain_object(&index, "py:function:greet"),
            Some(&"api.rst".to_string())
        );
    }

    #[test]
    fn test_lookup_domain_object_returns_none_for_missing_name() {
        // Given
        let index = ProjectIndex::default();

        // When / Then
        assert_eq!(lookup_domain_object(&index, "py:function:greet"), None);
    }

    #[test]
    fn test_lookup_domain_object_returns_none_when_name_present_under_different_objtype() {
        // Given
        let mut index = ProjectIndex::default();
        index.insert_domain_object(ObjectType::Py(PyObjectType::Class), "Fault", "xmlrpc.rst");

        // When / Then
        assert_eq!(lookup_domain_object(&index, "py:function:Fault"), None);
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
        assert_eq!(stale.ambiguous_definitions, AmbiguousDefinitions::default());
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
        fresh.numref_targets.insert(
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
        assert!(stale.numref_targets.contains_key(&TargetName::new("fig")));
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
    fn test_merge_carries_target_titles_from_the_other_index() {
        // Given — a fresh analysis whose heading title changed
        let mut stale = ProjectIndex::default();
        stale
            .target_titles
            .insert(TargetName::new("intro"), "Old title".to_string());
        let mut fresh = ProjectIndex::default();
        fresh
            .target_titles
            .insert(TargetName::new("intro"), "New title".to_string());

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(
            stale.target_titles.get(&TargetName::new("intro")),
            Some(&"New title".to_string())
        );
    }

    /// The index of `doc_path`, whose `docs` is an alias of `install`.
    fn index_with_alias(doc_path: &str) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        let alias = TargetName::new("docs");
        index.targets.insert(alias.clone(), doc_path.to_string());
        index
            .target_aliases
            .insert(alias, AliasedTarget::Label(TargetName::new("install")));
        index
    }

    #[test]
    fn test_target_definition_is_what_an_alias_stands_for() {
        // Given
        let index = index_with_alias("guide.rst");
        let install = DefinitionKey::Label(TargetName::new("install"));

        // When / Then
        assert_eq!(index.target_definition(&TargetName::new("docs")), install);
        assert_eq!(
            index.target_definition(&TargetName::new("install")),
            install
        );
    }

    #[test]
    fn test_merge_carries_aliases_and_drops_a_contested_one() {
        // Given
        let mut merged = ProjectIndex::default();

        // When / Then
        merged.merge(index_with_alias("guide.rst"));
        assert_eq!(merged.target_aliases.len(), 1);
        merged.merge(index_with_alias("other.rst"));
        assert!(merged.target_aliases.is_empty());
        assert_eq!(
            merged.ambiguous_definitions.targets[&TargetName::new("docs")].len(),
            2
        );
    }

    #[test]
    fn test_merge_carries_modules_from_the_other_index() {
        // Given — a fresh analysis that changed one module's synopsis
        let mut stale = ProjectIndex::default();
        stale
            .modules
            .insert(ObjectName::new("abc"), ModuleEntry::new("library/abc.rst"));
        stale.modules.insert(
            ObjectName::new("zlib"),
            ModuleEntry::new("library/zlib.rst"),
        );
        let mut fresh = ProjectIndex::default();
        fresh.modules.insert(
            ObjectName::new("abc"),
            ModuleEntry {
                synopsis: Some("Abstract base classes.".to_string()),
                ..ModuleEntry::new("library/abc.rst")
            },
        );

        // When
        stale.merge(fresh);

        // Then — the fresh entry wins, the untouched one is kept
        assert_eq!(
            stale.modules[&ObjectName::new("abc")].synopsis.as_deref(),
            Some("Abstract base classes.")
        );
        assert!(stale.modules.contains_key(&ObjectName::new("zlib")));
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
        let json = r#"{"targets":{},"document_titles":{}}"#;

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
    fn test_merge_combines_glossary_terms_from_two_documents() {
        // Given
        let mut idx1 = ProjectIndex::default();
        idx1.glossary_terms.insert(
            TermName::new("foo"),
            TermLocation::new("glossary_a.rst", "term-foo"),
        );

        let mut idx2 = ProjectIndex::default();
        idx2.glossary_terms.insert(
            TermName::new("bar"),
            TermLocation::new("glossary_b.rst", "term-bar"),
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(idx1.ambiguous_definitions, AmbiguousDefinitions::default());
        assert_eq!(idx1.glossary_terms.len(), 2);
        assert!(idx1.glossary_terms.contains_key(&TermName::new("foo")));
        assert!(idx1.glossary_terms.contains_key(&TermName::new("bar")));
    }

    #[test]
    fn test_merge_contests_a_glossary_term_two_documents_define() {
        // Given
        let mut idx1 = ProjectIndex::default();
        idx1.glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );
        let mut idx2 = ProjectIndex::default();
        idx2.glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("other.rst", "id1"),
        );

        // When
        idx1.merge(idx2);

        // Then — neither definition wins, and each keeps its anchor.
        assert!(idx1.glossary_terms.is_empty());
        assert_eq!(
            idx1.ambiguous_definitions.glossary_terms[&TermName::new("environment")],
            BTreeMap::from([
                ("glossary.rst".to_string(), "term-environment".to_string()),
                ("other.rst".to_string(), "id1".to_string()),
            ])
        );
    }
    #[test]
    fn test_merge_contests_a_label_and_drops_its_title_anchor_and_numref_subject() {
        // Given
        let mut first = ProjectIndex::default();
        first
            .targets
            .insert(TargetName::new("setup"), "a.rst".to_string());
        first
            .target_titles
            .insert(TargetName::new("setup"), "Setup".to_string());
        first
            .target_anchors
            .insert(TargetName::new("setup"), "setup".to_string());
        let mut second = ProjectIndex::default();
        second
            .targets
            .insert(TargetName::new("setup"), "b.rst".to_string());

        // When
        first.merge(second);

        // Then
        assert!(first.targets.is_empty());
        assert!(first.target_titles.is_empty());
        assert!(first.target_anchors.is_empty());
        assert!(
            first
                .ambiguous_definitions
                .targets
                .contains_key(&TargetName::new("setup"))
        );
    }
    #[test]
    fn test_merge_contests_a_domain_object_only_under_its_own_object_type() {
        // Given — `bytearray` the class in one document, and both a class and
        // a function `bytearray` in another.
        let mut first = ProjectIndex::default();
        first.insert_domain_object(ObjectType::Py(PyObjectType::Class), "bytearray", "a.rst");
        let mut second = ProjectIndex::default();
        second.insert_domain_object(ObjectType::Py(PyObjectType::Class), "bytearray", "b.rst");
        second.insert_domain_object(ObjectType::Py(PyObjectType::Function), "bytearray", "b.rst");

        // When
        first.merge(second);

        // Then
        assert_eq!(lookup_domain_object(&first, "py:class:bytearray"), None);
        assert_eq!(
            lookup_domain_object(&first, "py:function:bytearray"),
            Some(&"b.rst".to_string())
        );
        assert_eq!(
            first.ambiguous_definitions.domain_object(
                &ObjectName::new("bytearray"),
                ObjectType::Py(PyObjectType::Class)
            ),
            Some(&BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]))
        );
    }
    #[test]
    fn test_merge_drops_the_module_entry_of_a_contested_module() {
        // Given
        let module = |doc: &str| {
            let mut index = ProjectIndex::default();
            index.insert_domain_object(ObjectType::Py(PyObjectType::Module), "os", doc);
            index.modules.insert(
                ObjectName::new("os"),
                crate::ModuleEntry {
                    doc_path: doc.to_string(),
                    synopsis: None,
                    platform: None,
                    deprecated: false,
                },
            );
            index
        };
        let mut first = module("a.rst");

        // When
        first.merge(module("b.rst"));

        // Then
        assert!(first.modules.is_empty());
    }
    #[test]
    fn test_target_anchor_is_the_name_for_an_ordinary_label() {
        // Given
        let index = ProjectIndex::default();
        let name = TargetName::new("Install");

        // When / Then
        assert_eq!(index.target_anchor(&name), "install");
    }

    #[test]
    fn test_target_anchor_prefers_a_recorded_anchor() {
        // Given — an entity, whose anchor is not its name
        let mut index = ProjectIndex::default();
        let name = TargetName::new("REQ_001");
        index
            .target_anchors
            .insert(name.clone(), "entity-REQ_001".to_string());

        // When / Then
        assert_eq!(index.target_anchor(&name), "entity-REQ_001");
    }

    #[test]
    fn test_merge_carries_target_anchors() {
        // Given
        let mut stale = ProjectIndex::default();
        let mut fresh = ProjectIndex::default();
        fresh
            .target_anchors
            .insert(TargetName::new("REQ_001"), "entity-REQ_001".to_string());

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(
            stale.target_anchor(&TargetName::new("req_001")),
            "entity-REQ_001"
        );
    }

    #[test]
    fn test_insert_domain_object_keys_by_the_written_spelling() {
        // Given
        let mut index = ProjectIndex::default();

        // When
        index.insert_domain_object(
            ObjectType::Py(rinx_ast::PyObjectType::Class),
            "pkg.Greeter",
            "api.rst",
        );

        // Then
        assert!(
            index
                .domain_objects
                .contains_key(&ObjectName::new("pkg.Greeter"))
        );
        assert!(
            !index
                .domain_objects
                .contains_key(&ObjectName::new("pkg.greeter"))
        );
    }

    #[test]
    fn test_insert_domain_object_keeps_names_differing_only_in_case_apart() {
        // Given — CPython's `c-api/allocation.rst` and `c-api/memory.rst`
        let mut index = ProjectIndex::default();

        // When
        index.insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "PyObject_MALLOC",
            "c-api/allocation.rst",
        );
        index.insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "PyObject_Malloc",
            "c-api/memory.rst",
        );

        // Then
        assert_eq!(
            lookup_domain_object(&index, "c:macro:PyObject_MALLOC"),
            Some(&"c-api/allocation.rst".to_string())
        );
        assert_eq!(
            lookup_domain_object(&index, "c:function:PyObject_Malloc"),
            Some(&"c-api/memory.rst".to_string())
        );
        assert_eq!(
            lookup_domain_object(&index, "c:function:PyObject_MALLOC"),
            None
        );
    }

    #[test]
    fn test_merge_does_not_contest_options_differing_only_in_case() {
        // Given — `python -X` and `python -x`, written in two documents
        let option = ObjectType::Std(rinx_ast::StdObjectType::Cmdoption);
        let mut index = ProjectIndex::default();
        index.insert_domain_object(option, "-X", "a.rst");
        let mut other = ProjectIndex::default();
        other.insert_domain_object(option, "-x", "b.rst");

        // When
        index.merge(other);

        // Then
        assert!(index.ambiguous_definitions.is_empty());
        assert_eq!(index.domain_objects.len(), 2);
    }

    #[test]
    fn test_merge_of_names_differing_in_case_does_not_depend_on_order() {
        // Given
        let document = |object_type, name, doc_path| {
            let mut index = ProjectIndex::default();
            index.insert_domain_object(object_type, name, doc_path);
            index
        };
        let first = || document(ObjectType::C(CObjectType::Macro), "PyObject_FREE", "a.rst");
        let second = || {
            document(
                ObjectType::C(CObjectType::Function),
                "PyObject_Free",
                "b.rst",
            )
        };

        // When
        let mut forward = first();
        forward.merge(second());
        let mut backward = second();
        backward.merge(first());

        // Then
        assert_eq!(forward, backward);
    }

    #[test]
    fn test_merge_combines_domain_objects_from_two_documents() {
        // Given
        let mut idx1 = ProjectIndex::default();
        idx1.insert_domain_object(ObjectType::Py(PyObjectType::Function), "foo", "a.rst");

        let mut idx2 = ProjectIndex::default();
        idx2.insert_domain_object(ObjectType::C(CObjectType::Function), "bar", "b.rst");

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(idx1.domain_objects.len(), 2);
        assert!(lookup_domain_object(&idx1, "py:function:foo").is_some());
        assert!(lookup_domain_object(&idx1, "c:function:bar").is_some());
    }

    #[test]
    fn test_merge_combines_domain_objects_with_different_object_types_for_same_name() {
        // Given — mirrors CPython's `xmlrpc.client.rst`: one document defines
        // `Fault` via `.. class::`, another (hypothetically) documents it via
        // `.. exception::` — merge must keep both coexisting under the same
        // qualified name rather than one clobbering the other.
        let mut idx1 = ProjectIndex::default();
        idx1.insert_domain_object(ObjectType::Py(PyObjectType::Class), "Fault", "a.rst");

        let mut idx2 = ProjectIndex::default();
        idx2.insert_domain_object(ObjectType::Py(PyObjectType::Exception), "Fault", "b.rst");

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(idx1.domain_objects.len(), 1);
        assert_eq!(
            lookup_domain_object(&idx1, "py:class:Fault"),
            Some(&"a.rst".to_string())
        );
        assert_eq!(
            lookup_domain_object(&idx1, "py:exception:Fault"),
            Some(&"b.rst".to_string())
        );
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
        assert_eq!(idx1.ambiguous_definitions, AmbiguousDefinitions::default());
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
        assert_eq!(idx1.ambiguous_definitions, AmbiguousDefinitions::default());
        assert_eq!(idx1.genindex_redirects.len(), 2);
    }

    #[test]
    fn test_merge_keeps_two_terms_differing_only_in_case() {
        // Given
        let mut idx1 = ProjectIndex::default();
        idx1.glossary_terms.insert(
            TermName::new("Environment"),
            TermLocation::new("a.rst", "term-Environment"),
        );
        let mut idx2 = ProjectIndex::default();
        idx2.glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("b.rst", "term-environment"),
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(idx1.glossary_terms.len(), 2);
        assert!(idx1.ambiguous_definitions.is_empty());
    }
    #[test]
    fn test_project_index_round_trips_through_json() {
        // Given — a populated index exercising every field
        let mut index = ProjectIndex::default();
        index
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
        index.glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );
        index.insert_domain_object(ObjectType::Py(PyObjectType::Function), "greet", "api.rst");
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
        let json = r#"{"targets": {}, "document_titles": {}}"#;

        // When
        let index: ProjectIndex = serde_json::from_str(json).unwrap();

        // Then — missing fields default to empty rather than failing to parse
        assert!(index.toctrees.is_empty());
        assert!(index.root_documents.is_empty());
        assert!(index.page_order.is_empty());
        assert!(index.glossary_terms.is_empty());
        assert!(index.domain_objects.is_empty());
        assert!(index.genindex_entries.is_empty());
        assert!(index.sectnum.is_empty());
        assert!(index.entity_updates.is_empty());
        assert!(index.entity_update_history.is_empty());
    }

    fn requirement_record() -> EntityRecord {
        EntityRecord {
            relation_spans: BTreeMap::new(),
            type_name: "req".to_string(),
            doc_path: "specs/boot.rst".to_string(),
            title: None,
            attributes: BTreeMap::from([(
                "status".to_string(),
                AttributeValue::String("open".to_string()),
            )]),
            outgoing: BTreeMap::from([(
                "links".to_string(),
                vec![EntityId::new("SPEC_001").unwrap()],
            )]),
            uml: BTreeMap::new(),
        }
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
}
