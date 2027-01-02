use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Namespace, ObjectName, ObjectType, PyObjectType, TargetName, TermName};
use serde::{Deserialize, Serialize};

use crate::ambiguous_definitions::{AmbiguousDefinitions, merge_claims};
use crate::{AliasedTarget, EquationLocation, ModuleEntry, NumrefTarget, TermLocation};

/// The names of a whole site, by the namespace of the document that defines
/// them, which is written once however many names it has.
///
/// Opaque, so that it is read either as a reference does
/// ([`crate::ProjectIndex::names_seen_from`]) or as a listing of the whole site
/// does ([`crate::ProjectIndex::names_by_namespace`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NamesByNamespace(pub(crate) BTreeMap<Namespace, DefinedNames>);

/// The names that the documents of one namespace define.
///
/// [`crate::ProjectIndex`] has one for each namespace. A reference looks a name
/// up in [`crate::NamesView`] instead, which knows what it may find.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefinedNames {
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
    /// Read through [`crate::Label::title`], which knows an entity's title from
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
    /// definition a reference to it reaches ([`crate::Label::definition`]).
    /// Per-document data, so it merges.
    #[serde(default)]
    pub target_aliases: BTreeMap<TargetName, AliasedTarget>,
    /// What each label a `:numref:` may name points at. Per-document data,
    /// merged like `targets`.
    #[serde(default)]
    pub numref_targets: BTreeMap<TargetName, NumrefTarget>,
    /// Where each glossary term is defined, by its name as its glossary
    /// spells it: Sphinx's inventory, general index and first lookup keep the
    /// case. A `:term:` may be written in another, so look one up through
    /// [`crate::NamesView::find_term`].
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
    /// Maps a `.. math::` label to the document defining it and the equation
    /// number it was given, so an `:eq:` in any document can render that
    /// number as its link text. See [`EquationLocation`] for the numbering
    /// rules.
    #[serde(default)]
    pub equations: BTreeMap<TargetName, EquationLocation>,
    /// The definitions two or more documents claim, which the families above
    /// therefore leave out — see [`AmbiguousDefinitions`].
    #[serde(default, skip_serializing_if = "AmbiguousDefinitions::is_empty")]
    pub ambiguous_definitions: AmbiguousDefinitions,
}

impl DefinedNames {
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

    /// The fragment a link to the target `name` uses
    /// ([`crate::Label::anchor`]).
    #[must_use]
    pub fn target_anchor<'a>(&'a self, name: &'a TargetName) -> &'a str {
        self.target_anchors
            .get(name)
            .map_or(name.as_str(), String::as_str)
    }

    /// Takes the labels, with all that is known of them, and leaves the rest.
    pub(crate) fn take_labels(&mut self) -> Self {
        let contested = std::mem::take(&mut self.ambiguous_definitions.targets);
        Self {
            targets: std::mem::take(&mut self.targets),
            target_titles: std::mem::take(&mut self.target_titles),
            target_anchors: std::mem::take(&mut self.target_anchors),
            target_aliases: std::mem::take(&mut self.target_aliases),
            numref_targets: std::mem::take(&mut self.numref_targets),
            ambiguous_definitions: AmbiguousDefinitions {
                targets: contested,
                ..AmbiguousDefinitions::default()
            },
            ..Self::default()
        }
    }

