//! Tests for the ids of terms, equations and entities, which all others give way
//! to.

use super::test_support::{
    equation, heading, label, named_equation, section_ids, target_id, unlabelled_equation,
};
use super::*;
use crate::admonition_kind::AdmonitionKind;
use crate::entity::{EntityBody, EntityId};
use crate::glossary_entry::{GlossaryEntry, GlossaryTerm};

#[test]
fn test_a_section_gives_way_to_a_definition_of_a_predictable_id() {
    // Given — a term, an equation, an entity, an index entry and an index
    // role, each written below the section whose slug is its id.
    let nodes = vec![
        heading("Term widget"),
        heading("Equation euler"),
        heading("Entity foo"),
        heading("Index 0"),
        heading("Index 1"),
        Node::directive(Directive::Glossary {
            entries: vec![GlossaryEntry {
                terms: vec![GlossaryTerm::unplaced("widget")],
                definition: Vec::new(),
            }],
            sorted: false,
        }),
        equation("euler", false),
        Node::directive(Directive::Entity(Box::new(EntityBody {
            type_name: "req".to_string(),
            id: EntityId::new("foo").unwrap().into(),
            attributes: BTreeMap::new(),
            relations: BTreeMap::new(),
            sections: Vec::new(),
            span: None,
            relation_spans: BTreeMap::new(),
        }))),
        Node::directive(Directive::Index {
            entries: Vec::new(),
            id: "index-0".to_string(),
        }),
        Node::paragraph(vec![InlineNode::IndexReference {
            title: "loop".to_string(),
            entries: Vec::new(),
            index_id: "index-1".to_string(),
            span: None,
        }]),
    ];

    // When / Then
    assert_eq!(
        section_ids(&nodes),
        [
            "term-widget-1",
            "equation-euler-1",
            "entity-foo-1",
            "index-0-1",
            "index-1-1"
        ]
    );
}

