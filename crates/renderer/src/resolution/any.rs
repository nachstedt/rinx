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
//!   [`OptionResolver::in_step`];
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
//! All kinds are searched in one step of [`super::search`] before the next, so
//! what the own namespace has wins over whatever another one has. Only the own one
//! has documents and the pages that the build writes.
//!
//! Another site's inventory is searched only when nothing local answers, for
//! the types that need no prefix, and the first listing wins — intersphinx
//! reports no ambiguity for `:any:`.

use std::borrow::Cow;
use std::collections::BTreeSet;

use rinx_ast::{
    Domain, InventorySelector, ObjectName, ObjectType, SourceFormat, StdObjectType, TargetName,
    TargetSearchOrder, TermName, domain_object_anchor,
};
use rinx_index::{
    EquationLocation, LABEL_TYPE, Label, NameLookup, NamesView, SearchStep, SpecialPage, TERM_TYPE,
    TermLocation, TermLookup, relative_doc_href,
};
use rinx_scope::Scope;

use super::option::OptionName;
use super::search::{
    Found, FullName, LABEL_ROLE, Lookup, search, unless_in_another_namespace, way_by_role,
};
use super::{
    DomainObjectResolver, ExternalHit, InventoryEntryTypes, OptionResolution, OptionResolver,
    resolve_document, resolve_external, resolve_external_link, unresolved_kind,
};
use crate::BrokenLinkKind;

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
    Option { name: OptionName, doc_path: &'a str },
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

    /// The document that defines it, if one does.
    fn doc_path(&self) -> Option<&'a str> {
        match self {
            Self::Label(label) => Some(label.doc_path()),
            Self::Term { location, .. } => Some(&location.doc_path),
            Self::Equation { location, .. } => Some(&location.doc_path),
            Self::Option { doc_path, .. }
            | Self::Document { doc_path }
            | Self::DomainObject { doc_path, .. } => Some(doc_path),
            Self::SpecialPage { .. } => None,
        }
    }

    /// What `name` is, described as `object_type` by the document at `doc_path`.
    pub(super) fn of_object(object_type: ObjectType, name: &ObjectName, doc_path: &'a str) -> Self {
        if object_type == ObjectType::Std(StdObjectType::Cmdoption) {
            let name = OptionName::of_listed(name.as_str());
            return Self::Option { name, doc_path };
        }
        Self::DomainObject {
            object_type,
            qualified_name: name.as_str().to_string(),
            doc_path,
        }
    }

    /// What an inventory calls it: nothing but a document or a page that the
    /// build writes has a name that is not here.
    pub(crate) fn listed_name(&self) -> String {
        match self {
            Self::Label(label) => label.name().as_str().to_string(),
            Self::Term { name, .. } => name.as_str().to_string(),
            Self::Option { name, .. } => name.qualified(),
            Self::Equation { label, .. } => label.as_str().to_string(),
            Self::DomainObject { qualified_name, .. } => qualified_name.clone(),
            Self::Document { doc_path } => SourceFormat::docname(doc_path).to_string(),
            Self::SpecialPage { page } => page.title.to_string(),
        }
    }

    /// Where it is: two hits of one address are one thing.
    pub(super) fn address(&self) -> String {
        let anchor = match self {
            Self::Label(label) => label.anchor().to_string(),
            Self::Term { location, .. } => location.anchor.clone(),
            Self::Equation { location, .. } => location.anchor.clone(),
            Self::Option { name, .. } => {
                let object_type = ObjectType::Std(StdObjectType::Cmdoption);
                domain_object_anchor(object_type, &name.qualified())
            }
            Self::DomainObject {
                object_type,
                qualified_name,
                ..
            } => domain_object_anchor(*object_type, qualified_name),
            Self::Document { .. } | Self::SpecialPage { .. } => String::new(),
        };
        let page = relative_doc_href(self.doc_path().unwrap_or_default(), "");
        format!("{page}#{anchor}")
    }

    /// What names it within its namespace, `target` being how it was named.
    pub(super) fn full_name(&self, target: &str) -> FullName {
        match self {
            Self::Label(_) | Self::SpecialPage { .. } => {
                FullName::new(LABEL_TYPE, LABEL_ROLE, target)
            }
            // The target may be written in a case several terms match.
            Self::Term { name, .. } => FullName::new(TERM_TYPE, "std:term", name.as_str()),
            Self::Option { name, .. } => name.in_full(),
            Self::Document { .. } => FullName::new(super::DOC_ENTRY_TYPE, "std:doc", target),
            // By its `:name:` an inventory lists it, as the label it is.
            Self::Equation { location, .. } => FullName {
                entry_type: location.is_labelled_by_name.then(|| LABEL_TYPE.to_string()),
                ..FullName::of_equation(target)
            },
            Self::DomainObject {
                object_type,
                qualified_name,
                ..
            } => FullName::of_object(*object_type, qualified_name),
        }
    }

    /// The role that names this hit and nothing else, written out with
    /// `target`, by which a reference that sees `names` found it — what an
    /// ambiguous reference's diagnostic suggests instead.
    /// Spelled domain-qualified, as Sphinx's own "more than one target"
    /// warning spells it, and as the `format` the reference is written in
    /// writes a role.
    pub(crate) fn disambiguating_role(
        &self,
        target: &str,
        names: NamesView<'_>,
        format: SourceFormat,
    ) -> String {
        let full_name = self.full_name(target);
        let namespace = self.doc_path().map(|it| names.index().namespace_of(it));
        let elsewhere = namespace.filter(|it| !names.is_of(it));
        let role = elsewhere.and_then(|it| full_name.role_into(it.name(), format));
        role.unwrap_or_else(|| match self {
            // As it was written, which its program may be left out of.
            Self::Option { .. } => format.role(&full_name.role, target),
            _ => format.role(&full_name.role, &full_name.written),
        })
    }
}

