//! Tests for what a target may be completed with.

use super::*;
use crate::test_support::names_mut;
use rinx_ast::{Namespace, TargetName, TargetSearchOrder};
use rinx_inventory::{EntryType, Inventory, InventoryEntry, InventoryName};

fn asking() -> Asking<'static> {
    Asking {
        doc_path: "guide/notes.rst",
        absolute: false,
        typed: "",
    }
}

#[test]
fn test_a_document_of_another_module_is_named_with_its_name() {
    // Given
    let mut index = ProjectIndex::default();
    for doc in ["guide/a.md", "_external/extdocs/b.md"] {
        index.documents.insert(doc.to_string());
    }
    let target = || MarkdownTarget::Path(rinx_ast::FragmentedPath::new(""));
    let (mut names, mut paths) = (Vec::new(), Vec::new());

    // When
    documents(&index, &asking(), &mut names);
    for typed in ["", "/"] {
        paths.push(link_forms(target(), typed, &index).concat());
    }

    // Then
    let names: Vec<_> = names.into_iter().flat_map(|found| found.forms).collect();
    assert_eq!(names, ["extdocs:/b", "a"]);
    assert_eq!(paths[0], ["extdocs:/b.md", "a.md"]);
    assert_eq!(paths[1], ["extdocs:/b.md", "/guide/a.md"]);
}

/// What a link of the kind of `target` in `asking` may name, by its spellings.
fn link_forms(target: MarkdownTarget, typed: &str, index: &ProjectIndex) -> Vec<Vec<String>> {
    let link = InlineNode::MarkdownLink(Box::new(rinx_ast::MarkdownLink {
        text: Vec::new(),
        target,
        title: None,
        classes: Vec::new(),
        span: None,
    }));
    let asking = Asking {
        doc_path: "guide/notes.md",
        absolute: typed.starts_with('/'),
        typed,
    };
    candidates(&link, index, &EntitySchema::empty(), &asking)
        .into_iter()
        .map(|found| found.forms)
        .collect()
}

#[test]
fn test_a_markdown_link_names_what_its_kind_has() {
    // Given
    let mut index = ProjectIndex::default();
    index.documents.insert("setup.md".to_string());
    names_mut(&mut index)
        .targets
        .insert(TargetName::new("install"), "setup.md".to_string());
    let heading = rinx_index::LinkedHeading {
        id: "first".to_string(),
        title: "First".to_string(),
    };
    let slugs = std::collections::BTreeMap::from([("first".to_string(), heading)]);
    index.heading_slugs.insert("setup.md".to_string(), slugs);
    let path = || MarkdownTarget::Path(rinx_ast::FragmentedPath::new(""));
    let cases = [
        (MarkdownTarget::Name(String::new()), "", "install"),
        (path(), "", "../setup.md"),
        (path(), "/", "/setup.md"),
    ];

    for (target, typed, expected) in cases {
        // When / Then
        assert_eq!(link_forms(target, typed, &index), [[expected]], "{typed}");
    }
    // Behind a file, its headings and its labels.
    assert_eq!(
        link_forms(path(), "../setup.md#f", &index),
        [["../setup.md#first"], ["../setup.md#install"]]
    );
    let file = MarkdownTarget::File(String::new());
    assert!(link_forms(file, "", &index).is_empty());
}

#[test]
fn test_a_markdown_link_names_a_listing_with_and_without_its_type() {
    // Given
    let index = ProjectIndex {
        external_inventories: vec![python_inventory()],
        ..ProjectIndex::default()
    };
    let target = MarkdownTarget::Inventory(InventoryFilter::new("", ""));

    // When
    let forms = link_forms(target, "", &index);

    // Then
    assert_eq!(
        forms,
        [
            ["python#dict", "python:py:class#dict"],
            ["python#intro", "python:std:label#intro"]
        ]
    );
}