#[test]
fn test_the_name_of_an_equation_is_its_label_unless_it_has_one() {
    // Given
    let nodes = [
        named_equation("pi", None),
        named_equation("euler", Some("e")),
        named_equation("same", Some("same")),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let equation = |name: &str| anchors.equation(&TargetName::new(name));
    let found = |name| equation(name).map(|it| (it.numbered.id.as_str(), it.is_labelled_by_name));
    assert_eq!(found("pi"), Some(("equation-pi", true)));
    assert_eq!(found("e"), Some(("equation-e", false)));
    assert_eq!(found("same"), Some(("equation-same", true)));
    assert_eq!(found("euler"), None);
    assert_eq!(anchors.target(&TargetName::new("euler")), "euler");
}

#[test]
fn test_term_ids_depend_on_the_terms_of_the_page_alone() {
    // Given — a section and a label written first, two terms asking for
    // one id, and one of them defined again
    let nodes = vec![
        heading("Term 0"),
        label("term-0"),
        Node::directive(Directive::Glossary {
            entries: ["C", "C++", "GIL", "C++"]
                .map(|name| GlossaryEntry {
                    terms: vec![GlossaryTerm::unplaced(name)],
                    definition: Vec::new(),
                })
                .into(),
            sorted: false,
        }),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let id = |name: &str| anchors.term(&TermName::new(name)).map(str::to_string);
    assert_eq!(id("C").as_deref(), Some("term-C"));
    assert_eq!(id("C++").as_deref(), Some("term-0"));
    assert_eq!(id("GIL").as_deref(), Some("term-GIL"));
    assert_eq!(id("gil"), None);
    assert_eq!(section_ids(&nodes), ["term-0-1"]);
}

#[test]
fn test_equation_ids_depend_on_the_equations_of_the_page_alone() {
    // Given — a section and a label written first, two equations asking
    // for one id, one of them defined again
    let nodes = vec![
        heading("Equation 0"),
        label("equation a b"),
        equation("a_b", false),
        equation("a b", false),
        equation("a_b", false),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let equation = |label: &str| anchors.equation(&TargetName::new(label));
    let id = |label: &str| equation(label).map(|equation| equation.numbered.id.as_str());
    assert_eq!(id("a_b"), Some("equation-a-b"));
    assert_eq!(id("a b"), Some("equation-0"));
    assert_eq!(section_ids(&nodes), ["equation-0-1"]);
    assert_eq!(target_id(&nodes, "equation a b"), "equation-a-b-1");
}

#[test]
fn test_a_label_gives_way_to_a_definition_of_a_predictable_id() {
    // Given
    let nodes = vec![label("equation-euler"), equation("euler", false)];

    // When / Then
    assert_eq!(target_id(&nodes, "equation-euler"), "equation-euler-1");
}

#[test]
fn test_a_nowrap_equation_takes_its_id() {
    // Given
    let nodes = vec![heading("Equation euler"), equation("euler", true)];

    // When / Then
    assert_eq!(section_ids(&nodes), ["equation-euler-1"]);
}

#[test]
fn test_equations_are_numbered_in_document_order() {
    // Given — one in a note, one defined again, and one without a number
    let note = Node::directive(Directive::Admonition {
        kind: AdmonitionKind::Note,
        title: None,
        collapsible: None,
        body: vec![equation("nested", false)],
        classes: Vec::new(),
        name: None,
    });
    let nodes = vec![
        equation("first", false),
        unlabelled_equation(false),
        note,
        equation("raw", true),
        equation("first", false),
        equation("last", false),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let numbers: Vec<_> = anchors
        .equations()
        .map(|(label, equation)| (label.as_str(), equation.numbered.number))
        .collect();
    assert_eq!(
        numbers,
        [("first", 1), ("last", 5), ("nested", 2), ("raw", 3)]
    );
}

#[test]
fn test_an_equation_may_have_a_number_without_a_label() {
    // Given
    let nodes = vec![
        unlabelled_equation(true),
        equation("first", false),
        unlabelled_equation(false),
        unlabelled_equation(true),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then — a copy has none
    let numbered = |node: &Node| match node {
        Node::Directive { directive, .. } => anchors
            .unlabelled_equation(directive)
            .map(|equation| (equation.number, equation.id.clone())),
        _ => None,
    };
    let found: Vec<_> = nodes.iter().map(numbered).collect();
    let (one, three) = ((1, "equation-0".to_string()), (3, "equation-1".to_string()));
    assert_eq!(found, [Some(one), None, None, Some(three)]);
    assert_eq!(anchors.equations().count(), 1);
    assert_eq!(numbered(&nodes[0].clone()), None);
}

#[test]
fn test_unlabelled_equations_in_a_part_are_numbered_as_in_the_document() {
    // Given
    let note = Node::directive(Directive::Admonition {
        kind: AdmonitionKind::Note,
        title: None,
        collapsible: None,
        body: vec![unlabelled_equation(true)],
        classes: Vec::new(),
        name: None,
    });
    let nodes = vec![
        unlabelled_equation(true),
        note,
        equation("labelled", false),
        unlabelled_equation(false),
        unlabelled_equation(true),
    ];
    let part = &nodes[1..];

    // When
    let equations = DocumentAnchors::of(&nodes).unlabelled_equations_in(part);

    // Then
    let found: Vec<_> = equations
        .iter()
        .map(|equation| (equation.number, equation.id.as_str()))
        .collect();
    assert_eq!(found, [(2, "equation-1"), (4, "equation-2")]);
    assert_eq!(equations_numbered_without_label(part).len(), 2);
}

#[test]
fn test_allocator_avoids_every_id_of_the_document() {
    // Given
    let nodes = vec![label("contents"), heading("Guide"), equation("e", false)];

    // When
    let mut allocator = DocumentAnchors::of(&nodes).allocator();

    // Then
    assert_eq!(allocator.allocate("contents"), "contents-1");
    assert_eq!(allocator.allocate("guide"), "guide-1");
    assert_eq!(allocator.allocate("equation-e"), "equation-e-1");
}
