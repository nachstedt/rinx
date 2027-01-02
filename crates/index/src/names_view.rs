//! What a reference may name, seen from the namespace it is written in.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{ObjectName, ObjectType, TargetName, TermName};

use crate::{DefinedNames, EquationLocation, ModuleEntry, ProjectIndex, TermLocation};

/// The names of a site as a reference in one namespace finds them
/// ([`ProjectIndex::names_seen_from`]).
///
/// A reference looks each name up in this. It answers for one name: a search
/// that tries several, such as an object's scopes and then its suffix, has to
/// try them all in one namespace before the next. It only borrows, so it is
/// passed by value and costs nothing to make.
#[derive(Debug, Clone, Copy)]
pub struct NamesView<'a> {
    pub(crate) index: &'a ProjectIndex,
    /// The labels of its own namespace.
    pub(crate) own: &'a DefinedNames,
    /// What is no label, which the whole site shares.
    pub(crate) shared: &'a DefinedNames,
}

impl<'a> NamesView<'a> {
    pub(crate) fn new(index: &'a ProjectIndex, own: &'a DefinedNames) -> Self {
        let shared = index.names_shared_by_site();
        Self { index, own, shared }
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

    /// The equation labelled `name`.
    #[must_use]
    pub fn equation(self, name: &TargetName) -> Option<&'a EquationLocation> {
        self.shared.equations.get(name)
    }

