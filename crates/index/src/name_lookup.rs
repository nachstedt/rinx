//! The steps in which a reference searches the namespaces of a site: the same
//! for labels, glossary terms, domain objects, options and equations.
//!
//! What is asked of one step is answered for all of its namespaces together, so
//! a search that tries several names, such as the enclosing scopes of an object
//! and then its suffix, tries them all in one step before the next.

use std::collections::BTreeSet;

use rinx_ast::{InventorySelector, Namespace, ObjectName, ObjectType, TargetName};

use crate::{DefinedNames, EquationLocation, LABEL_TYPE, Label, NamesView};

/// What a name finds in the namespaces that one step searches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameLookup<'a, T> {
    Defined(T),
    /// It is defined more than once, by these documents.
    Contested(BTreeSet<&'a str>),
    Missing,
}

impl<'a, T> NameLookup<'a, T> {
    /// What a namespace has that either defines a name once or has `claimants`
    /// for it.
    pub(crate) fn new<'c>(
        defined: Option<T>,
        claimants: Option<impl IntoIterator<Item = &'c String>>,
    ) -> Self
    where
        'c: 'a,
    {
        match (defined, claimants) {
            (Some(defined), _) => Self::Defined(defined),
            (None, Some(claimants)) => {
                Self::Contested(claimants.into_iter().map(String::as_str).collect())
            }
            (None, None) => Self::Missing,
        }
    }

    /// What all of `lookups` find together, which does not depend on their order.
    /// `doc_path_of` says which document has a definition.
    pub(crate) fn together(
        lookups: impl Iterator<Item = Self>,
        doc_path_of: impl Fn(&T) -> &'a str,
    ) -> Self {
        let mut defined = Vec::new();
        let mut contested = BTreeSet::new();
        for lookup in lookups {
            match lookup {
                Self::Defined(definition) => defined.push(definition),
                Self::Contested(documents) => contested.extend(documents),
                Self::Missing => {}
            }
        }
        if contested.is_empty() && defined.len() < 2 {
            return defined.pop().map_or(Self::Missing, Self::Defined);
        }
        contested.extend(defined.iter().map(doc_path_of));
        Self::Contested(contested)
    }

    /// The definition, if there is exactly one.
    #[must_use]
    pub fn defined(self) -> Option<T> {
        match self {
            Self::Defined(definition) => Some(definition),
            Self::Contested(_) | Self::Missing => None,
        }
    }

    /// Whether nothing has the name.
    #[must_use]
    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// This with `change` made to the definition.
    pub(crate) fn map<U>(self, change: impl FnOnce(T) -> U) -> NameLookup<'a, U> {
        match self {
            Self::Defined(definition) => NameLookup::Defined(change(definition)),
            Self::Contested(documents) => NameLookup::Contested(documents),
            Self::Missing => NameLookup::Missing,
        }
    }
}

/// One step of a search: some namespaces of the site that are searched together.
#[derive(Debug, Clone, Copy)]
pub struct SearchStep<'a> {
    names: NamesView<'a>,
    reach: Reach<'a>,
    is_in_scope: bool,
}

/// Which namespaces a step searches, and for what.
#[derive(Debug, Clone, Copy)]
enum Reach<'a> {
    /// That of the reference, for everything. What it has of a listed type is
    /// contested by the same name elsewhere.
    Own,
    /// The others, for the types that `unprefixed_types` lists.
    Listed,
    /// The others, for everything.
    Others,
    /// One alone, for everything.
    Only(&'a DefinedNames),
}

/// What follows the prefix of a target, and where it is searched.
#[derive(Debug, Clone, Copy)]
pub struct BehindPrefix<'a, 't> {
    /// The name of the namespace.
    pub prefix: &'a str,
    pub step: SearchStep<'a>,
    pub name: &'t str,
}

impl<'a> NamesView<'a> {
    const fn step(self, reach: Reach<'a>, is_in_scope: bool) -> SearchStep<'a> {
        SearchStep {
            names: self,
            reach,
            is_in_scope,
        }
    }

    /// The step that searches this namespace.
    #[must_use]
    pub const fn own_step(self) -> SearchStep<'a> {
        self.step(Reach::Own, true)
    }

