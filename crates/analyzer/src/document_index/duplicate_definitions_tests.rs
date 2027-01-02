//! Tests for what [`super::analyze`] makes of a glossary term, equation
//! label, domain object or entity id its document defines twice: the name
//! defines nothing, and is contested with the document its one claimant
//! (`docs/decisions/039-duplicate-definitions.md`).

use crate::test_support::names_of;
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use rinx_ast::{EntityBody, EntityId, ObjectName, ObjectType, PyObjectType, TermName};

/// The index `source`, parsed as `page.rst`, analyzes to.
fn analyze_source(source: &str) -> ProjectIndex {
    let parsed = rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default());
    analyze(&parsed.document)
}

/// The claimants a name contested by `page.rst` alone has.
fn page_alone() -> BTreeSet<String> {
    BTreeSet::from(["page.rst".to_string()])
}

/// An entity of type `req` with `id`.
fn entity(id: &str) -> Node {
    Node::directive(Directive::Entity(Box::new(EntityBody {
        type_name: "req".to_string(),
        id: EntityId::new(id).unwrap().into(),
        attributes: BTreeMap::new(),
        relations: BTreeMap::new(),
        sections: vec![],
        span: None,
        relation_spans: BTreeMap::new(),
    })))
}

#[test]
fn test_analyze_contests_a_glossary_term_defined_twice() {
    // When
    let index = analyze_source(
        ".. glossary::\n\n   foo\n      First.\n\n   bar\n      Other.\n\n   foo\n      Second.\n",
    );

    // Then
    let foo = TermName::new("foo");
    assert!(!names_of(&index).glossary_terms.contains_key(&foo));
    assert!(
        names_of(&index)
            .glossary_terms
            .contains_key(&TermName::new("bar"))
    );
    assert_eq!(
        names_of(&index).ambiguous_definitions.glossary_terms[&foo],
        BTreeMap::from([("page.rst".to_string(), "term-foo".to_string())])
    );
}

#[test]
fn test_analyze_contests_an_equation_label_used_twice() {
    // When
    let index = analyze_source(
        ".. math::\n   :label: eq1\n\n   a = b\n\n.. math::\n   :label: eq2\n\n   e = f\n\n.. math::\n   :label: eq1\n\n   c = d\n",
    );

    // Then
    let eq1 = TargetName::new("eq1");
    assert!(!names_of(&index).equations.contains_key(&eq1));
    assert_eq!(
        names_of(&index)
            .equations
            .get(&TargetName::new("eq2"))
            .map(|location| location.number),
        Some(2)
    );
    assert_eq!(
        names_of(&index).ambiguous_definitions.equations.get(&eq1),
        Some(&page_alone())
    );
}

#[test]
fn test_analyze_contests_a_domain_object_described_twice() {
    // When
    let index = analyze_source(
        ".. py:function:: f()\n\n   One.\n\n.. py:class:: f\n\n.. py:function:: f()\n\n   Two.\n",
    );

    // Then
    let name = ObjectName::new("f");
    let function = ObjectType::Py(PyObjectType::Function);
    assert_eq!(
        names_of(&index)
            .ambiguous_definitions
            .domain_object(&name, function),
        Some(&page_alone())
    );
    let defined = names_of(&index)
        .domain_objects
        .get(&name)
        .expect("the class is defined");
    assert_eq!(
        defined.keys().copied().collect::<Vec<_>>(),
        [ObjectType::Py(PyObjectType::Class)]
    );
}

#[test]
fn test_analyze_contests_a_module_described_twice() {
    // When
    let index = analyze_source(".. py:module:: pkg\n\n.. py:module:: pkg\n");

    // Then
    let name = ObjectName::new("pkg");
    assert!(names_of(&index).modules.is_empty());
    assert!(!names_of(&index).domain_objects.contains_key(&name));
    assert_eq!(
        names_of(&index)
            .ambiguous_definitions
            .domain_object(&name, ObjectType::Py(PyObjectType::Module)),
        Some(&page_alone())
    );
}

#[test]
fn test_analyze_takes_one_name_signed_twice_in_one_directive_as_one_definition() {
    // When — Sphinx's overloads: a target for the first signature only
    let index = analyze_source(".. py:function:: f(a)\n                 f(a, b)\n\n   Body.\n");

    // Then
    assert!(names_of(&index).ambiguous_definitions.is_empty());
    assert!(
        names_of(&index)
            .domain_objects
            .contains_key(&ObjectName::new("f"))
    );
}

#[test]
fn test_analyze_keeps_one_name_described_in_two_classes() {
    // When
    let index = analyze_source(
        ".. py:class:: A\n\n   .. py:method:: run()\n\n.. py:class:: B\n\n   .. py:method:: run()\n",
    );

    // Then
    assert!(names_of(&index).ambiguous_definitions.is_empty());
    assert!(
        names_of(&index)
            .domain_objects
            .contains_key(&ObjectName::new("A.run"))
    );
    assert!(
        names_of(&index)
            .domain_objects
            .contains_key(&ObjectName::new("B.run"))
    );
}

#[test]
fn test_analyze_contests_an_entity_id_declared_twice_and_its_target() {
    // Given
    let doc = Document::new(
        "page.rst".to_string(),
        vec![entity("REQ_001"), entity("REQ_002"), entity("REQ_001")],
    );

    // When
    let index = analyze(&doc);

    // Then
    let id = EntityId::new("REQ_001").unwrap();
    let name = TargetName::new("REQ_001");
    assert!(!index.entities.contains_key(&id));
    assert!(
        index
            .entities
            .contains_key(&EntityId::new("REQ_002").unwrap())
    );
    assert_eq!(index.contested_entities.get(&id), Some(&page_alone()));
    assert_eq!(
        names_of(&index).ambiguous_definitions.targets.get(&name),
        Some(&page_alone())
    );
    assert!(!names_of(&index).targets.contains_key(&name));
    assert!(!names_of(&index).target_anchors.contains_key(&name));
}

#[test]
fn test_analyze_contests_nothing_its_document_defines_once() {
    // When
    let index = analyze_source(
        ".. glossary::\n\n   foo\n      Def.\n\n.. math::\n   :label: eq1\n\n   a = b\n\n.. py:function:: f()\n",
    );

    // Then
    assert!(names_of(&index).ambiguous_definitions.is_empty());
}