fn object_reference(object_type: ObjectType, inventory: InventorySelector) -> InlineNode {
    InlineNode::DomainObjectReference {
        object_type,
        name: "x".to_string(),
        display: "x".to_string(),
        link: true,
        search_order: TargetSearchOrder::default(),
        span: None,
        inventory,
    }
}

fn label_reference() -> InlineNode {
    InlineNode::Reference {
        display: None,
        target: "x".to_string(),
        link: true,
        span: None,
        inventory: InventorySelector::Any,
    }
}

fn python_inventory() -> ExternalInventory {
    let entry = |name: &str, entry_type: &str| InventoryEntry {
        name: name.to_string(),
        entry_type: EntryType::new(entry_type).unwrap(),
        priority: 1,
        uri: format!("{name}.html"),
        display_name: None,
    };
    ExternalInventory::new(
        InventoryName::new("python").unwrap(),
        "https://docs.python.org/3/".to_string(),
        Inventory {
            project: "Python".to_string(),
            version: "3.12".to_string(),
            entries: vec![entry("dict", "py:class"), entry("intro", "std:label")],
        },
    )
}

fn forms<'f>(found: &'f [Candidate<'_>]) -> Vec<Vec<&'f str>> {
    found
        .iter()
        .map(|c| c.forms.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn test_candidates_of_a_domain_role_are_the_objects_its_type_accepts() {
    // Given — a function, a method, and an exception `:class:` accepts
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(PyObjectType::Function),
        "pkg.run",
        "a.rst",
    );
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(PyObjectType::Exception),
        "pkg.Oops",
        "a.rst",
    );
    let reference = object_reference(ObjectType::Py(PyObjectType::Class), InventorySelector::Any);

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(forms(&found), [vec!["Oops", "pkg.Oops"]]);
    assert_eq!(found[0].kind, CompletionItemKind::CLASS);
}

#[test]
fn test_candidates_add_an_inventory_s_entries_after_the_site_s_own() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(PyObjectType::Class),
        "pkg.Box",
        "a.rst",
    );
    index.external_inventories.push(python_inventory());
    let reference = object_reference(ObjectType::Py(PyObjectType::Class), InventorySelector::Any);

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(
        forms(&found),
        [vec!["Box", "pkg.Box"], vec!["dict", "python:dict"]]
    );
    assert_eq!(found[1].origin, Origin::Inventory);
}

#[test]
fn test_candidates_of_a_role_naming_an_inventory_are_its_entries_alone() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(PyObjectType::Class),
        "pkg.Box",
        "a.rst",
    );
    index.external_inventories.push(python_inventory());
    let reference = object_reference(
        ObjectType::Py(PyObjectType::Class),
        InventorySelector::Named(InventoryName::new("python").unwrap()),
    );

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(forms(&found), [vec!["dict"]]);
}

#[test]
fn test_candidates_of_a_label_reference_are_labels_and_listed_labels() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index)
        .targets
        .insert(TargetName::new("install"), "setup.rst".to_string());
    index.external_inventories.push(python_inventory());

    // When
    let found = candidates(
        &label_reference(),
        &index,
        &EntitySchema::empty(),
        &asking(),
    );

    // Then
    assert_eq!(
        forms(&found),
        [vec!["install"], vec!["intro", "python:intro"]]
    );
}

#[test]
fn test_candidates_name_documents_as_the_asking_document_reads_them() {
    // Given
    let mut index = ProjectIndex::default();
    index.documents.insert("setup.rst".to_string());
    let reference = InlineNode::DocReference {
        display: None,
        target: "x".to_string(),
        link: true,
        span: None,
        inventory: InventorySelector::Any,
    };

    // When
    let relative = candidates(&reference, &index, &EntitySchema::empty(), &asking());
    let absolute = candidates(
        &reference,
        &index,
        &EntitySchema::empty(),
        &Asking {
            doc_path: "guide/notes.rst",
            absolute: true,
            typed: "",
        },
    );

    // Then
    assert_eq!(forms(&relative), [vec!["../setup"]]);
    assert_eq!(forms(&absolute), [vec!["/setup"]]);
}