    /// Merges the names that more documents of the namespace define.
    ///
    /// Every family is merged by [`merge_claims`]'s rule: a name one document
    /// defines is defined, a name several documents claim is moved to
    /// [`Self::ambiguous_definitions`] and defined by none — so the result is
    /// the same whichever order the documents arrive in. Data attached to a
    /// label (its title, anchor and `:numref:` subject) leaves with it.
    pub(crate) fn merge(&mut self, other: Self) {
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
                .domain_object(name, ObjectType::Py(PyObjectType::Module))
                .is_none()
        });
        self.ambiguous_definitions = contested;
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
    use crate::ProjectIndex;
    use crate::test_support::{index_with_alias, names_mut, names_of};
    use rinx_ast::{CObjectType, Domain};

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
        names_of(index)
            .domain_objects
            .get(&ObjectName::new(name))?
            .get(&object_type)
    }

    #[test]
    fn test_lookup_domain_object_finds_inserted_entry() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "greet",
            "api.rst",
        );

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
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Class),
            "Fault",
            "xmlrpc.rst",
        );

        // When / Then
        assert_eq!(lookup_domain_object(&index, "py:function:Fault"), None);
    }

    #[test]
    fn test_merge_carries_target_titles_from_the_other_index() {
        // Given — a fresh analysis whose heading title changed
        let mut stale = ProjectIndex::default();
        names_mut(&mut stale)
            .target_titles
            .insert(TargetName::new("intro"), "Old title".to_string());
        let mut fresh = ProjectIndex::default();
        names_mut(&mut fresh)
            .target_titles
            .insert(TargetName::new("intro"), "New title".to_string());

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(
            names_of(&stale)
                .target_titles
                .get(&TargetName::new("intro")),
            Some(&"New title".to_string())
        );
    }

    #[test]
    fn test_merge_carries_aliases_and_drops_a_contested_one() {
        // Given
        let mut merged = ProjectIndex::default();

        // When / Then
        merged.merge(index_with_alias("guide.rst"));
        assert_eq!(names_of(&merged).target_aliases.len(), 1);
        merged.merge(index_with_alias("other.rst"));
        assert!(names_of(&merged).target_aliases.is_empty());
        assert_eq!(
            names_of(&merged).ambiguous_definitions.targets[&TargetName::new("docs")].len(),
            2
        );
    }

    #[test]
    fn test_merge_carries_modules_from_the_other_index() {
        // Given — a fresh analysis that changed one module's synopsis
        let mut stale = ProjectIndex::default();
        names_mut(&mut stale)
            .modules
            .insert(ObjectName::new("abc"), ModuleEntry::new("library/abc.rst"));
        names_mut(&mut stale).modules.insert(
            ObjectName::new("zlib"),
            ModuleEntry::new("library/zlib.rst"),
        );
        let mut fresh = ProjectIndex::default();
        names_mut(&mut fresh).modules.insert(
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
            names_of(&stale).modules[&ObjectName::new("abc")]
                .synopsis
                .as_deref(),
            Some("Abstract base classes.")
        );
        assert!(
            names_of(&stale)
                .modules
                .contains_key(&ObjectName::new("zlib"))
        );
    }

    #[test]
    fn test_merge_combines_glossary_terms_from_two_documents() {
        // Given
        let mut idx1 = ProjectIndex::default();
        names_mut(&mut idx1).glossary_terms.insert(
            TermName::new("foo"),
            TermLocation::new("glossary_a.rst", "term-foo"),
        );

        let mut idx2 = ProjectIndex::default();
        names_mut(&mut idx2).glossary_terms.insert(
            TermName::new("bar"),
            TermLocation::new("glossary_b.rst", "term-bar"),
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(
            names_of(&idx1).ambiguous_definitions,
            AmbiguousDefinitions::default()
        );
        assert_eq!(names_of(&idx1).glossary_terms.len(), 2);
        assert!(
            names_of(&idx1)
                .glossary_terms
                .contains_key(&TermName::new("foo"))
        );
        assert!(
            names_of(&idx1)
                .glossary_terms
                .contains_key(&TermName::new("bar"))
        );
    }

    #[test]
    fn test_merge_contests_a_glossary_term_two_documents_define() {
        // Given
        let mut idx1 = ProjectIndex::default();
        names_mut(&mut idx1).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("glossary.rst", "term-environment"),
        );
        let mut idx2 = ProjectIndex::default();
        names_mut(&mut idx2).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("other.rst", "id1"),
        );

        // When
        idx1.merge(idx2);

        // Then — neither definition wins, and each keeps its anchor.
        assert!(names_of(&idx1).glossary_terms.is_empty());
        assert_eq!(
            names_of(&idx1).ambiguous_definitions.glossary_terms[&TermName::new("environment")],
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
        names_mut(&mut first)
            .targets
            .insert(TargetName::new("setup"), "a.rst".to_string());
        names_mut(&mut first)
            .target_titles
            .insert(TargetName::new("setup"), "Setup".to_string());
        names_mut(&mut first)
            .target_anchors
            .insert(TargetName::new("setup"), "setup".to_string());
        let mut second = ProjectIndex::default();
        names_mut(&mut second)
            .targets
            .insert(TargetName::new("setup"), "b.rst".to_string());

        // When
        first.merge(second);

        // Then
        assert!(names_of(&first).targets.is_empty());
        assert!(names_of(&first).target_titles.is_empty());
        assert!(names_of(&first).target_anchors.is_empty());
        assert!(
            names_of(&first)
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
        names_mut(&mut first).insert_domain_object(
            ObjectType::Py(PyObjectType::Class),
            "bytearray",
            "a.rst",
        );
        let mut second = ProjectIndex::default();
        names_mut(&mut second).insert_domain_object(
            ObjectType::Py(PyObjectType::Class),
            "bytearray",
            "b.rst",
        );
        names_mut(&mut second).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "bytearray",
            "b.rst",
        );

        // When
        first.merge(second);

        // Then
        assert_eq!(lookup_domain_object(&first, "py:class:bytearray"), None);
        assert_eq!(
            lookup_domain_object(&first, "py:function:bytearray"),
            Some(&"b.rst".to_string())
        );
        assert_eq!(
            names_of(&first).ambiguous_definitions.domain_object(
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
            names_mut(&mut index).insert_domain_object(
                ObjectType::Py(PyObjectType::Module),
                "os",
                doc,
            );
            names_mut(&mut index).modules.insert(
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
        assert!(names_of(&first).modules.is_empty());
    }

    #[test]
    fn test_merge_carries_target_anchors() {
        // Given
        let mut stale = ProjectIndex::default();
        let mut fresh = ProjectIndex::default();
        names_mut(&mut fresh)
            .target_anchors
            .insert(TargetName::new("REQ_001"), "entity-REQ_001".to_string());

        // When
        stale.merge(fresh);

        // Then
        assert_eq!(
            names_of(&stale).target_anchor(&TargetName::new("req_001")),
            "entity-REQ_001"
        );
    }

    #[test]
    fn test_insert_domain_object_keys_by_the_written_spelling() {
        // Given
        let mut index = ProjectIndex::default();

        // When
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(rinx_ast::PyObjectType::Class),
            "pkg.Greeter",
            "api.rst",
        );

        // Then
        assert!(
            names_of(&index)
                .domain_objects
                .contains_key(&ObjectName::new("pkg.Greeter"))
        );
        assert!(
            !names_of(&index)
                .domain_objects
                .contains_key(&ObjectName::new("pkg.greeter"))
        );
    }

    #[test]
    fn test_insert_domain_object_keeps_names_differing_only_in_case_apart() {
        // Given — CPython's `c-api/allocation.rst` and `c-api/memory.rst`
        let mut index = ProjectIndex::default();

        // When
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "PyObject_MALLOC",
            "c-api/allocation.rst",
        );
        names_mut(&mut index).insert_domain_object(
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
        names_mut(&mut index).insert_domain_object(option, "-X", "a.rst");
        let mut other = ProjectIndex::default();
        names_mut(&mut other).insert_domain_object(option, "-x", "b.rst");

        // When
        index.merge(other);

        // Then
        assert!(names_of(&index).ambiguous_definitions.is_empty());
        assert_eq!(names_of(&index).domain_objects.len(), 2);
    }

    #[test]
    fn test_merge_of_names_differing_in_case_does_not_depend_on_order() {
        // Given
        let document = |object_type, name, doc_path| {
            let mut index = ProjectIndex::default();
            names_mut(&mut index).insert_domain_object(object_type, name, doc_path);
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
        names_mut(&mut idx1).insert_domain_object(
            ObjectType::Py(PyObjectType::Function),
            "foo",
            "a.rst",
        );

        let mut idx2 = ProjectIndex::default();
        names_mut(&mut idx2).insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "bar",
            "b.rst",
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(names_of(&idx1).domain_objects.len(), 2);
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
        names_mut(&mut idx1).insert_domain_object(
            ObjectType::Py(PyObjectType::Class),
            "Fault",
            "a.rst",
        );

        let mut idx2 = ProjectIndex::default();
        names_mut(&mut idx2).insert_domain_object(
            ObjectType::Py(PyObjectType::Exception),
            "Fault",
            "b.rst",
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(names_of(&idx1).domain_objects.len(), 1);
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
    fn test_merge_keeps_two_terms_differing_only_in_case() {
        // Given
        let mut idx1 = ProjectIndex::default();
        names_mut(&mut idx1).glossary_terms.insert(
            TermName::new("Environment"),
            TermLocation::new("a.rst", "term-Environment"),
        );
        let mut idx2 = ProjectIndex::default();
        names_mut(&mut idx2).glossary_terms.insert(
            TermName::new("environment"),
            TermLocation::new("b.rst", "term-environment"),
        );

        // When
        idx1.merge(idx2);

        // Then
        assert_eq!(names_of(&idx1).glossary_terms.len(), 2);
        assert!(names_of(&idx1).ambiguous_definitions.is_empty());
    }
}