    /// The steps that search the site for a name as it is written, before any
    /// inventory: first this namespace completely, then the listed types of the
    /// others. `:external:` searches all others, whatever is listed, and
    /// `:external+name:` the namespace `name` alone.
    pub fn steps(self, selector: &InventorySelector) -> impl Iterator<Item = SearchStep<'a>> {
        let (first, second) = match selector {
            InventorySelector::Any => {
                let has_others = self.others().next().is_some();
                let listed = has_others.then(|| self.step(Reach::Listed, true));
                (Some(self.own_step()), listed)
            }
            InventorySelector::ExternalOnly => (Some(self.step(Reach::Others, false)), None),
            InventorySelector::Named(name) => {
                let names = self.index.names_called(name.as_str());
                (names.map(|it| self.step(Reach::Only(it), false)), None)
            }
        };
        first.into_iter().chain(second)
    }

    /// What `target` means if it starts with the name of a namespace, which is
    /// the last that a reference looks for. `:external:` leads no prefix back into
    /// this namespace, and `:external+name:` has one already.
    #[must_use]
    pub fn behind_prefix<'t>(
        self,
        target: &'t str,
        selector: &InventorySelector,
    ) -> Option<BehindPrefix<'a, 't>> {
        let (prefix, name) = target.split_once(':')?;
        let is_allowed = match selector {
            InventorySelector::Any => true,
            InventorySelector::ExternalOnly => !self.is_called(prefix),
            InventorySelector::Named(_) => false,
        };
        let (namespace, names) = self.index.namespace_called(prefix).filter(|_| is_allowed)?;
        Some(BehindPrefix {
            prefix: namespace.name()?,
            step: self.step(Reach::Only(names), false),
            name,
        })
    }

    /// A step for each other namespace, to say what a reference would find there.
    pub fn steps_elsewhere(self) -> impl Iterator<Item = (&'a Namespace, SearchStep<'a>)> {
        let others = self.others();
        others.map(move |(namespace, names)| (namespace, self.step(Reach::Only(names), true)))
    }

    /// The step that finds what a reference would if every type were listed.
    #[must_use]
    pub const fn step_if_all_were_listed(self) -> SearchStep<'a> {
        self.step(Reach::Others, true)
    }
}

impl<'a> SearchStep<'a> {
    /// Whether the scope that a reference is written in, such as the current
    /// module, counts here. It does where a name needs no prefix. Elsewhere a name
    /// is written in full, as for an inventory.
    #[must_use]
    pub const fn is_in_scope(self) -> bool {
        self.is_in_scope
    }

    /// Whether this searches the namespace of the reference.
    #[must_use]
    pub const fn is_own(self) -> bool {
        matches!(self.reach, Reach::Own)
    }

    /// What the namespaces of this step have together, `of_one` being what one has.
    /// Whether the type is listed is asked only where that matters.
    pub(crate) fn find<T>(
        self,
        is_listed: impl Fn() -> bool,
        of_one: impl Fn(&'a DefinedNames) -> NameLookup<'a, T>,
        doc_path_of: impl Fn(&T) -> &'a str,
    ) -> NameLookup<'a, T> {
        let others = || self.names.others().map(|(_, names)| of_one(names));
        match self.reach {
            Reach::Own => {
                let own = of_one(self.names.own);
                if own.is_missing() || self.names.others().next().is_none() || !is_listed() {
                    return own;
                }
                NameLookup::together(std::iter::once(own).chain(others()), doc_path_of)
            }
            Reach::Listed if !is_listed() => NameLookup::Missing,
            Reach::Listed | Reach::Others => NameLookup::together(others(), doc_path_of),
            Reach::Only(names) => of_one(names),
        }
    }

