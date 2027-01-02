//! The names of an index, for tests in which nothing sets a namespace.

use crate::{
    AliasedTarget, DefinedNames, EntityRecord, EquationLocation, NameLookup, NamesView,
    ProjectIndex, TermLocation, UnprefixedEntry, UnprefixedTypes,
};
use rinx_ast::{
    AttributeValue, EntityId, Namespace, ObjectType, PyObjectType, TargetName, TermName,
};
use rinx_entity::EntitySchema;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The names that what sets no namespace defines, to add to them.
pub(crate) fn names_mut(index: &mut ProjectIndex) -> &mut DefinedNames {
    index.names_mut(&Namespace::UNNAMED)
}

/// The names that what sets no namespace defines, none in an index of nothing.
pub(crate) fn names_of(index: &ProjectIndex) -> &DefinedNames {
    static NONE: LazyLock<DefinedNames> = LazyLock::new(DefinedNames::default);
    let mut defined = index.names_by_namespace();
    let unnamed = defined.find(|(namespace, _)| **namespace == Namespace::UNNAMED);
    unnamed.map_or(&NONE, |(_, names)| names)
}

/// The names that a reference finds from where no namespace is set.
pub(crate) fn seen(index: &ProjectIndex) -> NamesView<'_> {
    index.names_seen_from(&Namespace::UNNAMED)
}

pub(crate) fn namespace(name: &str) -> Namespace {
    Namespace::try_from(name.to_string()).unwrap()
}

/// The index of the documents of `labels`, each a namespace, a document and a
/// label it defines.
pub(crate) fn labels_in(labels: &[(&str, &str, &str)]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (of, doc_path, label) in labels {
        let mut part = ProjectIndex::default();
        let mut names = DefinedNames::default();
        names
            .targets
            .insert(TargetName::new(label), (*doc_path).to_string());
        part.documents.insert((*doc_path).to_string());
        part.define_names(doc_path, &namespace(of), names);
        index.merge(part);
    }
    index
}

/// What says of a name that a document defines it in one family.
pub(crate) type Define = fn(&'static str) -> Defined;

/// One name that a document defines, by its family.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Defined {
    Label(&'static str),
    Term(&'static str),
    Equation(&'static str),
    Class(&'static str),
    Function(&'static str),
}

/// The index of `definitions`, each a namespace, a document and a name it defines,
/// of a site that lists the types `unprefixed`.
pub(crate) fn names_in(definitions: &[(&str, &str, Defined)], unprefixed: &[&str]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (of, doc_path, defined) in definitions {
        let mut names = DefinedNames::default();
        match defined {
            Defined::Label(name) => {
                let targets = &mut names.targets;
                targets.insert(TargetName::new(name), (*doc_path).to_string());
            }
            Defined::Term(name) => {
                let location = TermLocation::new(*doc_path, format!("term-{name}"));
                names.glossary_terms.insert(TermName::new(name), location);
            }
            Defined::Equation(name) => {
                let location = EquationLocation::new(*doc_path, 1, format!("equation-{name}"));
                names.equations.insert(TargetName::new(name), location);
            }
            Defined::Class(name) => {
                let class = ObjectType::Py(PyObjectType::Class);
                names.insert_domain_object(class, name, *doc_path);
            }
            Defined::Function(name) => {
                let function = ObjectType::Py(PyObjectType::Function);
                names.insert_domain_object(function, name, *doc_path);
            }
        }
        let mut part = ProjectIndex::default();
        part.define_names(doc_path, &namespace(of), names);
        index.merge(part);
    }
    let entry = |raw: &&str| UnprefixedEntry::try_from((*raw).to_string()).unwrap();
    let entries: Vec<_> = unprefixed.iter().map(entry).collect();
    index.unprefixed_types =
        UnprefixedTypes::listed(&entries, &EntitySchema::empty(), &[]).unwrap();
    index
}

/// What `lookup` found: its document as `doc_path_of` says, several with a `!`, or
/// nothing.
pub(crate) fn led<T>(lookup: &NameLookup<'_, T>, doc_path_of: impl Fn(&T) -> &str) -> String {
    match lookup {
        NameLookup::Defined(definition) => doc_path_of(definition).to_string(),
        NameLookup::Contested(documents) => {
            let documents: Vec<&str> = documents.iter().copied().collect();
            format!("!{}", documents.join(" "))
        }
        NameLookup::Missing => String::new(),
    }
}

/// The index of `doc_path`, whose `docs` is an alias of `install`.
pub(crate) fn index_with_alias(doc_path: &str) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    let alias = TargetName::new("docs");
    names_mut(&mut index)
        .targets
        .insert(alias.clone(), doc_path.to_string());
    names_mut(&mut index)
        .target_aliases
        .insert(alias, AliasedTarget::Label(TargetName::new("install")));
    index
}

pub(crate) fn requirement_record() -> EntityRecord {
    EntityRecord {
        relation_spans: BTreeMap::new(),
        type_name: "req".to_string(),
        doc_path: "specs/boot.rst".to_string(),
        title: None,
        attributes: BTreeMap::from([(
            "status".to_string(),
            AttributeValue::String("open".to_string()),
        )]),
        outgoing: BTreeMap::from([(
            "links".to_string(),
            vec![EntityId::new("SPEC_001").unwrap()],
        )]),
        uml: BTreeMap::new(),
    }
}
