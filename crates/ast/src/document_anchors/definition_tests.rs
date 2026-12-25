//! Tests for the ids of terms, equations and entities, which all others give way
//! to.

use super::test_support::{equation, heading, label, section_ids, target_id};
use super::*;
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
    // for one id, one of them defined again, and one written without id
    let nodes = vec![
        heading("Equation 0"),
        label("equation a b"),
        equation("a_b", false),
        equation("a b", false),
        equation("a_b", false),
        equation("raw", true),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let id = |label: &str| anchors.equation(&TargetName::new(label));
    assert_eq!(id("a_b"), Some("equation-a-b"));
    assert_eq!(id("a b"), Some("equation-0"));
    assert_eq!(id("raw"), None);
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
fn test_a_nowrap_equation_takes_no_id() {
    // Given — it is written without one.
    let nodes = vec![heading("Equation euler"), equation("euler", true)];

    // When / Then
    assert_eq!(section_ids(&nodes), ["equation-euler"]);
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
