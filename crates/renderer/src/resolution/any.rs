//! Resolving an `:any:` cross-reference: searching every kind of target the
//! project index holds for one name.
//!
//! # Search order
//!
//! Sphinx's `ReferencesResolver.resolve_anyref`: the `std` domain first —
//! a label, an option, a glossary term, a document — then every other domain
//! in alphabetical order, which here is `c`, `math` (an `:eq:` label) and
//! `py`. Every kind is searched and *all* hits are collected, because the role
//! resolves only when exactly one thing answers to the name; the order is the
//! order the candidates of an ambiguous reference are listed in.
//!
//! Each kind is searched the way its own role searches it, so `:any:` finds
//! what the dedicated role would have found:
//!
//! - a label as `:ref:` does, including one that sits above no heading — where
//!   Sphinx's `:any:` finds nothing, since its `:ref:` needs a title to show;
//!   the `:name:` of an equation is that equation alone, where Sphinx reports
//!   two targets for a reference with a title;
//! - an option with the ambient `.. program::`, through
//!   [`OptionResolver::resolve_local`];
//! - a glossary term as written, else in any case, as `:term:` does — Sphinx 9's
//!   `:any:` misses every term, keying its lookup differently from how it
//!   stores them;
//! - a document by its name relative to the referencing one, or from the
//!   source root with a leading `/`;
//! - a domain object through the scope tiers of Sphinx's `find_obj` in its
//!   "fuzzy" mode: the first tier naming any object of the domain wins, and
//!   only if none does is a `py` name matched as a dotted suffix. A trailing
//!   `()` is dropped for this lookup alone, as Sphinx does; no object type is
//!   checked, since the role asks for none.
//!
//! A label of another namespace is found only when nothing of the own one
//! answers, if labels are listed in `unprefixed_types` or by its prefix
//! ([`super::label`]). Everything else is shared by the whole site (#1058).
//!
//! Another site's inventory is searched only when nothing local answers, for
//! the types that need no prefix, and the first listing wins — intersphinx
//! reports no ambiguity for `:any:`.

use std::collections::BTreeSet;

use rinx_ast::{
    Domain, InventorySelector, ObjectName, ObjectType, SourceFormat, TargetName, TargetSearchOrder,
    TermName,
};
use rinx_index::{
    EquationLocation, Label, LabelLookup, NamesView, SpecialPage, TermLocation, TermLookup,
};
use rinx_scope::Scope;

use super::{
    DomainObjectResolver, ExternalHit, InventoryEntryTypes, OptionResolution, OptionResolver,
    label_behind_prefix, resolve_document, resolve_external, resolve_external_link,
};

