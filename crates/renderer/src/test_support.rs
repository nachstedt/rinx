//! Fixtures shared by the test modules of several sibling trees — the
//! resolvers under `resolution/` and the role renderers under `inline/` both
//! need a project index that links into another site.

use rinx_ast::{Domain, Namespace, ObjectName, ObjectType, PyObjectType, TargetName, TermName};
use rinx_entity::EntitySchema;
use rinx_index::{
    DefinedNames, EquationLocation, ExternalInventory, Label, ModuleEntry, NamesView, ProjectIndex,
    TermLocation, UnprefixedEntry, UnprefixedTypes,
};
use rinx_inventory::{EntryType, Inventory, InventoryEntry, InventoryName};
use std::sync::LazyLock;

/// The types `entries` list, as `unprefixed_types` in a `rinx.toml` would.
pub(crate) fn unprefixed_types(entries: &[&str]) -> UnprefixedTypes {
    let parse = |raw: &&str| UnprefixedEntry::try_from(raw.to_string()).unwrap();
    let entries: Vec<UnprefixedEntry> = entries.iter().map(parse).collect();
    UnprefixedTypes::listed(&entries, &EntitySchema::empty(), &[]).unwrap()
}

/// An index with no documents of its own and one declared inventory,
/// `python`, published at `https://docs.python.org/3/` and listing one
/// target of each kind a role can reach, without a prefix.
pub(crate) fn index_linking_into_python() -> ProjectIndex {
    let entry = |name: &str, entry_type: &str, uri: &str, display: Option<&str>| InventoryEntry {
        name: name.to_string(),
        entry_type: EntryType::new(entry_type).unwrap(),
        priority: 1,
        uri: uri.to_string(),
        display_name: display.map(str::to_string),
    };
    ProjectIndex {
        external_inventories: vec![ExternalInventory::new(
            InventoryName::new("python").unwrap(),
            "https://docs.python.org/3/".to_string(),
            Inventory {
                project: "Python".to_string(),
                version: "3.12".to_string(),
                entries: vec![
                    entry("dict", "py:class", "library/stdtypes.html#dict", None),
                    entry(
                        "ValueError",
                        "py:exception",
                        "library/exceptions.html#ValueError",
                        None,
                    ),
                    entry(
                        "tut-intro",
                        "std:label",
                        "tutorial/introduction.html#tut-intro",
                        Some("An Informal Introduction to Python"),
                    ),
                    entry("bytecode", "std:term", "glossary.html#term-bytecode", None),
                    entry(
                        "tutorial/index",
                        "std:doc",
                        "tutorial/index.html",
                        Some("The Python Tutorial"),
                    ),
                    entry(
                        "-O",
                        "std:cmdoption",
                        "using/cmdline.html#cmdoption-O",
                        None,
                    ),
                ],
            },
        )],
        unprefixed_types: unprefixed_types(&["py", "std"]),
        ..ProjectIndex::default()
    }
}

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

/// Makes `name` a label of `doc_path`, as a document that sets no namespace does.
pub(crate) fn define_label(index: &mut ProjectIndex, name: &str, doc_path: &str) {
    let labels = &mut names_mut(index).targets;
    labels.insert(TargetName::new(name), doc_path.to_string());
}

/// The label `name` of where no namespace is set, which must be defined.
pub(crate) fn own_label<'a>(index: &'a ProjectIndex, name: &str) -> Label<'a> {
    let label = seen(index).own_label(&TargetName::new(name));
    label.expect("the label is defined")
}

/// The namespace called `name`, or the one without a name.
pub(crate) fn namespace(name: &str) -> Namespace {
    Namespace::try_from(name.to_string()).expect("a name of a namespace")
}

/// An index of the documents of `labels`, each a namespace, a document and a label
/// it defines, which are `listed` as types that need no prefix.
pub(crate) fn labels_in(listed: &[&str], labels: &[(&str, &str, &str)]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (of, doc_path, label) in labels {
        let mut names = DefinedNames::default();
        let name = TargetName::new(label);
        names.targets.insert(name.clone(), (*doc_path).to_string());
        names.target_titles.insert(name, format!("Title of {of}"));
        let mut part = ProjectIndex::default();
        part.documents.insert((*doc_path).to_string());
        part.define_names(doc_path, &namespace(of), names);
        index.merge(part);
    }
    index.unprefixed_types = unprefixed_types(listed);
    index
}

/// An index of what `definitions` say, each a namespace, a document, a type as an
/// inventory spells it, or `equation`, and a name. `listed` need no prefix.
pub(crate) fn names_in(listed: &[&str], definitions: &[(&str, &str, &str, &str)]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (of, doc_path, entry_type, name) in definitions {
        let mut names = DefinedNames::default();
        match *entry_type {
            "std:label" => {
                let targets = &mut names.targets;
                targets.insert(TargetName::new(name), (*doc_path).to_string());
            }
            "std:term" => {
                let location = TermLocation::new(*doc_path, format!("term-{name}"));
                names.glossary_terms.insert(TermName::new(name), location);
            }
            "equation" | "equation by name" => {
                let anchor = format!("equation-{name}");
                let location = EquationLocation {
                    is_labelled_by_name: *entry_type == "equation by name",
                    ..EquationLocation::new(*doc_path, 1, anchor)
                };
                if location.is_labelled_by_name {
                    let targets = &mut names.targets;
                    targets.insert(TargetName::new(name), (*doc_path).to_string());
                }
                names.equations.insert(TargetName::new(name), location);
            }
            object => {
                let (domain, object) = object.split_once(':').expect("a type");
                let domain = [Domain::Py, Domain::C, Domain::Std]
                    .into_iter()
                    .find(|it| it.as_str() == domain);
                let object = ObjectType::from_directive_name(domain.expect("a domain"), object);
                let object = object.expect("a type of the domain");
                names.insert_domain_object(object, name, *doc_path);
                if object == ObjectType::Py(PyObjectType::Module) {
                    let mut entry = ModuleEntry::new(*doc_path);
                    entry.synopsis = Some(format!("the one of {of}"));
                    names.modules.insert(ObjectName::new(name), entry);
                }
            }
        }
        let mut part = ProjectIndex::default();
        part.documents.insert((*doc_path).to_string());
        part.define_names(doc_path, &namespace(of), names);
        index.merge(part);
    }
    index.unprefixed_types = unprefixed_types(listed);
    index
}
