//! Labels: what a `:ref:` may name.

use std::collections::BTreeSet;

use rinx_ast::{EntityId, Namespace, TargetName};

use crate::{
    AliasedTarget, DefinedNames, DefinitionKey, EntityRecord, EquationLocation, NamesView,
    NumrefTarget, ProjectIndex,
};

/// The type of a label in an inventory and in `unprefixed_types`.
pub const LABEL_TYPE: &str = "std:label";

/// One label of the site: a `.. _label:`, a `:name:` or an entity.
///
/// Two namespaces may have a label of one name, so what is known of a label is
/// asked of this, which knows the one it is, and never by its name alone.
#[derive(Clone, Copy)]
pub struct Label<'a> {
    index: &'a ProjectIndex,
    names: &'a DefinedNames,
    name: &'a TargetName,
    doc_path: &'a str,
}

/// A document defines a name once.
impl PartialEq for Label<'_> {
    fn eq(&self, other: &Self) -> bool {
        (self.name, self.doc_path) == (other.name, other.doc_path)
    }
}

impl Eq for Label<'_> {}

impl std::fmt::Debug for Label<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Label({:?} of {:?})", self.name.as_str(), self.doc_path)
    }
}

impl<'a> Label<'a> {
    /// The label `name` of `names`, unless they define none or contest it.
    pub(crate) fn defined_in(
        index: &'a ProjectIndex,
        names: &'a DefinedNames,
        name: &TargetName,
    ) -> Option<Self> {
        let (name, doc_path) = names.targets.get_key_value(name)?;
        Some(Self {
            index,
            names,
            name,
            doc_path,
        })
    }

    /// Every label of `names`.
    pub(crate) fn all_of(
        index: &'a ProjectIndex,
        names: &'a DefinedNames,
    ) -> impl Iterator<Item = Self> {
        names.targets.iter().map(move |(name, doc_path)| Self {
            index,
            names,
            name,
            doc_path,
        })
    }

    /// Its name within its namespace.
    #[must_use]
    pub const fn name(self) -> &'a TargetName {
        self.name
    }

    /// The document that defines it.
    #[must_use]
    pub const fn doc_path(self) -> &'a str {
        self.doc_path
    }

    /// The fragment a link to it uses: the anchor recorded for it, or else the
    /// normalized name itself, which is the `id` of every label whose name is
    /// spelled like one already.
    #[must_use]
    pub fn anchor(self) -> &'a str {
        self.names.target_anchor(self.name)
    }

    /// The entity that it leads to, by its id: the entity's own label or an
    /// alias of it.
    #[must_use]
    pub fn entity(self) -> Option<(&'a EntityId, &'a EntityRecord)> {
        // A label's name is lowercased, so only the anchor has the id as written.
        let id = EntityId::new(rinx_ast::entity_of_anchor(self.anchor())?).ok()?;
        let (id, record) = self.index.entities.get_key_value(&id)?;
        (self.doc_path == record.doc_path).then_some((id, record))
    }

    /// What a reference to it shows that has no text of its own: for an entity
    /// what a role shows ([`EntityRecord::display_text`]), else the title of
    /// what it labels, if that has one.
    #[must_use]
    pub fn title(self) -> Option<&'a str> {
        match self.entity() {
            Some((id, record)) => Some(record.display_text(id)),
            None => self.labelled_title(),
        }
    }

    /// The title of what it labels, which an entity has none of.
    #[must_use]
    pub fn labelled_title(self) -> Option<&'a str> {
        self.names.target_titles.get(self.name).map(String::as_str)
    }

    /// The definition a reference to it reaches: the label itself, or what it
    /// is an alias of.
    #[must_use]
    pub fn definition(self) -> DefinitionKey {
        self.names.target_aliases.get(self.name).map_or_else(
            || DefinitionKey::Label(self.name.clone()),
            AliasedTarget::definition,
        )
    }

    /// Whether it is an alias of another.
    #[must_use]
    pub fn is_alias(self) -> bool {
        self.names.target_aliases.contains_key(self.name)
    }

    /// What a `:numref:` to it points at.
    #[must_use]
    pub fn numref_target(self) -> Option<&'a NumrefTarget> {
        self.names.numref_targets.get(self.name)
    }

    /// The equation that has its name as its `:name:` and as its label, so that
    /// the two are one thing.
    #[must_use]
    pub fn equation(self) -> Option<&'a EquationLocation> {
        self.names
            .equations
            .get(self.name)
            .filter(|equation| equation.is_labelled_by_name && equation.doc_path == self.doc_path)
    }
}