/// One thing of this site an `:any:` target names, with what its link needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AnyHit<'a> {
    /// A `.. _label:` (or any other `:ref:` target, an entity's included).
    Label(Label<'a>),
    /// A glossary term, by its name in its glossary.
    Term {
        name: &'a TermName,
        location: &'a TermLocation,
    },
    /// A `.. option::`, under the program-qualified name it matched.
    Option {
        qualified_name: String,
        doc_path: &'a str,
    },
    /// A whole document, by its path.
    Document { doc_path: &'a str },
    /// A labeled, numbered equation.
    Equation {
        label: TargetName,
        location: &'a EquationLocation,
    },
    /// A page the build writes that no document is, by its predefined label
    /// (`genindex`, `py-modindex`) — see [`NamesView::special_page`].
    SpecialPage { page: SpecialPage },
    /// A `py` or `c` domain object.
    DomainObject {
        object_type: ObjectType,
        qualified_name: String,
        doc_path: &'a str,
    },
}

impl<'a> AnyHit<'a> {
    /// What `label` is: the `:name:` of an equation is its label too, one thing,
    /// which is shown by its number.
    pub(crate) fn of_label(label: Label<'a>) -> Self {
        match label.equation() {
            Some(location) => Self::Equation {
                label: label.name().clone(),
                location,
            },
            None => Self::Label(label),
        }
    }

    /// The role that names this hit and nothing else, written out with
    /// `target` — what an ambiguous reference's diagnostic suggests instead.
    /// Spelled domain-qualified, as Sphinx's own "more than one target"
    /// warning spells it, and as the `format` the reference is written in
    /// writes a role.
    pub(crate) fn disambiguating_role(&self, target: &str, format: SourceFormat) -> String {
        match self {
            Self::Label(_) | Self::SpecialPage { .. } => format.role("std:ref", target),
            // The target may be written in a case several terms match.
            Self::Term { name, .. } => format.role("std:term", name.as_str()),
            Self::Option { .. } => format.role("std:option", target),
            Self::Document { .. } => format.role("std:doc", target),
            Self::Equation { .. } => format.role("math:eq", target),
            Self::DomainObject {
                object_type,
                qualified_name,
                ..
            } => {
                let role = format!(
                    "{}:{}",
                    object_type.domain().as_str(),
                    object_type.role_name()
                );
                format.role(&role, qualified_name)
            }
        }
    }
}

/// The outcome of resolving one `:any:` reference, before duplicates are
/// merged — that needs the hrefs, which are the renderer's to build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AnyResolution<'a> {
    /// Every local hit, in search order; never empty.
    Local(Vec<AnyHit<'a>>),
    /// Nothing local, but a label, glossary term or equation of that name is
    /// one several documents define; carries every claimant.
    Contested(Vec<String>),
    /// Nothing local, but another site's inventory lists the target.
    External(ExternalHit<'a>),
    NotFound,
}

/// Resolves `:any:` references against one [`NamesView`], reusing the
/// per-page resolvers the dedicated roles search through.
pub(crate) struct AnyResolver<'r, 'a> {
    pub names: NamesView<'a>,
    pub domains: &'r DomainObjectResolver<'a>,
    pub options: &'r OptionResolver<'a>,
}

impl<'a> AnyResolution<'a> {
    /// What `lookup` found, if anything.
    fn of_label(lookup: LabelLookup<'a>) -> Option<Self> {
        match lookup {
            LabelLookup::Defined(label) => Some(Self::Local(vec![AnyHit::of_label(label)])),
            LabelLookup::Contested(documents) => Some(Self::Contested(
                documents.into_iter().map(str::to_string).collect(),
            )),
            LabelLookup::Missing => None,
        }
    }
}

impl<'a> AnyResolver<'_, 'a> {
    /// Resolves `target`, written inside `scope` under `ambient_program`,
    /// against this site unless `selector` is an `:external:` one, then
    /// against the other sites' inventories.
    pub(crate) fn resolve(
        &self,
        scope: &Scope,
        ambient_program: Option<&str>,
        doc_path: &str,
        target: &str,
        selector: &InventorySelector,
    ) -> AnyResolution<'a> {
        let name = TargetName::new(target);
        let local = match selector {
            InventorySelector::Any => self.resolve_local(scope, ambient_program, doc_path, target),
            InventorySelector::ExternalOnly => {
                AnyResolution::of_label(self.names.find_label_elsewhere(&name))
            }
            InventorySelector::Named(prefix) => {
                (self.names.find_label_in(prefix.as_str(), &name)).and_then(AnyResolution::of_label)
            }
        };
        local.unwrap_or_else(|| {
            let index = self.names.index();
            let hit = resolve_external(index, &InventoryEntryTypes::Every, target, selector);
            self.or_behind_prefix(hit, target, selector)
        })
    }

    /// `hit`, or without one what `target` leads to by its prefix.
    fn or_behind_prefix(
        &self,
        hit: Option<ExternalHit<'a>>,
        target: &str,
        selector: &InventorySelector,
    ) -> AnyResolution<'a> {
        let hit = hit.map(AnyResolution::External);
        hit.or_else(|| AnyResolution::of_label(label_behind_prefix(self.names, target, selector)))
            .unwrap_or(AnyResolution::NotFound)
    }

    /// Resolves `name` for a plain Markdown link of the document at `doc_path`,
    /// as an `:any:` but for the types it finds in an inventory. It has no scope:
    /// MyST-Parser gives it none, whatever object it is written in.
    pub(crate) fn resolve_link(&self, doc_path: &str, name: &str) -> AnyResolution<'a> {
        self.resolve_local(&Scope::default(), None, doc_path, name)
            .unwrap_or_else(|| {
                let hit = resolve_external_link(self.names.index(), name);
                self.or_behind_prefix(hit, name, &InventorySelector::Any)
            })
    }

    /// What this site has for `target` without a prefix, if anything: it, or that
    /// it is contested. The label of another namespace is the last it finds.
    fn resolve_local(
        &self,
        scope: &Scope,
        ambient_program: Option<&str>,
        doc_path: &str,
        target: &str,
    ) -> Option<AnyResolution<'a>> {
        let hits = self.local_hits(scope, ambient_program, doc_path, target);
        if !hits.is_empty() {
            return Some(AnyResolution::Local(hits));
        }
        let claimants = self.contested_claimants(target);
        if !claimants.is_empty() {
            return Some(AnyResolution::Contested(claimants.into_iter().collect()));
        }
        AnyResolution::of_label(self.names.find_label(&TargetName::new(target)))
    }

    /// Every document claiming a contested label, glossary term or equation
    /// named `target` — the families `:any:` searches by name alone.
    fn contested_claimants(&self, target: &str) -> BTreeSet<String> {
        let name = TargetName::new(target);
        let terms: Vec<&String> = match self.names.find_term(target) {
            TermLookup::Contested(claimants) => claimants.keys().collect(),
            TermLookup::SeveralCases(names) => names
                .into_iter()
                .flat_map(|name| {
                    let defined = self.names.term(name);
                    let claimants = self.names.contested_term(name);
                    defined
                        .map(|(_, location)| &location.doc_path)
                        .into_iter()
                        .chain(
                            claimants
                                .into_iter()
                                .flat_map(std::collections::BTreeMap::keys),
                        )
                })
                .collect(),
            TermLookup::Defined { .. } | TermLookup::Missing => Vec::new(),
        };
        let labels = match self.names.find_label(&name) {
            LabelLookup::Contested(documents) => documents,
            LabelLookup::Defined(_) | LabelLookup::Missing => BTreeSet::new(),
        };
        let equations = self.names.contested_equation(&name).into_iter().flatten();
        let others = equations.chain(terms).map(String::as_str);
        labels
            .into_iter()
            .chain(others)
            .map(str::to_string)
            .collect()
    }

    /// Every hit of this site, in the module documentation's order.
    fn local_hits(
        &self,
        scope: &Scope,
        ambient_program: Option<&str>,
        doc_path: &str,
        target: &str,
    ) -> Vec<AnyHit<'a>> {
        let name = TargetName::new(target);
        let mut hits = Vec::new();
        let own = self.names.own_label(&name);
        if let (Some(own), LabelLookup::Defined(_)) = (own, self.names.find_label(&name)) {
            // The `:name:` of an equation is found as the equation below.
            if own.equation().is_none() {
                hits.push(AnyHit::Label(own));
            }
        } else if let Some(page) = self.names.special_page(&name) {
            // One label table in Sphinx, so a document's label shadows the
            // predefined one rather than competing with it.
            hits.push(AnyHit::SpecialPage { page });
        }
        if let Some(OptionResolution::Resolved {
            qualified_name,
            doc_path: option_doc,
        }) = self.options.resolve_local(ambient_program, target)
        {
            hits.push(AnyHit::Option {
                qualified_name,
                doc_path: option_doc,
            });
        }
        hits.extend(self.term_hits(target));
        if let Some(document) = resolve_document(self.names.index(), doc_path, target) {
            hits.push(AnyHit::Document { doc_path: document });
        }
        hits.extend(self.domain_object_hits(scope, Domain::C, target));
        if let Some(location) = self.names.equation(&name) {
            hits.push(AnyHit::Equation {
                label: name,
                location,
            });
        }
        hits.extend(self.domain_object_hits(scope, Domain::Py, target));
        hits
    }

    /// The glossary term `target` names, or every one that differs from it
    /// only in case when none is spelled so — none if one of those is itself
    /// contested, which [`Self::contested_claimants`] then reports.
    fn term_hits(&self, target: &str) -> Vec<AnyHit<'a>> {
        match self.names.find_term(target) {
            TermLookup::Defined { name, location } => vec![AnyHit::Term { name, location }],
            TermLookup::SeveralCases(names) => names
                .into_iter()
                .map(|name| {
                    let (name, location) = self.names.term(name)?;
                    Some(AnyHit::Term { name, location })
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default(),
            TermLookup::Contested(_) | TermLookup::Missing => Vec::new(),
        }
    }

    /// The objects of `domain` the target names: every object under the
    /// first scope tier naming any, else — for `py` alone, whose fuzzy search
    /// Sphinx's `:any:` uses — every object whose name ends in the target.
    fn domain_object_hits(&self, scope: &Scope, domain: Domain, target: &str) -> Vec<AnyHit<'a>> {
        let name = target.strip_suffix("()").unwrap_or(target);
        let exact = scope
            .reference_candidates(domain, name, TargetSearchOrder::MostQualifiedFirst)
            .into_iter()
            .map(|candidate| self.objects_named(domain, &candidate))
            .find(|hits| !hits.is_empty());
        match exact {
            Some(hits) => hits,
            None if domain == Domain::Py => self
                .domains
                .names_ending_in(name)
                .into_iter()
                .flat_map(|indexed_name| self.objects_named(domain, indexed_name.as_str()))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Every object of `domain` indexed under exactly `qualified_name`, of
    /// whatever type — a name can carry several.
    fn objects_named(&self, domain: Domain, qualified_name: &str) -> Vec<AnyHit<'a>> {
        self.names
            .objects_named(&ObjectName::new(qualified_name))
            .filter(|(object_type, _)| object_type.domain() == domain)
            .map(|(object_type, object_doc)| AnyHit::DomainObject {
                object_type,
                qualified_name: qualified_name.to_string(),
                doc_path: object_doc,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{labels_in, names_mut, own_label, seen};
    use rinx_ast::{CObjectType, PyObjectType, StdObjectType};
    use rinx_index::ProjectIndex;
    use rinx_inventory::InventoryName;

    fn py(object_type: PyObjectType) -> ObjectType {
        ObjectType::Py(object_type)
    }

    fn resolve_in<'a>(index: &'a ProjectIndex, scope: &Scope, target: &str) -> AnyResolution<'a> {
        resolve_with(index, scope, target, &InventorySelector::Any)
    }

    fn resolve_with<'a>(
        index: &'a ProjectIndex,
        scope: &Scope,
        target: &str,
        selector: &InventorySelector,
    ) -> AnyResolution<'a> {
        let names = index.names_seen_in("index.rst");
        let domains = DomainObjectResolver::new(names);
        let options = OptionResolver::new(names);
        AnyResolver {
            names,
            domains: &domains,
            options: &options,
        }
        .resolve(scope, None, "index.rst", target, selector)
    }

    fn resolve<'a>(index: &'a ProjectIndex, target: &str) -> AnyResolution<'a> {
        resolve_in(index, &Scope::default(), target)
    }

    #[test]
    fn test_resolve_finds_a_label_of_another_namespace_as_a_ref_does() {
        // Given
        let labels = [
            ("a", "index.rst", "both"),
            ("b", "b.rst", "both"),
            ("b", "b.rst", "only-b"),
        ];
        let any = InventorySelector::Any;
        let external = InventorySelector::ExternalOnly;
        let named = |name| InventorySelector::Named(InventoryName::new(name).unwrap());

        // When / Then
        for (listed, target, selector, expected) in [
            (&[][..], "both", &any, "index.rst"),
            (&[], "b:both", &any, "b.rst"),
            (&[], "only-b", &any, "nothing"),
            (&[], "both", &external, "b.rst"),
            (&[], "b:both", &external, "b.rst"),
            (&[], "both", &named("b"), "b.rst"),
            (&["std:label"], "only-b", &any, "b.rst"),
            (&["std:label"], "both", &any, "b.rst, index.rst"),
        ] {
            let index = labels_in(listed, &labels);
            let found = match resolve_with(&index, &Scope::default(), target, selector) {
                AnyResolution::Local(hits) => match hits.as_slice() {
                    [AnyHit::Label(label)] => label.doc_path().to_string(),
                    _ => panic!("more than a label: {hits:?}"),
                },
                AnyResolution::Contested(documents) => documents.join(", "),
                AnyResolution::External(_) | AnyResolution::NotFound => "nothing".to_string(),
            };
            assert_eq!(found, expected, "{target} {selector:?} {listed:?}");
        }
    }

    #[test]
    fn test_resolve_finds_a_label_case_insensitively() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "guide.rst".to_string());

        // When
        let resolution = resolve(&index, "INSTALL");

        // Then
        assert_eq!(
            resolution,
            AnyResolution::Local(vec![AnyHit::Label(own_label(&index, "install"))])
        );
    }

    #[test]
    fn test_resolve_finds_the_general_index_by_its_builtin_label() {
        // Given
        let index = ProjectIndex::default();

        // When
        let resolution = resolve(&index, "genindex");

        // Then
        assert_eq!(
            resolution,
            AnyResolution::Local(vec![AnyHit::SpecialPage {
                page: seen(&index)
                    .special_page(&TargetName::new("genindex"))
                    .expect("always written"),
            }])
        );
    }

    #[test]
    fn test_resolve_prefers_a_documents_label_over_a_special_page() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("genindex"), "guide.rst".to_string());

        // When
        let resolution = resolve(&index, "genindex");

        // Then — one hit, not an ambiguity
        assert_eq!(
            resolution,
            AnyResolution::Local(vec![AnyHit::Label(own_label(&index, "genindex"))])
        );
    }

    #[test]
    fn test_resolve_finds_a_glossary_term() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("Widget"),
            TermLocation::new("glossary.rst", "term-Widget"),
        );

        // When / Then
        assert_eq!(
            resolve(&index, "widget"),
            AnyResolution::Local(vec![AnyHit::Term {
                name: &TermName::new("Widget"),
                location: &TermLocation::new("glossary.rst", "term-Widget"),
            }])
        );
    }

    #[test]
    fn test_resolve_refuses_terms_differing_in_case_of_which_one_is_contested() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .glossary_terms
            .insert(TermName::new("GIL"), TermLocation::new("a.rst", "term-GIL"));
        names_mut(&mut index)
            .ambiguous_definitions
            .glossary_terms
            .insert(
                TermName::new("Gil"),
                ["b.rst", "c.rst"]
                    .map(|document| (document.to_string(), "term-Gil".to_string()))
                    .into(),
            );

        // When / Then
        assert_eq!(
            resolve(&index, "gil"),
            AnyResolution::Contested(["a.rst", "b.rst", "c.rst"].map(str::to_string).into())
        );
    }

    #[test]
    fn test_resolve_finds_an_option_under_its_embedded_program() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            "prog.--verbose",
            "cli.rst",
        );

        // When / Then — the option is never found again as a domain object
        assert_eq!(
            resolve(&index, "prog --verbose"),
            AnyResolution::Local(vec![AnyHit::Option {
                qualified_name: "prog.--verbose".to_string(),
                doc_path: "cli.rst",
            }])
        );
    }

    #[test]
    fn test_resolve_finds_a_document_relative_to_the_referencing_one() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("guide.rst".to_string(), "The guide".to_string());

        // When / Then
        assert_eq!(
            resolve(&index, "guide"),
            AnyResolution::Local(vec![AnyHit::Document {
                doc_path: "guide.rst"
            }])
        );
    }

    #[test]
    fn test_resolve_finds_an_equation() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).equations.insert(
            TargetName::new("euler"),
            EquationLocation::new("math.rst", 1, "equation-euler"),
        );

        // When
        let resolution = resolve(&index, "euler");

        // Then
        let AnyResolution::Local(hits) = resolution else {
            panic!("expected a local hit, got {resolution:?}");
        };
        assert!(matches!(&hits[..], [AnyHit::Equation { .. }]));
    }

    #[test]
    fn test_resolve_finds_a_named_equation_as_one_thing() {
        // Given — an equation whose `:name:` is a label and an equation's
        let name = TargetName::new("euler");
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(name.clone(), "math.rst".to_string());
        let mut location = EquationLocation::new("math.rst", 1, "equation-euler");
        location.is_labelled_by_name = true;
        names_mut(&mut index)
            .equations
            .insert(name.clone(), location);

        // When / Then
        let AnyResolution::Local(hits) = resolve(&index, "euler") else {
            panic!("expected a local hit");
        };
        assert!(matches!(&hits[..], [AnyHit::Equation { .. }]), "{hits:?}");

        // Given — a label of its own that has the name of the equation's
        names_mut(&mut index)
            .equations
            .get_mut(&name)
            .unwrap()
            .is_labelled_by_name = false;

        // When / Then
        let AnyResolution::Local(hits) = resolve(&index, "euler") else {
            panic!("expected local hits");
        };
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn test_resolve_finds_a_python_object_through_the_module_scope() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Function),
            "pkg.run",
            "api.rst",
        );
        let mut scope = Scope::default();
        scope.python.set_module("pkg");

        // When / Then — with the call parens an author may write
        assert_eq!(
            resolve_in(&index, &scope, "run()"),
            AnyResolution::Local(vec![AnyHit::DomainObject {
                object_type: py(PyObjectType::Function),
                qualified_name: "pkg.run".to_string(),
                doc_path: "api.rst",
            }])
        );
    }

    #[test]
    fn test_resolve_prefers_an_exact_python_name_over_suffix_matches() {
        // Given — `close` both as a module function and as two methods
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Function),
            "pkg.close",
            "api.rst",
        );
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Method),
            "pkg.Box.close",
            "api.rst",
        );
        let mut scope = Scope::default();
        scope.python.set_module("pkg");

        // When
        let resolution = resolve_in(&index, &scope, "close");

        // Then
        let AnyResolution::Local(hits) = resolution else {
            panic!("expected a local hit, got {resolution:?}");
        };
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn test_resolve_collects_every_python_suffix_match() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Method),
            "a.Box.close",
            "a.rst",
        );
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Method),
            "b.Other.close",
            "b.rst",
        );

        // When
        let resolution = resolve(&index, "close");

        // Then
        let AnyResolution::Local(hits) = resolution else {
            panic!("expected local hits, got {resolution:?}");
        };
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn test_resolve_does_not_suffix_match_a_c_name() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Member),
            "Box.size",
            "c.rst",
        );

        // When / Then
        assert_eq!(resolve(&index, "size"), AnyResolution::NotFound);
    }

    #[test]
    fn test_resolve_lists_every_kind_a_shared_name_has_in_search_order() {
        // Given — Sphinx's own example of an ambiguous `:any:`: a label, a C
        // function and a Python function all called `shared`
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("shared"), "other.rst".to_string());
        names_mut(&mut index).insert_domain_object(
            py(PyObjectType::Function),
            "shared",
            "other.rst",
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "shared",
            "other.rst",
        );

        // When
        let resolution = resolve(&index, "shared");

        // Then
        let AnyResolution::Local(hits) = resolution else {
            panic!("expected local hits, got {resolution:?}");
        };
        let roles: Vec<String> = hits
            .iter()
            .map(|hit| hit.disambiguating_role("shared", SourceFormat::Rst))
            .collect();
        assert_eq!(
            roles,
            vec![":std:ref:`shared`", ":c:func:`shared`", ":py:func:`shared`"]
        );
        let in_markdown = hits[1].disambiguating_role("shared", SourceFormat::Markdown);
        assert_eq!(in_markdown, "{c:func}`shared`");
    }

    #[test]
    fn test_resolve_falls_back_to_another_sites_inventory() {
        // Given — nothing here is called `dict`, but Python's inventory is
        let index = crate::test_support::index_linking_into_python();

        // When
        let resolution = resolve(&index, "dict");

        // Then
        let AnyResolution::External(hit) = resolution else {
            panic!("expected an external hit, got {resolution:?}");
        };
        assert_eq!(hit.target.name, "dict");
    }

    #[test]
    fn test_resolve_finds_only_the_listed_types_without_a_prefix() {
        // Given
        let mut index = crate::test_support::index_linking_into_python();
        index.unprefixed_types = crate::test_support::unprefixed_types(&["py", "std:doc"]);
        let found = |target: &str| matches!(resolve(&index, target), AnyResolution::External(_));

        // When / Then — listing `std:doc` lets `:any:` find a page
        assert!(found("dict") && found("tutorial/index"));
        assert!(!found("bytecode") && !found("-O"));
        assert!(found("python:bytecode") && found("python:-O"));
    }

    #[test]
    fn test_resolve_searches_no_local_target_for_an_external_selector() {
        // Given — a local label `dict`, and Python's inventory
        let mut index = crate::test_support::index_linking_into_python();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("dict"), "local.rst".to_string());

        // When
        let resolution = resolve_with(
            &index,
            &Scope::default(),
            "dict",
            &InventorySelector::ExternalOnly,
        );

        // Then
        assert!(matches!(resolution, AnyResolution::External(_)));
    }

    #[test]
    fn test_resolve_reports_an_unknown_target_as_not_found() {
        // Given / When / Then
        assert_eq!(
            resolve(&ProjectIndex::default(), "nothing"),
            AnyResolution::NotFound
        );
    }
}