#[test]
fn test_candidates_of_an_equation_reference_are_the_equations() {
    // Given
    let mut index = ProjectIndex::default();
    names_mut(&mut index).equations.insert(
        TargetName::new("euler"),
        rinx_index::EquationLocation::new("math.rst", 1, "equation-euler"),
    );
    let reference = InlineNode::EquationReference {
        label: "x".to_string(),
        link: true,
        span: None,
    };

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(forms(&found), [vec!["euler"]]);
}

#[test]
fn test_every_name_leaves_out_the_label_of_an_equation() {
    // Given
    let mut index = ProjectIndex::default();
    for name in ["euler", "install"] {
        let name = TargetName::new(name);
        names_mut(&mut index)
            .targets
            .insert(name, "a.rst".to_string());
    }
    let mut equation = rinx_index::EquationLocation::new("a.rst", 1, "equation-euler");
    equation.is_labelled_by_name = true;
    names_mut(&mut index)
        .equations
        .insert(TargetName::new("euler"), equation);
    let any = InlineNode::AnyReference {
        display: None,
        target: "x".to_string(),
        link: true,
        span: None,
        inventory: InventorySelector::Any,
        format: rinx_ast::SourceFormat::Rst,
    };

    // When
    let links = link_forms(MarkdownTarget::Name("x".to_string()), "", &index);
    let anything = candidates(&any, &index, &EntitySchema::empty(), &asking());

    // Then — offered once where equations are offered too
    assert_eq!(links, [["install"], ["euler"]]);
    assert_eq!(forms(&anything), [["install"], ["euler"]]);
}

#[test]
fn test_candidates_of_an_any_reference_are_every_kind_of_target() {
    // Given — a label and a function
    let mut index = ProjectIndex::default();
    names_mut(&mut index)
        .targets
        .insert(TargetName::new("install"), "setup.rst".to_string());
    names_mut(&mut index).insert_domain_object(
        ObjectType::Py(PyObjectType::Function),
        "pkg.run",
        "a.rst",
    );
    let reference = InlineNode::AnyReference {
        display: None,
        target: "x".to_string(),
        link: true,
        span: None,
        inventory: InventorySelector::Any,
        format: rinx_ast::SourceFormat::Rst,
    };

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(forms(&found), [vec!["install"], vec!["run", "pkg.run"]]);
}

#[test]
fn test_candidates_of_a_number_reference_are_the_numbered_labels() {
    // Given
    let mut index = ProjectIndex::default();
    for name in ["fig-arch", "install"] {
        let targets = &mut names_mut(&mut index).targets;
        targets.insert(TargetName::new(name), "a.rst".to_string());
    }
    names_mut(&mut index).numref_targets.insert(
        TargetName::new("fig-arch"),
        rinx_index::NumrefTarget {
            doc_path: "a.rst".to_string(),
            subject: rinx_index::NumrefSubject::Element {
                ordinal: 0,
                kind: rinx_ast::EnumerableKind::Figure,
            },
        },
    );
    let reference = InlineNode::NumberReference {
        title: None,
        target: "x".to_string(),
        link: true,
        span: None,
    };

    // When
    let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());

    // Then
    assert_eq!(forms(&found), [vec!["fig-arch"]]);
}

#[test]
fn test_dotted_suffixes_lists_the_shortest_first() {
    // When / Then
    assert_eq!(
        dotted_suffixes("pkg.Runner.run"),
        ["run", "Runner.run", "pkg.Runner.run"]
    );
    assert_eq!(dotted_suffixes("run"), ["run"]);
}

#[test]
fn test_option_forms_lists_the_option_then_the_program_and_option() {
    // When / Then
    assert_eq!(option_forms("dis.-o"), ["-o", "dis -o", "dis.-o"]);
    assert_eq!(option_forms("-O"), ["-O"]);
}

