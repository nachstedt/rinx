//! Finding the glossary term a `:term:` or an `:any:` names — one search, so
//! the two roles, a link and the editor's answers agree.

use std::collections::BTreeSet;

use rinx_ast::TermName;

use crate::{NameLookup, SearchStep, TermLocation};

/// The type of a glossary term in an inventory and in `unprefixed_types`.
pub const TERM_TYPE: &str = "std:term";

/// What a written term name leads to in one step of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermLookup<'a> {
    /// One term, under the name its glossary spells.
    Defined {
        name: &'a TermName,
        location: &'a TermLocation,
    },
    /// A term defined more than once, by these documents.
    Contested(BTreeSet<&'a str>),
    /// No term is spelled so, and these all are but for case.
    SeveralCases(Vec<(&'a TermName, NameLookup<'a, &'a TermLocation>)>),
    /// No term, in any case.
    Missing,
}

impl<'a> TermLookup<'a> {
    /// What the term `name` was found to be.
    fn of(name: &'a TermName, lookup: NameLookup<'a, &'a TermLocation>) -> Self {
        match lookup {
            NameLookup::Defined(location) => Self::Defined { name, location },
            NameLookup::Contested(documents) => Self::Contested(documents),
            NameLookup::Missing => Self::Missing,
        }
    }
}

impl<'a> SearchStep<'a> {
    /// The glossary term `written` names: the one spelled exactly so, else the
    /// one spelled so but for case, as Sphinx's `_resolve_term_xref` searches. In a
    /// step that searches several namespaces, an exact spelling in one of them wins
    /// over another case in the rest.
    ///
    /// Where several differ from it in case, Sphinx takes the one it read
    /// last. None is taken here, as for any name with several definitions
    /// (`docs/decisions/039-duplicate-definitions.md`).
    #[must_use]
    pub fn find_term(self, written: &str) -> TermLookup<'a> {
        let name = TermName::new(written);
        let spelled_like = self.searched().flat_map(|names| {
            let defined = name.spelled_like(&names.glossary_terms);
            let contested = name.spelled_like(&names.ambiguous_definitions.glossary_terms);
            let contested = contested.map(|(name, _)| name);
            defined.map(|(name, _)| name).chain(contested)
        });
        let spelled_like: BTreeSet<&TermName> = spelled_like.collect();
        if let Some(exact) = spelled_like.get(&name) {
            return TermLookup::of(exact, self.term(exact));
        }
        let found = spelled_like.into_iter().map(|name| (name, self.term(name)));
        let mut found: Vec<_> = found.filter(|(_, lookup)| !lookup.is_missing()).collect();
        if found.len() > 1 {
            return TermLookup::SeveralCases(found);
        }
        let found = found.pop();
        found.map_or(TermLookup::Missing, |(name, lookup)| {
            TermLookup::of(name, lookup)
        })
    }

    /// The glossary term spelled exactly `name`.
    fn term(self, name: &TermName) -> NameLookup<'a, &'a TermLocation> {
        self.find(
            || self.lists(TERM_TYPE),
            |names| {
                let claimants = names.ambiguous_definitions.glossary_terms.get(name);
                NameLookup::new(
                    names.glossary_terms.get(name),
                    claimants.map(std::collections::BTreeMap::keys),
                )
            },
            |location| &location.doc_path,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProjectIndex;
    use crate::test_support::{Defined, names_in, names_mut, namespace, seen};
    use rinx_ast::InventorySelector;
    use std::collections::BTreeMap;

    /// What `written` finds where no namespace is set.
    fn found<'a>(index: &'a ProjectIndex, written: &str) -> TermLookup<'a> {
        seen(index).own_step().find_term(written)
    }

    /// An index defining `defined`, and contesting `contested`.
    fn index(defined: &[&str], contested: &[&str]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for name in defined {
            names_mut(&mut index).glossary_terms.insert(
                TermName::new(name),
                TermLocation::new("glossary.rst", format!("term-{name}")),
            );
        }
        for name in contested {
            names_mut(&mut index)
                .ambiguous_definitions
                .glossary_terms
                .insert(TermName::new(name), claimants());
        }
        index
    }

    fn claimants() -> BTreeMap<String, String> {
        BTreeMap::from(["a.rst", "b.rst"].map(|document| (document.to_string(), "id".to_string())))
    }

    /// The anchor `written` leads to, if it leads to one term.
    fn anchor<'a>(index: &'a ProjectIndex, written: &str) -> Option<&'a str> {
        match found(index, written) {
            TermLookup::Defined { location, .. } => Some(&location.anchor),
            _ => None,
        }
    }

    #[test]
    fn test_find_term_prefers_the_exact_spelling() {
        // Given
        let index = index(&["GIL", "Gil"], &["gil"]);

        // When / Then
        assert_eq!(anchor(&index, "GIL"), Some("term-GIL"));
        assert_eq!(anchor(&index, " Gil "), Some("term-Gil"));
        assert_eq!(
            found(&index, "gil"),
            TermLookup::Contested(BTreeSet::from(["a.rst", "b.rst"]))
        );
    }

    #[test]
    fn test_find_term_ignores_case_when_no_spelling_is_exact() {
        // Given
        let index = index(&["GIL"], &["Bytecode"]);

        // When / Then
        assert_eq!(anchor(&index, "gil"), Some("term-GIL"));
        assert_eq!(
            found(&index, "bytecode"),
            TermLookup::Contested(BTreeSet::from(["a.rst", "b.rst"]))
        );
        assert_eq!(found(&index, "gi"), TermLookup::Missing);
    }

    #[test]
    fn test_find_term_names_every_term_differing_in_case() {
        // Given — one of them contested itself
        let index = index(&["GIL"], &["Gil"]);

        // When / Then
        let TermLookup::SeveralCases(cases) = found(&index, "gil") else {
            panic!("expected several");
        };
        let cases = cases.iter();
        let cases: Vec<_> = cases
            .map(|(name, lookup)| (name.as_str(), lookup.clone().defined().is_some()))
            .collect();
        assert_eq!(cases, [("GIL", true), ("Gil", false)]);
    }

    #[test]
    fn test_find_term_prefers_an_exact_spelling_among_several_namespaces() {
        // Given — `a` has one case of `gil`, and the others the rest
        let terms = [
            ("a", "a", Defined::Term("GIL")),
            ("b", "b", Defined::Term("gil")),
            ("c", "c", Defined::Term("Gil")),
            ("b", "b", Defined::Term("API")),
            ("c", "c", Defined::Term("api")),
            ("b", "b", Defined::Term("both")),
            ("c", "c", Defined::Term("both")),
        ];
        let found = |listed: &[&str], from: &str, written: &str| {
            let index = names_in(&terms, listed);
            let from = namespace(from);
            let steps = index.names_seen_from(&from).steps(&InventorySelector::Any);
            let mut found = steps.map(|step| match step.find_term(written) {
                TermLookup::Defined { name, location } => {
                    format!("{} of {}", name.as_str(), location.doc_path)
                }
                TermLookup::Contested(documents) => format!("{documents:?}"),
                TermLookup::SeveralCases(names) => format!("{} cases", names.len()),
                TermLookup::Missing => String::new(),
            });
            found.find(|found| !found.is_empty()).unwrap_or_default()
        };

        // When / Then
        for (listed, from, written, expected) in [
            // The own namespace is searched completely first.
            (&["std"][..], "a", "gil", "GIL of a"),
            (&["std"], "d", "gil", "gil of b"),
            (&["std"], "d", "Gil", "Gil of c"),
            (&["std"], "d", "gIl", "3 cases"),
            (&["std"], "a", "Api", "2 cases"),
            (&["std"], "a", "api", "api of c"),
            (&["std"], "b", "both", r#"{"b", "c"}"#),
            (&["std"], "a", "BOTH", r#"{"b", "c"}"#),
            (&[], "a", "api", ""),
            (&[], "b", "both", "both of b"),
        ] {
            assert_eq!(
                found(listed, from, written),
                expected,
                "{written} from {from}"
            );
        }
    }
}
