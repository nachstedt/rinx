//! What a reference may name, seen from the namespace it is written in.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{EntityId, ObjectName, ObjectType, TargetName, TermName};

use crate::{
    AliasedTarget, DefinedNames, DefinitionKey, EntityRecord, EquationLocation, ModuleEntry,
    NumrefTarget, ProjectIndex, TermLocation,
};

/// The names of a site as a reference in one namespace finds them
/// ([`ProjectIndex::names_seen_from`]).
///
/// A reference looks each name up in this. It answers for one name: a search
/// that tries several, such as an object's scopes and then its suffix, has to
/// try them all in one namespace before the next. It only borrows, so it is
/// passed by value and costs nothing to make.
#[derive(Debug, Clone, Copy)]
pub struct NamesView<'a> {
    index: &'a ProjectIndex,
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

    /// The document that defines the target `name`.
    #[must_use]
    pub fn target(self, name: &TargetName) -> Option<&'a str> {
        self.own.targets.get(name).map(String::as_str)
    }

    /// Every target with the document that defines it.
    pub fn targets(self) -> impl Iterator<Item = (&'a TargetName, &'a str)> {
        let targets = self.own.targets.iter();
        targets.map(|(name, doc_path)| (name, doc_path.as_str()))
    }

    /// The documents that claim the target `name`, if it is contested.
    #[must_use]
    pub fn contested_target(self, name: &TargetName) -> Option<&'a BTreeSet<String>> {
        self.own.ambiguous_definitions.targets.get(name)
    }

    /// Every contested target with the documents that claim it.
    pub fn contested_targets(self) -> impl Iterator<Item = (&'a TargetName, &'a BTreeSet<String>)> {
        self.own.ambiguous_definitions.targets.iter()
    }

    /// The fragment a link to the internal target `name` uses: the anchor
    /// recorded for it, or else the normalized name itself, which is the `id`
    /// of every label whose name is spelled like one already.
    #[must_use]
    pub fn target_anchor<'n>(self, name: &'n TargetName) -> &'n str
    where
        'a: 'n,
    {
        self.own.target_anchor(name)
    }

    /// The entity that the target `name` leads to, by its id: the entity's own
    /// target or an alias of it.
    #[must_use]
    pub fn target_entity(self, name: &TargetName) -> Option<(&'a EntityId, &'a EntityRecord)> {
        // A target's name is lowercased, so only the anchor has the id as written.
        let id = EntityId::new(rinx_ast::entity_of_anchor(self.target_anchor(name))?).ok()?;
        let (id, record) = self.index.entities.get_key_value(&id)?;
        (self.target(name) == Some(record.doc_path.as_str())).then_some((id, record))
    }

    /// What a reference to the target `name` shows that has no text of its own:
    /// for an entity what a role shows ([`EntityRecord::display_text`]), else
    /// the title of what the target labels, if it has one.
    #[must_use]
    pub fn target_title(self, name: &TargetName) -> Option<&'a str> {
        match self.target_entity(name) {
            Some((id, record)) => Some(record.display_text(id)),
            None => self.labelled_title(name),
        }
    }

    /// The title of what the target `name` labels, which an entity has none of.
    #[must_use]
    pub fn labelled_title(self, name: &TargetName) -> Option<&'a str> {
        self.own.target_titles.get(name).map(String::as_str)
    }

    /// The definition a reference to the target `name` reaches: the label
    /// itself, or what it is an alias of.
    #[must_use]
    pub fn target_definition(self, name: &TargetName) -> DefinitionKey {
        self.own.target_aliases.get(name).map_or_else(
            || DefinitionKey::Label(name.clone()),
            AliasedTarget::definition,
        )
    }

    /// Every target that is an alias of another.
    pub fn aliases(self) -> impl Iterator<Item = &'a TargetName> {
        self.own.target_aliases.keys()
    }

    /// Whether the target `name` is an alias of another.
    #[must_use]
    pub fn is_alias(self, name: &TargetName) -> bool {
        self.own.target_aliases.contains_key(name)
    }

    /// What a `:numref:` to the label `name` points at.
    #[must_use]
    pub fn numref_target(self, name: &TargetName) -> Option<&'a NumrefTarget> {
        self.own.numref_targets.get(name)
    }

    /// Every label a `:numref:` may name.
    pub fn numref_labels(self) -> impl Iterator<Item = &'a TargetName> {
        self.own.numref_targets.keys()
    }

    /// The equation labelled `name`.
    #[must_use]
    pub fn equation(self, name: &TargetName) -> Option<&'a EquationLocation> {
        self.own.equations.get(name)
    }

    /// The label of every equation.
    pub fn equation_labels(self) -> impl Iterator<Item = &'a TargetName> {
        self.own.equations.keys()
    }

    /// The equation that has `name` as its `:name:` and as its label, so that a
    /// target and an equation of that name are one thing.
    #[must_use]
    pub fn named_equation(self, name: &TargetName) -> Option<&'a EquationLocation> {
        self.equation(name)
            .filter(|equation| equation.is_labelled_by_name)
    }

    /// The documents that claim the equation label `name`, if it is contested.
    #[must_use]
    pub fn contested_equation(self, name: &TargetName) -> Option<&'a BTreeSet<String>> {
        self.own.ambiguous_definitions.equations.get(name)
    }

    /// The glossary term spelled exactly `name`, which [`Self::find_term`] found.
    #[must_use]
    pub fn term(self, name: &TermName) -> Option<(&'a TermName, &'a TermLocation)> {
        self.own.glossary_terms.get_key_value(name)
    }

    /// Every glossary term, by its name as its glossary spells it.
    pub fn term_names(self) -> impl Iterator<Item = &'a TermName> {
        self.own.glossary_terms.keys()
    }

    /// The documents that claim the term spelled exactly `name`, each with the
    /// anchor of its definition, if it is contested.
    #[must_use]
    pub fn contested_term(self, name: &TermName) -> Option<&'a BTreeMap<String, String>> {
        self.own.ambiguous_definitions.glossary_terms.get(name)
    }

    /// What `name` is described as, of the types in `accepted` the first that
    /// fits, with the document that does.
    #[must_use]
    pub fn object(
        self,
        name: &ObjectName,
        accepted: &[ObjectType],
    ) -> Option<(ObjectType, &'a str)> {
        let types = self.own.domain_objects.get(name)?;
        accepted
            .iter()
            .find_map(|accepted| Some((*accepted, types.get(accepted)?.as_str())))
    }

    /// Every type `name` is described as, with the document that does.
    pub fn objects_named(
        self,
        name: &ObjectName,
    ) -> impl Iterator<Item = (ObjectType, &'a str)> + use<'a> {
        let types = self.own.domain_objects.get(name).into_iter().flatten();
        types.map(|(object_type, doc_path)| (*object_type, doc_path.as_str()))
    }

    /// The name of every domain object.
    pub fn object_names(self) -> impl Iterator<Item = &'a ObjectName> {
        self.own.domain_objects.keys()
    }

    /// The documents that describe `name` as an object of one type, of those in
    /// `accepted` the first it is contested as.
    #[must_use]
    pub fn contested_object(
        self,
        name: &ObjectName,
        accepted: &[ObjectType],
    ) -> Option<&'a BTreeSet<String>> {
        let types = self.own.ambiguous_definitions.domain_objects.get(name)?;
        accepted.iter().find_map(|accepted| types.get(accepted))
    }

    /// The name of every domain object contested as at least one type.
    pub fn contested_object_names(self) -> impl Iterator<Item = &'a ObjectName> {
        self.own.ambiguous_definitions.domain_objects.keys()
    }

    /// Whether any document describes `name`, contested or not.
    #[must_use]
    pub fn is_object_name(self, name: &ObjectName) -> bool {
        self.own.domain_objects.contains_key(name)
            || self
                .own
                .ambiguous_definitions
                .domain_objects
                .contains_key(name)
    }

    /// What the module index says of the module `name`.
    #[must_use]
    pub fn module(self, name: &ObjectName) -> Option<&'a ModuleEntry> {
        self.own.modules.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{index_with_alias, names_mut, requirement_record, seen};
    use rinx_ast::{Namespace, PyObjectType};

    const CLASS: ObjectType = ObjectType::Py(PyObjectType::Class);
    const FUNCTION: ObjectType = ObjectType::Py(PyObjectType::Function);

    #[test]
    fn test_names_of_another_namespace_are_not_found() {
        // Given
        let extdocs = Namespace::try_from("extdocs".to_string()).unwrap();
        let name = TargetName::new("installation");
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(name.clone(), "setup.rst".to_string());

        // When / Then
        assert_eq!(seen(&index).target(&name), Some("setup.rst"));
        assert_eq!(index.names_seen_from(&extdocs).target(&name), None);
    }

    #[test]
    fn test_labels_are_listed_and_told_from_aliases_and_contested_ones() {
        // Given
        let [install, docs, setup] = ["install", "docs", "setup"].map(TargetName::new);
        let claimants = BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]);
        let mut index = ProjectIndex::default();
        let names = names_mut(&mut index);
        names.targets.insert(install.clone(), "a.rst".to_string());
        names.targets.insert(docs.clone(), "a.rst".to_string());
        let alias = AliasedTarget::Label(install.clone());
        names.target_aliases.insert(docs.clone(), alias);
        let contested = &mut names.ambiguous_definitions.targets;
        contested.insert(setup.clone(), claimants.clone());

        // When
        let seen = seen(&index);

        // Then
        let listed: Vec<_> = seen.targets().collect();
        assert_eq!(listed, [(&docs, "a.rst"), (&install, "a.rst")]);
        assert_eq!(seen.aliases().collect::<Vec<_>>(), [&docs]);
        assert!(seen.is_alias(&docs) && !seen.is_alias(&install));
        assert_eq!(seen.contested_target(&setup), Some(&claimants));
        assert_eq!(seen.contested_target(&install), None);
        let contested: Vec<_> = seen.contested_targets().collect();
        assert_eq!(contested, [(&setup, &claimants)]);
    }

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
        assert_eq!(seen.numref_target(&label), None);
        assert_eq!(seen.numref_labels().count(), 0);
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
        names_mut(&mut index)
            .targets
            .insert(name.clone(), doc_path.to_string());
        names_mut(&mut index)
            .target_anchors
            .insert(name, anchor.to_string());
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
            let found = seen(&index).target_entity(&TargetName::new(name));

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
            assert_eq!(seen(&index).target_title(&name), Some(expected));
        }
    }

    #[test]
    fn test_target_title_of_another_target_is_the_recorded_one() {
        // Given
        let mut index = ProjectIndex::default();
        let name = TargetName::new("install");
        names_mut(&mut index)
            .target_titles
            .insert(name.clone(), "Installing".to_string());

        // When / Then
        assert_eq!(seen(&index).target_title(&name), Some("Installing"));
        assert_eq!(seen(&index).target_title(&TargetName::new("bare")), None);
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
        names_mut(&mut index)
            .equations
            .insert(TargetName::new("a"), location);
        names_mut(&mut index)
            .equations
            .insert(TargetName::new("b"), named.clone());

        // When / Then
        assert_eq!(seen(&index).named_equation(&TargetName::new("a")), None);
        assert_eq!(
            seen(&index).named_equation(&TargetName::new("b")),
            Some(&named)
        );
    }

    #[test]
    fn test_target_definition_is_what_an_alias_stands_for() {
        // Given
        let index = index_with_alias("guide.rst");
        let install = DefinitionKey::Label(TargetName::new("install"));

        // When / Then
        assert_eq!(
            seen(&index).target_definition(&TargetName::new("docs")),
            install
        );
        assert_eq!(
            seen(&index).target_definition(&TargetName::new("install")),
            install
        );
    }

    #[test]
    fn test_target_anchor_is_the_name_for_an_ordinary_label() {
        // Given
        let index = ProjectIndex::default();
        let name = TargetName::new("Install");

        // When / Then
        assert_eq!(seen(&index).target_anchor(&name), "install");
    }

    #[test]
    fn test_target_anchor_prefers_a_recorded_anchor() {
        // Given — an entity, whose anchor is not its name
        let mut index = ProjectIndex::default();
        let name = TargetName::new("REQ_001");
        names_mut(&mut index)
            .target_anchors
            .insert(name.clone(), "entity-REQ_001".to_string());

        // When / Then
        assert_eq!(seen(&index).target_anchor(&name), "entity-REQ_001");
    }
}