    /// The label of every equation.
    pub fn equation_labels(self) -> impl Iterator<Item = &'a TargetName> {
        self.shared.equations.keys()
    }

    /// The documents that claim the equation label `name`, if it is contested.
    #[must_use]
    pub fn contested_equation(self, name: &TargetName) -> Option<&'a BTreeSet<String>> {
        self.shared.ambiguous_definitions.equations.get(name)
    }

    /// The glossary term spelled exactly `name`, which [`Self::find_term`] found.
    #[must_use]
    pub fn term(self, name: &TermName) -> Option<(&'a TermName, &'a TermLocation)> {
        self.shared.glossary_terms.get_key_value(name)
    }

    /// Every glossary term, by its name as its glossary spells it.
    pub fn term_names(self) -> impl Iterator<Item = &'a TermName> {
        self.shared.glossary_terms.keys()
    }

    /// The documents that claim the term spelled exactly `name`, each with the
    /// anchor of its definition, if it is contested.
    #[must_use]
    pub fn contested_term(self, name: &TermName) -> Option<&'a BTreeMap<String, String>> {
        self.shared.ambiguous_definitions.glossary_terms.get(name)
    }

    /// What `name` is described as, of the types in `accepted` the first that
    /// fits, with the document that does.
    #[must_use]
    pub fn object(
        self,
        name: &ObjectName,
        accepted: &[ObjectType],
    ) -> Option<(ObjectType, &'a str)> {
        let types = self.shared.domain_objects.get(name)?;
        accepted
            .iter()
            .find_map(|accepted| Some((*accepted, types.get(accepted)?.as_str())))
    }

    /// Every type `name` is described as, with the document that does.
    pub fn objects_named(
        self,
        name: &ObjectName,
    ) -> impl Iterator<Item = (ObjectType, &'a str)> + use<'a> {
        let types = self.shared.domain_objects.get(name).into_iter().flatten();
        types.map(|(object_type, doc_path)| (*object_type, doc_path.as_str()))
    }

    /// The name of every domain object.
    pub fn object_names(self) -> impl Iterator<Item = &'a ObjectName> {
        self.shared.domain_objects.keys()
    }

    /// The documents that describe `name` as an object of one type, of those in
    /// `accepted` the first it is contested as.
    #[must_use]
    pub fn contested_object(
        self,
        name: &ObjectName,
        accepted: &[ObjectType],
    ) -> Option<&'a BTreeSet<String>> {
        let types = self.shared.ambiguous_definitions.domain_objects.get(name)?;
        accepted.iter().find_map(|accepted| types.get(accepted))
    }

    /// The name of every domain object contested as at least one type.
    pub fn contested_object_names(self) -> impl Iterator<Item = &'a ObjectName> {
        self.shared.ambiguous_definitions.domain_objects.keys()
    }

    /// Whether any document describes `name`, contested or not.
    #[must_use]
    pub fn is_object_name(self, name: &ObjectName) -> bool {
        self.shared.domain_objects.contains_key(name)
            || self
                .shared
                .ambiguous_definitions
                .domain_objects
                .contains_key(name)
    }

    /// What the module index says of the module `name`.
    #[must_use]
    pub fn module(self, name: &ObjectName) -> Option<&'a ModuleEntry> {
        self.shared.modules.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{names_mut, seen};
    use rinx_ast::PyObjectType;

    const CLASS: ObjectType = ObjectType::Py(PyObjectType::Class);
    const FUNCTION: ObjectType = ObjectType::Py(PyObjectType::Function);

    #[test]
    fn test_objects_are_found_by_name_and_type() {
        // Given — `f` is a function here, and a class in two documents
        let f = ObjectName::new("f");
        let claimants = BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]);
        let mut index = ProjectIndex::default();
        let names = names_mut(&mut index);
        names.insert_domain_object(FUNCTION, "f", "a.rst");
        let contested = &mut names.ambiguous_definitions.domain_objects;
        contested.insert(f.clone(), BTreeMap::from([(CLASS, claimants.clone())]));

        // When
        let seen = seen(&index);

        // Then
        assert_eq!(seen.object(&f, &[FUNCTION]), Some((FUNCTION, "a.rst")));
        assert_eq!(seen.object(&f, &[CLASS]), None);
        assert_eq!(seen.contested_object(&f, &[CLASS]), Some(&claimants));
        let types: Vec<_> = seen.objects_named(&f).collect();
        assert_eq!(types, [(FUNCTION, "a.rst")]);
        assert_eq!(seen.object_names().collect::<Vec<_>>(), [&f]);
        assert_eq!(seen.contested_object_names().collect::<Vec<_>>(), [&f]);
        assert!(seen.is_object_name(&f));
        assert!(!seen.is_object_name(&ObjectName::new("g")));
    }

    #[test]
    fn test_of_two_types_of_a_name_the_first_accepted_is_found() {
        // Given — `f` and `g` are a class and a function, `g` in two documents each
        let (f, g) = (ObjectName::new("f"), ObjectName::new("g"));
        let mut index = ProjectIndex::default();
        let names = names_mut(&mut index);
        let claimants = |docs: [&str; 2]| BTreeSet::from(docs.map(str::to_string));
        let (classes, functions) = (claimants(["a", "b"]), claimants(["c", "d"]));
        names.insert_domain_object(CLASS, "f", "class.rst");
        names.insert_domain_object(FUNCTION, "f", "function.rst");
        let types = BTreeMap::from([(CLASS, classes.clone()), (FUNCTION, functions.clone())]);
        let contested = &mut names.ambiguous_definitions.domain_objects;
        contested.insert(g.clone(), types);

        for (accepted, found, documents) in [
            ([CLASS, FUNCTION], (CLASS, "class.rst"), &classes),
            ([FUNCTION, CLASS], (FUNCTION, "function.rst"), &functions),
        ] {
            // When / Then
            assert_eq!(seen(&index).object(&f, &accepted), Some(found));
            assert_eq!(
                seen(&index).contested_object(&g, &accepted),
                Some(documents)
            );
        }
    }

    #[test]
    fn test_terms_equations_and_modules_are_found_by_name() {
        // Given
        let (term, label, module) = (
            TermName::new("API"),
            TargetName::new("euler"),
            ObjectName::new("abc"),
        );
        let (location, equation) = (
            TermLocation::new("a.rst", "term-API"),
            EquationLocation::new("a.rst", 1, "equation-euler"),
        );
        let entry = ModuleEntry::new("a.rst");
        let mut index = ProjectIndex::default();
        let names = names_mut(&mut index);
        names.glossary_terms.insert(term.clone(), location.clone());
        names.equations.insert(label.clone(), equation.clone());
        names.modules.insert(module.clone(), entry.clone());

        // When
        let seen = seen(&index);

        // Then
        assert_eq!(seen.term(&term), Some((&term, &location)));
        assert_eq!(seen.term_names().collect::<Vec<_>>(), [&term]);
        assert_eq!(seen.contested_term(&term), None);
        assert_eq!(seen.equation(&label), Some(&equation));
        assert_eq!(seen.equation_labels().collect::<Vec<_>>(), [&label]);
        assert_eq!(seen.contested_equation(&label), None);
        assert_eq!(seen.module(&module), Some(&entry));
        assert_eq!(seen.numref_labels().count(), 0);
    }
}
