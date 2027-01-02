//! What a reference may name, seen from the namespace it is written in.

use std::collections::BTreeMap;

use rinx_ast::{ObjectName, ObjectType, TargetName, TermName};

use crate::{DefinedNames, EquationLocation, ProjectIndex, TermLocation};

/// The names of a site as a reference in one namespace finds them
/// ([`ProjectIndex::names_seen_from`]).
///
/// A reference searches them in [`Self::steps`]. What is asked here directly is
/// only about its own namespace. It only borrows, so it is passed by value and
/// costs nothing to make.
#[derive(Debug, Clone, Copy)]
pub struct NamesView<'a> {
    pub(crate) index: &'a ProjectIndex,
    /// The names of its own namespace.
    pub(crate) own: &'a DefinedNames,
}

impl<'a> NamesView<'a> {
    pub(crate) const fn new(index: &'a ProjectIndex, own: &'a DefinedNames) -> Self {
        Self { index, own }
    }

    /// The index the names are in, for what belongs to no namespace.
    #[must_use]
    pub const fn index(self) -> &'a ProjectIndex {
        self.index
    }

    /// Every label of this namespace that a `:numref:` may name.
    pub fn numref_labels(self) -> impl Iterator<Item = &'a TargetName> {
        self.own.numref_targets.keys()
    }

    /// The equation of this namespace labelled `name`.
    #[must_use]
    pub fn own_equation(self, name: &TargetName) -> Option<&'a EquationLocation> {
        self.own.equations.get(name)
    }

    /// The label of every equation of this namespace.
    pub fn own_equation_labels(self) -> impl Iterator<Item = &'a TargetName> {
        self.own.equations.keys()
    }

    /// Every glossary term of this namespace, by its name as its glossary spells
    /// it.
    pub fn own_terms(self) -> impl Iterator<Item = (&'a TermName, &'a TermLocation)> {
        self.own.glossary_terms.iter()
    }

    /// Every domain object of this namespace, by its name, with the document that
    /// describes it as each of its types.
    pub fn own_objects(
        self,
    ) -> impl Iterator<Item = (&'a ObjectName, &'a BTreeMap<ObjectType, String>)> {
        self.own.domain_objects.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Defined, names_in, namespace};
    use rinx_ast::PyObjectType;

    #[test]
    fn test_the_own_names_are_those_of_the_namespace_alone() {
        // Given
        let index = names_in(
            &[
                ("a", "a", Defined::Term("API")),
                ("a", "a", Defined::Equation("euler")),
                ("a", "a", Defined::Class("abc.ABC")),
                ("b", "b", Defined::Term("GIL")),
                ("b", "b", Defined::Equation("gauss")),
                ("b", "b", Defined::Class("io.IO")),
            ],
            &["py", "std"],
        );

        // When
        let of = namespace("a");
        let seen = index.names_seen_from(&of);

        // Then
        assert_eq!(
            seen.own_terms().map(|(name, _)| name).collect::<Vec<_>>(),
            [&TermName::new("API")]
        );
        let euler = TargetName::new("euler");
        assert_eq!(seen.own_equation_labels().collect::<Vec<_>>(), [&euler]);
        assert_eq!(seen.own_equation(&euler).unwrap().doc_path, "a");
        assert_eq!(seen.own_equation(&TargetName::new("gauss")), None);
        let objects = seen
            .own_objects()
            .map(|(name, types)| (name, types.keys().copied().collect::<Vec<_>>()));
        let class = ObjectType::Py(PyObjectType::Class);
        assert_eq!(
            objects.collect::<Vec<_>>(),
            [(&ObjectName::new("abc.ABC"), vec![class])]
        );
        assert_eq!(seen.numref_labels().count(), 0);
    }
}