    /// The names of each namespace that this searches.
    pub(crate) fn searched(self) -> impl Iterator<Item = &'a DefinedNames> {
        let (one, others) = match self.reach {
            Reach::Own => (Some(self.names.own), None),
            Reach::Only(names) => (Some(names), None),
            Reach::Listed | Reach::Others => (None, Some(self.names.others())),
        };
        let others = others.into_iter().flatten().map(|(_, names)| names);
        one.into_iter().chain(others)
    }

    /// Whether the type `entry_type`, as an inventory spells it, is listed.
    pub(crate) fn lists(self, entry_type: &str) -> bool {
        self.names.index.unprefixed_types.allows(entry_type)
    }

    /// The label `name`.
    #[must_use]
    pub fn label(self, name: &TargetName) -> NameLookup<'a, Label<'a>> {
        let index = self.names.index;
        self.find(
            || self.lists(LABEL_TYPE),
            |names| {
                let claimants = names.ambiguous_definitions.targets.get(name);
                NameLookup::new(Label::defined_in(index, names, name), claimants)
            },
            |label| label.doc_path(),
        )
    }

    /// The equation labelled `name`. No type of equations can be listed, as no
    /// inventory has any.
    #[must_use]
    pub fn equation(self, name: &TargetName) -> NameLookup<'a, &'a EquationLocation> {
        self.find(
            || false,
            |names| {
                let claimants = names.ambiguous_definitions.equations.get(name);
                NameLookup::new(names.equations.get(name), claimants)
            },
            |location| &location.doc_path,
        )
    }

    /// `name` described as `object_type`, with the document that does.
    fn object_of_type(
        self,
        name: &ObjectName,
        object_type: ObjectType,
    ) -> NameLookup<'a, (ObjectType, &'a str)> {
        self.find(
            || self.lists(&object_type.domain_qualified_str()),
            |names| {
                let described = names.domain_objects.get(name);
                let described = described.and_then(|types| types.get(&object_type));
                let claimants = names.ambiguous_definitions.domain_object(name, object_type);
                NameLookup::new(described.map(String::as_str), claimants)
            },
            |doc_path| doc_path,
        )
        .map(|doc_path| (object_type, doc_path))
    }

    /// What `name` is described as, of the types in `accepted` the first that is
    /// described once, with the document that does. If none is, it may be
    /// contested as one of them.
    #[must_use]
    pub fn object(
        self,
        name: &ObjectName,
        accepted: &[ObjectType],
    ) -> NameLookup<'a, (ObjectType, &'a str)> {
        let mut contested = NameLookup::Missing;
        // Most names that a search tries are none.
        if !self.has_object(name) {
            return contested;
        }
        for object_type in accepted {
            match self.object_of_type(name, *object_type) {
                NameLookup::Contested(documents) if contested.is_missing() => {
                    contested = NameLookup::Contested(documents);
                }
                NameLookup::Missing | NameLookup::Contested(_) => {}
                defined @ NameLookup::Defined(_) => return defined,
            }
        }
        contested
    }

    /// Whether a document describes `name` in one of the namespaces that this
    /// searches, contested or not, and whatever its type.
    fn has_object(self, name: &ObjectName) -> bool {
        self.searched().any(|names| {
            names.domain_objects.contains_key(name)
                || names
                    .ambiguous_definitions
                    .domain_objects
                    .contains_key(name)
        })
    }

    /// What `name` is described as, by each type it has here.
    pub fn objects_named(
        self,
        name: &ObjectName,
    ) -> impl Iterator<Item = (ObjectType, NameLookup<'a, (ObjectType, &'a str)>)> + use<'a> {
        let mut types = BTreeSet::new();
        for names in self.searched() {
            let described = names.domain_objects.get(name).into_iter().flatten();
            types.extend(described.map(|(object_type, _)| *object_type));
            let contested = names.ambiguous_definitions.domain_objects.get(name);
            let contested = contested.into_iter().flatten();
            types.extend(contested.map(|(object_type, _)| *object_type));
        }
        let name = name.clone();
        let found = types
            .into_iter()
            .map(move |it| (it, self.object_of_type(&name, it)));
        found.filter(|(_, lookup)| !lookup.is_missing())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProjectIndex;
    use crate::test_support::{Define, Defined, led, names_in, names_mut, namespace, seen};
    use rinx_ast::{InventoryName, PyObjectType};
    use std::collections::BTreeMap;

    const CLASS: ObjectType = ObjectType::Py(PyObjectType::Class);
    const FUNCTION: ObjectType = ObjectType::Py(PyObjectType::Function);

    /// What `defined`, the name of a definition, finds in `step`.
    fn found(step: SearchStep<'_>, defined: Defined) -> String {
        match defined {
            Defined::Label(name) => led(&step.label(&TargetName::new(name)), |it| it.doc_path()),
            Defined::Equation(name) => {
                led(&step.equation(&TargetName::new(name)), |it| &it.doc_path)
            }
            Defined::Class(name) => led(&step.object(&ObjectName::new(name), &[CLASS]), |it| it.1),
            Defined::Function(name) => {
                led(&step.object(&ObjectName::new(name), &[FUNCTION]), |it| it.1)
            }
            Defined::Term(_) => unreachable!("term_lookup has the tests of terms"),
        }
    }

    /// What the first step finds that finds anything, from the namespace `from`.
    fn first_found(
        index: &ProjectIndex,
        from: &str,
        selector: &InventorySelector,
        defined: Defined,
    ) -> String {
        let from = namespace(from);
        let steps = index.names_seen_from(&from).steps(selector);
        let mut found = steps.map(|step| found(step, defined));
        found.find(|found| !found.is_empty()).unwrap_or_default()
    }

    /// The names of ADR 039's table: `one` is in `a` alone, `both` in `a` and `b`,
    /// and `twice` twice in `b`.
    fn table(define: Define, listed: &[&str]) -> ProjectIndex {
        names_in(
            &[
                ("a", "a", define("one")),
                ("a", "a", define("both")),
                ("b", "b", define("both")),
                ("b", "b", define("twice")),
                ("b", "b2", define("twice")),
                ("c", "c", define("c")),
            ],
            listed,
        )
    }

    #[test]
    fn test_a_name_is_contested_where_a_reference_without_a_prefix_can_reach_it_twice() {
        // Given — per name, what is found from `a`, `b` and `c`, and with a prefix
        // in `a` and `b`
        let cases = [
            (false, "one", ["a", "", "", "a", ""]),
            (false, "both", ["a", "b", "", "a", "b"]),
            (false, "twice", ["", "!b b2", "", "", "!b b2"]),
            (true, "one", ["a", "a", "a", "a", ""]),
            (true, "both", ["!a b", "!a b", "!a b", "a", "b"]),
            (true, "twice", ["!b b2", "!b b2", "!b b2", "", "!b b2"]),
        ];
        let families: [(Define, &[&str]); 3] = [
            (Defined::Label, &["std:label"]),
            (Defined::Class, &["py:class"]),
            (Defined::Function, &["py"]),
        ];

        for (define, listed) in families {
            for (is_listed, name, expected) in cases {
                // When
                let index = table(define, if is_listed { listed } else { &[] });
                let any = InventorySelector::Any;
                let bare =
                    ["a", "b", "c"].map(|from| first_found(&index, from, &any, define(name)));
                let prefixed = ["a", "b"].map(|prefix| {
                    let from = namespace("c");
                    let target = format!("{prefix}:{name}");
                    let behind = index.names_seen_from(&from).behind_prefix(&target, &any);
                    let behind = behind.unwrap();
                    assert_eq!((behind.prefix, behind.name), (prefix, name));
                    assert!(!behind.step.is_in_scope());
                    found(behind.step, define(name))
                });

                // Then
                let found: Vec<&str> = bare.iter().chain(&prefixed).map(String::as_str).collect();
                assert_eq!(found, expected, "{:?}, listed: {is_listed}", define(name));
            }
        }
    }

    #[test]
    fn test_an_equation_of_another_namespace_is_never_found_without_its_prefix() {
        // Given
        let index = table(Defined::Equation, &["std", "py"]);
        let any = InventorySelector::Any;

        // When / Then
        for (from, name, expected) in [
            ("a", "both", "a"),
            ("c", "both", ""),
            ("a", "twice", ""),
            ("b", "twice", "!b b2"),
        ] {
            let found = first_found(&index, from, &any, Defined::Equation(name));
            assert_eq!(found, expected, "{name} from {from}");
        }
    }

    #[test]
    fn test_external_searches_the_others_whatever_is_listed() {
        // Given
        let index = table(Defined::Class, &[]);
        let both = Defined::Class("both");
        let named = |name| InventorySelector::Named(InventoryName::new(name).unwrap());
        let external = InventorySelector::ExternalOnly;

        // When / Then
        for (from, selector, expected) in [
            ("a", &external, "b"),
            ("c", &external, "!a b"),
            ("a", &named("b"), "b"),
            ("a", &named("a"), "a"),
            ("a", &named("python"), ""),
        ] {
            assert_eq!(
                first_found(&index, from, selector, both),
                expected,
                "{selector:?}"
            );
        }
        let of = namespace("a");
        let seen = index.names_seen_from(&of);
        let has_prefix =
            |target: &str, by: &InventorySelector| seen.behind_prefix(target, by).is_some();
        assert!(has_prefix("a:both", &InventorySelector::Any));
        assert!(!has_prefix("a:both", &external));
        assert!(has_prefix("b:both", &external));
        assert!(!has_prefix("b:both", &named("b")));
        assert!(!has_prefix("python:both", &external));
        assert!(!has_prefix("both", &InventorySelector::Any));
    }

    #[test]
    fn test_steps_elsewhere_are_the_other_namespaces_one_by_one() {
        // Given
        let index = table(Defined::Class, &[]);
        let of = namespace("c");
        let seen = index.names_seen_from(&of);

        // When
        let elsewhere = seen.steps_elsewhere().map(|(namespace, step)| {
            assert!(step.is_in_scope() && !step.is_own());
            (namespace.name(), found(step, Defined::Class("both")))
        });

        // Then
        let expected = [(Some("a"), "a".to_string()), (Some("b"), "b".to_string())];
        assert_eq!(elsewhere.collect::<Vec<_>>(), expected);
        let together = seen.step_if_all_were_listed();
        assert_eq!(found(together, Defined::Class("both")), "!a b");
        assert!(seen.own_step().is_own());
    }

    #[test]
    fn test_of_two_types_of_a_name_the_first_accepted_is_found() {
        // Given — `f` and `g` are a class and a function, `g` in two documents each
        let (f, g) = (ObjectName::new("f"), ObjectName::new("g"));
        let mut index = ProjectIndex::default();
        let names = names_mut(&mut index);
        let claimants = |docs: [&str; 2]| BTreeSet::from(docs.map(str::to_string));
        names.insert_domain_object(CLASS, "f", "class.rst");
        names.insert_domain_object(FUNCTION, "f", "function.rst");
        let types = BTreeMap::from([
            (CLASS, claimants(["a", "b"])),
            (FUNCTION, claimants(["c", "d"])),
        ]);
        let contested = &mut names.ambiguous_definitions.domain_objects;
        contested.insert(g.clone(), types);

        for (accepted, found, documents) in [
            ([CLASS, FUNCTION], (CLASS, "class.rst"), ["a", "b"]),
            ([FUNCTION, CLASS], (FUNCTION, "function.rst"), ["c", "d"]),
        ] {
            // When / Then
            let step = seen(&index).own_step();
            assert_eq!(step.object(&f, &accepted), NameLookup::Defined(found));
            let contested = NameLookup::Contested(BTreeSet::from(documents));
            assert_eq!(step.object(&g, &accepted), contested);
        }
    }

    #[test]
    fn test_objects_named_has_each_type_that_a_step_may_find() {
        // Given
        let index = names_in(
            &[
                ("a", "a", Defined::Class("f")),
                ("b", "b", Defined::Class("f")),
                ("b", "b", Defined::Function("f")),
            ],
            &["py:class"],
        );
        let types = |from: &str| -> Vec<Vec<String>> {
            let of = namespace(from);
            let steps = index.names_seen_from(&of).steps(&InventorySelector::Any);
            let named = steps.map(|step| {
                let named = step.objects_named(&ObjectName::new("f"));
                named.map(|(_, lookup)| led(&lookup, |it| it.1)).collect()
            });
            named.collect()
        };

        // When / Then — the function of `b` is not listed
        assert_eq!(types("a"), [vec!["!a b"], vec!["b"]]);
        assert_eq!(types("b"), [vec!["b", "!a b"], vec!["a"]]);
        assert_eq!(types("c"), [vec![], vec!["!a b"]]);
    }

    #[test]
    fn test_together_does_not_depend_on_the_order() {
        // Given
        let (one, two) = (NameLookup::Defined("a"), NameLookup::Defined("b"));
        let contested = NameLookup::Contested(BTreeSet::from(["c", "d"]));
        let together = |lookups: Vec<NameLookup<'static, &'static str>>| {
            NameLookup::together(lookups.into_iter(), |doc_path| doc_path)
        };

        // When / Then
        let all = NameLookup::Contested(BTreeSet::from(["a", "b", "c", "d"]));
        assert_eq!(
            together(vec![one.clone(), two.clone(), contested.clone()]),
            all
        );
        assert_eq!(together(vec![contested.clone(), two, one.clone()]), all);
        assert_eq!(together(vec![NameLookup::Missing, one.clone()]), one);
        assert_eq!(together(vec![contested.clone()]), contested);
        assert!(together(vec![]).is_missing() && one.defined() == Some("a"));
    }
}
