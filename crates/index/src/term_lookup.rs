//! Finding the glossary term a `:term:` or an `:any:` names — one search, so
//! the two roles, a link and the editor's answers agree.

use std::collections::BTreeMap;

use rinx_ast::TermName;

use crate::{NamesView, TermLocation};

/// What a written term name leads to in this site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermLookup<'a> {
    /// One term, under the name its glossary spells.
    Defined {
        name: &'a TermName,
        location: &'a TermLocation,
    },
    /// A term defined more than once, by these documents, each with the anchor
    /// of its definition.
    Contested(&'a BTreeMap<String, String>),
    /// No term is spelled so, and these all are but for case.
    SeveralCases(Vec<&'a TermName>),
    /// No term, in any case.
    Missing,
}

impl<'a> NamesView<'a> {
    /// The glossary term `written` names: the one spelled exactly so, else the
    /// one spelled so but for case, as Sphinx's `_resolve_term_xref` searches.
    ///
    /// Where several differ from it in case, Sphinx takes the one it read
    /// last. None is taken here, as for any name with several definitions
    /// (`docs/decisions/039-duplicate-definitions.md`).
    #[must_use]
    pub fn find_term(self, written: &str) -> TermLookup<'a> {
        let name = TermName::new(written);
        let contested = &self.shared.ambiguous_definitions.glossary_terms;
        if let Some((name, location)) = self.shared.glossary_terms.get_key_value(&name) {
            return TermLookup::Defined { name, location };
        }
        if let Some(claimants) = contested.get(&name) {
            return TermLookup::Contested(claimants);
        }
        let found: BTreeMap<&TermName, TermLookup<'a>> = name
            .spelled_like(&self.shared.glossary_terms)
            .map(|(name, location)| (name, TermLookup::Defined { name, location }))
            .chain(
                name.spelled_like(contested)
                    .map(|(name, claimants)| (name, TermLookup::Contested(claimants))),
            )
            .collect();
        if found.len() > 1 {
            return TermLookup::SeveralCases(found.into_keys().collect());
        }
        found.into_values().next().unwrap_or(TermLookup::Missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProjectIndex;
    use crate::test_support::{names_mut, seen};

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
        match seen(index).find_term(written) {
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
            seen(&index).find_term("gil"),
            TermLookup::Contested(&claimants())
        );
    }

    #[test]
    fn test_find_term_ignores_case_when_no_spelling_is_exact() {
        // Given
        let index = index(&["GIL"], &["Bytecode"]);

        // When / Then
        assert_eq!(anchor(&index, "gil"), Some("term-GIL"));
        assert_eq!(
            seen(&index).find_term("bytecode"),
            TermLookup::Contested(&claimants())
        );
        assert_eq!(seen(&index).find_term("gi"), TermLookup::Missing);
    }

    #[test]
    fn test_find_term_names_every_term_differing_in_case() {
        // Given — one of them contested itself
        let index = index(&["GIL"], &["Gil"]);

        // When / Then
        assert_eq!(
            seen(&index).find_term("gil"),
            TermLookup::SeveralCases(vec![&TermName::new("GIL"), &TermName::new("Gil")])
        );
    }
}
