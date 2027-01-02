//! The domain objects of a [`NamesView`] looked up with case folded — not
//! to resolve a reference, which matches case exactly as Sphinx does, but to
//! tell the author of one that missed only by case what the name is spelled
//! like (`pyobject_malloc` → `PyObject_Malloc`).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::ObjectName;
use rinx_index::NamesView;

/// Every domain-object name of one index — defined, or contested by several
/// documents — grouped by its case-folded form.
///
/// Derived here rather than stored on [`rinx_index::ProjectIndex`], like the suffix
/// index: the index is a cache key, and only a reference that already missed
/// asks this — so it is built on the first miss of a page, if any.
pub(crate) struct CaseFoldedNames<'a> {
    names: NamesView<'a>,
    by_folded: OnceCell<BTreeMap<String, Vec<&'a ObjectName>>>,
}

impl<'a> CaseFoldedNames<'a> {
    pub(crate) fn new(names: NamesView<'a>) -> Self {
        Self {
            names,
            by_folded: OnceCell::new(),
        }
    }

    /// The indexed names spelled like `name` but for case, `name` itself
    /// excluded, in index order.
    pub(crate) fn other_spellings(&self, name: &str) -> Vec<&'a ObjectName> {
        self.by_folded()
            .get(&name.to_lowercase())
            .into_iter()
            .flatten()
            .filter(|indexed| indexed.as_str() != name)
            .copied()
            .collect()
    }

    fn by_folded(&self) -> &BTreeMap<String, Vec<&'a ObjectName>> {
        self.by_folded.get_or_init(|| {
            let names: BTreeSet<&'a ObjectName> = self
                .names
                .object_names()
                .chain(self.names.contested_object_names())
                .collect();
            let mut by_folded: BTreeMap<String, Vec<&'a ObjectName>> = BTreeMap::new();
            for name in names {
                by_folded
                    .entry(name.as_str().to_lowercase())
                    .or_default()
                    .push(name);
            }
            by_folded
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{names_mut, seen};
    use rinx_ast::{CObjectType, ObjectType};
    use rinx_index::ProjectIndex;

    fn index_with(names: &[&str]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for name in names {
            names_mut(&mut index).insert_domain_object(
                ObjectType::C(CObjectType::Function),
                name,
                "api.rst",
            );
        }
        index
    }

    #[test]
    fn test_other_spellings_finds_every_name_differing_only_in_case() {
        // Given
        let index = index_with(&["PyObject_MALLOC", "PyObject_Malloc", "PyObject_Free"]);
        let names = CaseFoldedNames::new(seen(&index));

        // When
        let spellings = names.other_spellings("pyobject_malloc");

        // Then
        assert_eq!(
            spellings,
            vec![
                &ObjectName::new("PyObject_MALLOC"),
                &ObjectName::new("PyObject_Malloc")
            ]
        );
    }

    #[test]
    fn test_other_spellings_leaves_out_the_name_itself() {
        // Given
        let index = index_with(&["PyObject_MALLOC", "PyObject_Malloc"]);
        let names = CaseFoldedNames::new(seen(&index));

        // When
        let spellings = names.other_spellings("PyObject_Malloc");

        // Then
        assert_eq!(spellings, vec![&ObjectName::new("PyObject_MALLOC")]);
    }

    #[test]
    fn test_other_spellings_includes_a_contested_name() {
        // Given — `PyObject_Malloc` described by two documents
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .ambiguous_definitions
            .domain_objects
            .entry(ObjectName::new("PyObject_Malloc"))
            .or_default()
            .insert(
                ObjectType::C(CObjectType::Function),
                ["a.rst".to_string(), "b.rst".to_string()].into(),
            );
        let names = CaseFoldedNames::new(seen(&index));

        // When
        let spellings = names.other_spellings("pyobject_malloc");

        // Then
        assert_eq!(spellings, vec![&ObjectName::new("PyObject_Malloc")]);
    }

    #[test]
    fn test_other_spellings_is_empty_for_an_unknown_name() {
        // Given
        let index = index_with(&["PyObject_Malloc"]);
        let names = CaseFoldedNames::new(seen(&index));

        // When
        let spellings = names.other_spellings("PyMem_Malloc");

        // Then
        assert!(spellings.is_empty());
    }
}