impl<'a> NamesView<'a> {
    /// The label `name` of this namespace.
    #[must_use]
    pub fn own_label(self, name: &TargetName) -> Option<Label<'a>> {
        Label::defined_in(self.index, self.own, name)
    }

    /// Every label of this namespace.
    pub fn own_labels(self) -> impl Iterator<Item = Label<'a>> {
        Label::all_of(self.index, self.own)
    }

    /// The documents of this namespace that claim the label `name`, if it is
    /// contested here.
    #[must_use]
    pub fn own_contested_label(self, name: &TargetName) -> Option<&'a BTreeSet<String>> {
        self.own.ambiguous_definitions.targets.get(name)
    }

    /// Every label contested in this namespace with the documents that claim it.
    pub fn own_contested_labels(
        self,
    ) -> impl Iterator<Item = (&'a TargetName, &'a BTreeSet<String>)> {
        self.own.ambiguous_definitions.targets.iter()
    }

    /// Whether these are the names as seen from `namespace`.
    #[must_use]
    pub fn is_of(self, namespace: &Namespace) -> bool {
        let names = self.index.names.0.get(namespace);
        names.is_some_and(|names| std::ptr::eq(names, self.own))
    }

    /// Whether `namespace` is the name of this namespace.
    #[must_use]
    pub fn is_called(self, namespace: &str) -> bool {
        let names = self.index.names_called(namespace);
        names.is_some_and(|names| std::ptr::eq(names, self.own))
    }

    /// The names of every other namespace.
    pub(crate) fn others(self) -> impl Iterator<Item = (&'a Namespace, &'a DefinedNames)> {
        let namespaces = self.index.names.0.iter();
        namespaces.filter(move |(_, names)| !std::ptr::eq(*names, self.own))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        index_with_alias, labels_in, names_mut, namespace, requirement_record, seen,
    };

    #[test]
    fn test_labels_are_listed_and_told_from_aliases_and_contested_ones() {
        // Given
        let [install, docs, setup] = ["install", "docs", "setup"].map(TargetName::new);
        let claimants = BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]);
        let defined = [("", "a.rst", "install"), ("", "a.rst", "docs")];
        let twice = [("", "a.rst", "setup"), ("", "b.rst", "setup")];
        let mut index = labels_in(&[defined, twice].concat());
        let alias = AliasedTarget::Label(install.clone());
        names_mut(&mut index)
            .target_aliases
            .insert(docs.clone(), alias);

        // When
        let seen = seen(&index);

        // Then
        let listed: Vec<_> = seen
            .own_labels()
            .map(|it| (it.name(), it.is_alias()))
            .collect();
        assert_eq!(listed, vec![(&docs, true), (&install, false)]);
        assert_eq!(seen.own_contested_label(&setup), Some(&claimants));
        assert_eq!(seen.own_contested_label(&install), None);
        let contested: Vec<_> = seen.own_contested_labels().collect();
        assert_eq!(contested, vec![(&setup, &claimants)]);
    }

    /// An index with the label `name`, defined in `doc_path` with `anchor`, and the
    /// entity `REQ_1` of `reqs.rst`, called `title`.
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
        let id = EntityId::new("REQ_1").unwrap();
        index.entities.insert(id, record);
        let (name, names) = (TargetName::new(name), names_mut(&mut index));
        names.targets.insert(name.clone(), doc_path.to_string());
        names.target_anchors.insert(name, anchor.to_string());
        index
    }

    #[test]
    fn test_the_entity_of_a_label_is_what_its_anchor_names_in_the_same_document() {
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
            let label = seen(&index).own_label(&TargetName::new(name)).unwrap();

            // Then
            let found = label.entity().map(|(id, _)| id.as_str());
            assert_eq!(found, expected, "{name} at {doc_path}#{anchor}");
        }
    }

    #[test]
    fn test_the_title_of_an_entity_is_its_title_or_its_id() {
        for (title, expected) in [(Some("The lid"), "The lid"), (None, "REQ_1")] {
            // Given
            let index = index_with_entity("REQ_1", "reqs.rst", "entity-REQ_1", title);

            // When
            let label = seen(&index).own_label(&TargetName::new("REQ_1")).unwrap();

            // Then
            assert_eq!(label.title(), Some(expected));
            assert_eq!(label.labelled_title(), None);
        }
    }

    #[test]
    fn test_title_and_anchor_are_those_of_its_own_namespace() {
        // Given — `install` in two namespaces, of which one has a title and an anchor
        let mut index = labels_in(&[("a", "a", "install"), ("b", "b", "install")]);
        let install = TargetName::new("install");
        let names = index.names_mut(&namespace("b"));
        let title = "Installing".to_string();
        names.target_titles.insert(install.clone(), title);
        names
            .target_anchors
            .insert(install.clone(), "install-1".to_string());

        // When
        let found = ["a", "b"].map(|from| {
            let from = namespace(from);
            let label = index.names_seen_from(&from).own_label(&install).unwrap();
            (label.title(), label.anchor(), label.numref_target())
        });

        // Then
        assert_eq!(
            found,
            [
                (None, "install", None),
                (Some("Installing"), "install-1", None)
            ]
        );
    }

    #[test]
    fn test_the_equation_of_a_label_is_one_labelled_by_its_name_in_its_document() {
        // Given
        let labels = [("", "math", "a"), ("", "math", "b"), ("other", "text", "b")];
        let mut index = labels_in(&labels);
        let location = EquationLocation::new("math", 1, "equation-a");
        let named = EquationLocation {
            is_labelled_by_name: true,
            ..location.clone()
        };
        let equations = &mut names_mut(&mut index).equations;
        equations.insert(TargetName::new("a"), location);
        equations.insert(TargetName::new("b"), named.clone());

        // When
        let found = [("", "a"), ("", "b"), ("other", "b")].map(|(from, name)| {
            let from = namespace(from);
            let label = index
                .names_seen_from(&from)
                .own_label(&TargetName::new(name));
            label.unwrap().equation().cloned()
        });

        // Then
        assert_eq!(found, [None, Some(named), None]);
    }

    #[test]
    fn test_the_definition_of_an_alias_is_what_it_stands_for() {
        // Given
        let mut index = index_with_alias("guide.rst");
        let targets = &mut names_mut(&mut index).targets;
        targets.insert(TargetName::new("install"), "guide.rst".to_string());

        for name in ["docs", "install"] {
            // When
            let label = seen(&index).own_label(&TargetName::new(name)).unwrap();

            // Then
            let install = DefinitionKey::Label(TargetName::new("install"));
            assert_eq!(label.definition(), install);
        }
    }
}