#[test]
fn test_written_forms_keeps_a_label_whole() {
    // When / Then
    assert_eq!(written_forms("std:label", "a.b"), ["a.b"]);
    assert_eq!(
        written_forms("py:function", "os.getcwd"),
        ["getcwd", "os.getcwd"]
    );
}

#[test]
fn test_object_kind_marks_a_method_as_one() {
    // When / Then
    assert_eq!(
        object_kind(ObjectType::Py(PyObjectType::Method)),
        CompletionItemKind::METHOD
    );
}

#[test]
fn test_entry_kind_marks_a_listed_class_as_one() {
    // When / Then
    assert_eq!(entry_kind("py:class"), CompletionItemKind::CLASS);
    assert_eq!(entry_kind("std:label"), CompletionItemKind::REFERENCE);
}

#[test]
fn test_selector_admits_only_the_inventory_it_names() {
    // Given
    let inventory = python_inventory();
    let other = InventorySelector::Named(InventoryName::new("numpy").unwrap());

    // When / Then
    assert!(selector_admits(&InventorySelector::Any, &inventory));
    assert!(!selector_admits(&other, &inventory));
}

/// The names of a label and a function in a namespace of its own, and in the one
/// without a name.
fn index_of_namespaces(unprefixed: &[&str]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (doc_path, namespace) in [
        ("guide/notes.rst", "ours"),
        ("ext.rst", "ext"),
        ("unnamed.rst", ""),
    ] {
        let namespace = match namespace {
            "" => Namespace::UNNAMED,
            name => Namespace::try_from(name.to_string()).unwrap(),
        };
        let mut names = rinx_index::DefinedNames::default();
        let label = TargetName::new("setup");
        names.targets.insert(label, doc_path.to_string());
        names.insert_domain_object(ObjectType::Py(PyObjectType::Function), "pkg.run", doc_path);
        index.define_names(doc_path, &namespace, names);
    }
    let ours = Namespace::try_from("ours".to_string()).unwrap();
    index.define_names("guide/notes.md", &ours, rinx_index::DefinedNames::default());
    let entry = |raw: &&str| rinx_index::UnprefixedEntry::try_from((*raw).to_string()).unwrap();
    let entries: Vec<_> = unprefixed.iter().map(entry).collect();
    index.unprefixed_types =
        rinx_index::UnprefixedTypes::listed(&entries, &EntitySchema::empty(), &[]).unwrap();
    index
}

#[test]
fn test_names_of_other_namespaces_are_written_with_and_without_their_prefix() {
    // Given
    let named = |name| InventorySelector::Named(InventoryName::new(name).unwrap());
    let function = |inventory| {
        let reference = object_reference(ObjectType::Py(PyObjectType::Function), inventory);
        let index = index_of_namespaces(&["std:label"]);
        let found = candidates(&reference, &index, &EntitySchema::empty(), &asking());
        let mut found: Vec<_> = found
            .iter()
            .map(|it| {
                let documents: String = it
                    .definitions
                    .iter()
                    .map(|(_, document)| *document)
                    .collect();
                (it.origin, it.forms.join(" "), documents)
            })
            .collect();
        found.sort();
        found
    };
    let (own, other) = (Origin::Own, Origin::OtherNamespace);
    let of = |origin, forms: &str, by: &str| (origin, forms.to_string(), by.to_string());
    let theirs = of(other, "run pkg.run ext:run ext:pkg.run", "ext.rst");

    // When / Then
    let ours = of(own, "run pkg.run", "guide/notes.rst");
    // No reference but an `:external:` one leads to what has no prefix to write.
    assert_eq!(
        function(InventorySelector::Any),
        [ours.clone(), theirs.clone()]
    );
    assert_eq!(
        function(InventorySelector::ExternalOnly),
        [of(other, "run pkg.run", "unnamed.rst"), theirs]
    );
    assert_eq!(
        function(named("ext")),
        [of(other, "run pkg.run", "ext.rst")]
    );
    assert_eq!(function(named("ours")), [ours]);
    assert_eq!(function(named("python")), []);
}