/// The outcome of resolving one `:any:` reference, before duplicates are
/// merged — that needs the hrefs, which are the renderer's to build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AnyResolution<'a> {
    Local {
        /// Every hit of the step that has any, in search order; never empty.
        hits: Vec<AnyHit<'a>>,
        /// The prefix of the target that led to their namespace.
        prefix: Option<&'a str>,
    },
    /// Nothing local, but something of that name is defined by several
    /// documents; carries every claimant.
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
}

/// Where a reference is written, which decides what it finds.
#[derive(Clone, Copy)]
pub(crate) struct WrittenAt<'s> {
    pub scope: &'s Scope,
    pub program: Option<&'s str>,
    pub doc_path: &'s str,
}

impl<'a> AnyResolver<'_, 'a> {
    /// Resolves `target`, written `at` a place, in the namespaces and inventories
    /// that `selector` allows.
    pub(crate) fn resolve(
        &self,
        at: WrittenAt<'_>,
        target: &str,
        selector: &InventorySelector,
    ) -> AnyResolution<'a> {
        self.search(at, target, selector, || {
            let index = self.names.index();
            resolve_external(index, &InventoryEntryTypes::Every, target, selector)
        })
    }

    /// Resolves `name` for a plain Markdown link of the document at `doc_path`,
    /// as an `:any:` but for the types it finds in an inventory. It has no scope:
    /// MyST-Parser gives it none, whatever object it is written in.
    pub(crate) fn resolve_link(&self, doc_path: &str, name: &str) -> AnyResolution<'a> {
        let scope = Scope::default();
        self.search(
            WrittenAt::without_scope(&scope, doc_path),
            name,
            &InventorySelector::Any,
            || resolve_external_link(self.names.index(), name),
        )
    }

    fn search(
        &self,
        at: WrittenAt<'_>,
        target: &str,
        selector: &InventorySelector,
        in_inventories: impl FnOnce() -> Option<ExternalHit<'a>>,
    ) -> AnyResolution<'a> {
        let found = search(
            self.names,
            target,
            selector,
            |lookup| self.in_step(at, lookup),
            in_inventories,
        );
        match found {
            Found::InSite(found) => found,
            Found::External(hit) => AnyResolution::External(hit),
            Found::Nothing => AnyResolution::NotFound,
        }
    }

    /// What an `:any:` to `target`, written `at` a place in `format`, is reported
    /// as that leads nowhere, `missed` being what there is to say about it alone.
    pub(crate) fn unresolved_kind(
        &self,
        at: WrittenAt<'_>,
        target: &str,
        selector: &InventorySelector,
        missed: BrokenLinkKind,
        format: SourceFormat,
    ) -> BrokenLinkKind {
        unless_in_another_namespace(
            self.names,
            selector,
            missed,
            |step| self.full_names(step, at, target),
            |prefix, found| way_by_role("any", target, format, prefix, found),
        )
        .unwrap_or_else(|missed| {
            let every = InventoryEntryTypes::Every;
            unresolved_kind(self.names.index(), &every, target, selector, missed)
        })
    }

    /// The names of all that `target` finds in `step`.
    fn full_names(&self, step: SearchStep<'a>, at: WrittenAt<'_>, target: &str) -> Vec<FullName> {
        match self.in_step(at, Lookup::as_written(step, target)) {
            Some(AnyResolution::Local { hits, .. }) => {
                hits.iter().map(|hit| hit.full_name(target)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// As [`Self::full_names`], of what a plain Markdown link to `target` finds.
    pub(crate) fn full_names_of_link(
        &self,
        step: SearchStep<'a>,
        doc_path: &str,
        target: &str,
    ) -> Vec<FullName> {
        let scope = Scope::default();
        self.full_names(step, WrittenAt::without_scope(&scope, doc_path), target)
    }

    /// What one step has for a name, if anything: it, or that it is contested.
    fn in_step(&self, at: WrittenAt<'_>, lookup: Lookup<'a, '_>) -> Option<AnyResolution<'a>> {
        let mut found = Collected::default();
        self.collect(at, lookup, &mut found);
        let Collected { hits, claimants } = found;
        if !hits.is_empty() {
            let prefix = lookup.prefix;
            return Some(AnyResolution::Local { hits, prefix });
        }
        let claimants = claimants.into_iter().map(Cow::into_owned);
        let claimants: Vec<String> = claimants.collect();
        (!claimants.is_empty()).then_some(AnyResolution::Contested(claimants))
    }

    /// Collects all that one step has, in the module documentation's order.
    fn collect(&self, at: WrittenAt<'_>, lookup: Lookup<'a, '_>, found: &mut Collected<'a>) {
        let Lookup { step, name, prefix } = lookup;
        let label_name = TargetName::new(name);
        let special_page = self.names.special_page(&label_name);
        let equation = step.equation(&label_name);
        if let Some(page) = special_page.filter(|_| step.is_own()) {
            // One label table in Sphinx, so a document's label shadows the
            // predefined one rather than competing with it.
            found.hits.push(AnyHit::SpecialPage { page });
        } else {
            let label = step.label(&label_name);
            // The `:name:` of an equation is found as the equation below.
            let is_found_below = matches!(
                (&label, &equation),
                (NameLookup::Defined(label), NameLookup::Defined(_)) if label.equation().is_some()
            );
            if !is_found_below {
                found.add(label, AnyHit::of_label);
            }
        }
        let program = at.program.filter(|_| prefix.is_none());
        match OptionResolver::in_step(lookup, program) {
            Some(OptionResolution::Resolved { name, doc_path, .. }) => {
                found.hits.push(AnyHit::Option { name, doc_path });
            }
            Some(OptionResolution::Contested { documents }) => {
                found
                    .claimants
                    .extend(documents.into_iter().map(Cow::Owned));
            }
            _ => {}
        }
        found.add_terms(step.find_term(name));
        if step.is_own()
            && let Some(doc_path) = resolve_document(self.names.index(), at.doc_path, name)
        {
            found.hits.push(AnyHit::Document { doc_path });
        }
        self.collect_objects(at.scope, Domain::C, lookup, found);
        found.add(equation, |location| AnyHit::Equation {
            label: label_name,
            location,
        });
        self.collect_objects(at.scope, Domain::Py, lookup, found);
    }

    /// Collects the objects of `domain` the name is one of: every object under the
    /// first scope tier naming any, else — for `py` alone, whose fuzzy search
    /// Sphinx's `:any:` uses — every object whose name ends in the target.
    fn collect_objects(
        &self,
        scope: &Scope,
        domain: Domain,
        lookup: Lookup<'a, '_>,
        found: &mut Collected<'a>,
    ) {
        let step = lookup.step;
        let name = lookup.name.strip_suffix("()").unwrap_or(lookup.name);
        let order = TargetSearchOrder::MostQualifiedFirst;
        let hits = found.hits.len();
        for candidate in DomainObjectResolver::candidates(step, scope, domain, name, order) {
            found.add_objects(step, domain, &ObjectName::new(&candidate));
            if found.hits.len() > hits {
                return;
            }
        }
        if domain == Domain::Py && step.is_in_scope() {
            for name in self.domains.names_ending_in(name) {
                found.add_objects(step, domain, name);
            }
        }
    }
}

impl<'s> WrittenAt<'s> {
    /// The place of a link in `doc_path`, `scope` being none.
    const fn without_scope(scope: &'s Scope, doc_path: &'s str) -> Self {
        Self {
            scope,
            program: None,
            doc_path,
        }
    }
}

/// What the families have for one name in one step.
#[derive(Default)]
struct Collected<'a> {
    hits: Vec<AnyHit<'a>>,
    /// The documents that define it together with others.
    claimants: BTreeSet<Cow<'a, str>>,
}

impl<'a> Collected<'a> {
    /// Adds what `lookup` found, `hit` being how it is presented.
    fn add<T>(&mut self, lookup: NameLookup<'a, T>, hit: impl FnOnce(T) -> AnyHit<'a>) {
        match lookup {
            NameLookup::Defined(definition) => self.hits.push(hit(definition)),
            NameLookup::Contested(documents) => {
                self.claimants
                    .extend(documents.into_iter().map(Cow::Borrowed));
            }
            NameLookup::Missing => {}
        }
    }

    /// Adds every object of `domain` that is called `name`, of whatever type — a
    /// name can carry several.
    fn add_objects(&mut self, step: SearchStep<'a>, domain: Domain, name: &ObjectName) {
        for (object_type, lookup) in step.objects_named(name) {
            if object_type.domain() != domain {
                continue;
            }
            self.add(lookup, |(object_type, doc_path)| {
                AnyHit::of_object(object_type, name, doc_path)
            });
        }
    }

    /// Adds the glossary term that was found, or every one that differs from the
    /// name only in case when none is spelled so — none if one of those is itself
    /// contested.
    fn add_terms(&mut self, lookup: TermLookup<'a>) {
        match lookup {
            TermLookup::Defined { name, location } => {
                self.hits.push(AnyHit::Term { name, location });
            }
            TermLookup::Contested(documents) => {
                self.claimants
                    .extend(documents.into_iter().map(Cow::Borrowed));
            }
            TermLookup::SeveralCases(cases) => {
                let mut hits = Vec::new();
                let mut documents = BTreeSet::new();
                let mut is_contested = false;
                for (name, lookup) in cases {
                    match lookup {
                        NameLookup::Defined(location) => {
                            documents.insert(location.doc_path.as_str());
                            hits.push(AnyHit::Term { name, location });
                        }
                        NameLookup::Contested(claimants) => {
                            is_contested = true;
                            documents.extend(claimants);
                        }
                        NameLookup::Missing => {}
                    }
                }
                if is_contested {
                    self.claimants
                        .extend(documents.into_iter().map(Cow::Borrowed));
                } else {
                    self.hits.extend(hits);
                }
            }
            TermLookup::Missing => {}
        }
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
        AnyResolver {
            names,
            domains: &domains,
        }
        .resolve(
            WrittenAt::without_scope(scope, "index.rst"),
            target,
            selector,
        )
    }

    /// What is found without a prefix.
    fn local(hits: Vec<AnyHit<'_>>) -> AnyResolution<'_> {
        AnyResolution::Local { hits, prefix: None }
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
                AnyResolution::Local { hits, .. } => match hits.as_slice() {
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
            local(vec![AnyHit::Label(own_label(&index, "install"))])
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
            local(vec![AnyHit::SpecialPage {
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
            local(vec![AnyHit::Label(own_label(&index, "genindex"))])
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
            local(vec![AnyHit::Term {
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
            local(vec![AnyHit::Option {
                name: OptionName::new(Some("prog"), "--verbose"),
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
            local(vec![AnyHit::Document {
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
        let AnyResolution::Local { hits, .. } = resolution else {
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
        let AnyResolution::Local { hits, .. } = resolve(&index, "euler") else {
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
        let AnyResolution::Local { hits, .. } = resolve(&index, "euler") else {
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
            local(vec![AnyHit::DomainObject {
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
        let AnyResolution::Local { hits, .. } = resolution else {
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
        let AnyResolution::Local { hits, .. } = resolution else {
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
        let AnyResolution::Local { hits, .. } = resolution else {
            panic!("expected local hits, got {resolution:?}");
        };
        let roles: Vec<String> = hits
            .iter()
            .map(|hit| hit.disambiguating_role("shared", seen(&index), SourceFormat::Rst))
            .collect();
        assert_eq!(
            roles,
            vec![":std:ref:`shared`", ":c:func:`shared`", ":py:func:`shared`"]
        );
        let in_markdown =
            hits[1].disambiguating_role("shared", seen(&index), SourceFormat::Markdown);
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