#[test]
fn test_an_own_name_takes_its_prefix_only_if_its_type_is_listed() {
    for (unprefixed, expected) in [
        (&[][..], vec!["setup"]),
        (&["std:label"], vec!["setup", "ours:setup"]),
    ] {
        // Given
        let index = index_of_namespaces(unprefixed);

        // When
        let found = candidates(
            &label_reference(),
            &index,
            &EntitySchema::empty(),
            &asking(),
        );

        // Then
        let own = found.iter().find(|it| it.origin == Origin::Own);
        assert_eq!(own.unwrap().forms, expected);
    }
}

#[test]
fn test_an_inventory_link_names_what_another_namespace_with_a_name_has() {
    // Given
    let index = index_of_namespaces(&[]);
    let target = MarkdownTarget::Inventory(InventoryFilter::new("", ""));

    // When
    let found = link_forms(target, "", &index);

    // Then
    assert_eq!(
        found,
        [
            ["ext#setup", "ext:std:label#setup"],
            ["ext#pkg.run", "ext:py:function#pkg.run"],
        ]
    );
}

#[test]
fn test_a_name_without_a_prefix_to_write_is_a_candidate_if_one_of_its_types_is_listed() {
    // Given — a name that two types have, and the `:name:` of an equation
    for (unprefixed, expected) in [
        (&[][..], &[][..]),
        (&["py:class"], &["pkg.run"]),
        (&["std:label"], &["setup", "named"]),
    ] {
        let mut index = index_of_namespaces(unprefixed);
        let names = names_mut(&mut index);
        let class = ObjectType::Py(PyObjectType::Class);
        names.insert_domain_object(class, "pkg.run", "other.rst");
        let mut equation = rinx_index::EquationLocation::new("unnamed.rst", 1, "equation-named");
        equation.is_labelled_by_name = true;
        names.equations.insert(TargetName::new("named"), equation);

        // When
        let any = InlineNode::AnyReference {
            display: None,
            target: "x".to_string(),
            link: true,
            span: None,
            inventory: InventorySelector::Any,
            format: rinx_ast::SourceFormat::Rst,
        };
        let found = candidates(&any, &index, &EntitySchema::empty(), &asking());

        // Then
        let unnamed = found.iter().filter(|it| {
            let mut documents = it.definitions.iter().map(|(_, document)| *document);
            documents.any(|document| document == "unnamed.rst")
        });
        let names: Vec<_> = unnamed
            .map(|it| it.forms.last().unwrap().as_str())
            .collect();
        assert_eq!(names, expected, "{unprefixed:?}");
    }
}

#[test]
fn test_label_definitions_are_the_label_and_the_equation_it_names() {
    // Given
    let mut index = ProjectIndex::default();
    let names = names_mut(&mut index);
    for name in ["euler", "install"] {
        let targets = &mut names.targets;
        targets.insert(TargetName::new(name), "a.rst".to_string());
    }
    let euler = TargetName::new("euler");
    let mut equation = rinx_index::EquationLocation::new("a.rst", 1, "equation-euler");
    equation.is_labelled_by_name = true;
    names.equations.insert(euler.clone(), equation);
    let seen = index.names_seen_from(&Namespace::UNNAMED);
    let definitions =
        |name: &str| label_definitions(seen.own_label(&TargetName::new(name)).unwrap());

    // When / Then
    let install = DefinitionKey::Label(TargetName::new("install"));
    assert_eq!(definitions("install"), [(install, "a.rst")]);
    assert_eq!(
        definitions("euler"),
        [
            (DefinitionKey::Label(euler.clone()), "a.rst"),
            (DefinitionKey::Equation(euler), "a.rst"),
        ]
    );
}
