//! Tests that [`super::analyze`] indexes what is written in every container
//! the document tree has — a block quote, an option list's description, a
//! glossary definition — exactly as it indexes the same construct written at
//! the top level.

use super::*;
use crate::test_support::{names_mut, names_of};
use rinx_ast::{
    DescriptionFlags, DocumentAnchors, DomainObjectBody, GlossaryEntry, GlossaryTerm, InlineNode,
    NonEmptyVector, ObjectName, ObjectType, OptionListItem, OptionSpec, PyObjectType, TermName,
};

/// A `.. py:data:: name` with no body.
fn py_data(name: &str) -> Node {
    Node::directive(Directive::DomainObject {
        object: DomainObjectBody::PyData {
            flags: DescriptionFlags::default(),
            module: None,
            signatures: NonEmptyVector::new(name.to_string(), vec![]),
            type_: None,
            value: None,
            body: vec![],
        },
    })
}

fn block_quote(content: Vec<Node>) -> Node {
    Node::BlockQuote {
        content,
        attribution: None,
        block: None,
        classes: Vec::new(),
    }
}

/// Where `index` records the `py:data` object `name` as defined.
fn py_data_document<'a>(index: &'a ProjectIndex, name: &str) -> Option<&'a String> {
    names_of(index)
        .domain_objects
        .get(&ObjectName::new(name))?
        .get(&ObjectType::Py(PyObjectType::Data))
}

#[test]
fn test_analyze_indexes_a_domain_object_inside_a_block_quote() {
    // Given
    let doc = Document::new(
        "page.rst".to_string(),
        vec![block_quote(vec![py_data("QUOTED")])],
    );

    // When
    let index = analyze(&doc);

    // Then
    assert_eq!(
        py_data_document(&index, "QUOTED"),
        Some(&"page.rst".to_string())
    );
}

#[test]
fn test_analyze_indexes_a_domain_object_inside_an_option_description() {
    // Given
    let doc = Document::new(
        "page.rst".to_string(),
        vec![Node::OptionList {
            items: vec![OptionListItem {
                options: vec![OptionSpec {
                    flag: "-a".to_string(),
                    argument: None,
                }],
                description: vec![py_data("IN_OPTION")],
                block: None,
            }],
        }],
    );

    // When
    let index = analyze(&doc);

    // Then
    assert_eq!(
        py_data_document(&index, "IN_OPTION"),
        Some(&"page.rst".to_string())
    );
}

#[test]
fn test_analyze_indexes_a_domain_object_inside_a_glossary_definition() {
    // Given
    let doc = Document::new(
        "page.rst".to_string(),
        vec![Node::directive(Directive::Glossary {
            entries: vec![GlossaryEntry {
                terms: vec![GlossaryTerm::unplaced("term")],
                definition: vec![py_data("IN_GLOSSARY")],
            }],
            sorted: false,
        })],
    );

    // When
    let index = analyze(&doc);

    // Then — the term and the object it defines are both indexed.
    assert!(
        names_of(&index)
            .glossary_terms
            .contains_key(&TermName::new("term"))
    );
    assert_eq!(
        py_data_document(&index, "IN_GLOSSARY"),
        Some(&"page.rst".to_string())
    );
}

#[test]
fn test_analyze_records_the_index_entries_of_an_index_directive_inside_a_block_quote() {
    // Given
    let doc = Document::new(
        "page.rst".to_string(),
        vec![block_quote(vec![Node::directive(Directive::Index {
            entries: vec![IndexEntry::Term {
                primary: "quoted".to_string(),
                subentry: None,
                main: false,
            }],
            id: "index-0".to_string(),
        })])],
    );

    // When
    let index = analyze(&doc);

    // Then
    assert_eq!(index.genindex_entries.len(), 1);
    assert_eq!(index.genindex_entries[0].primary, "quoted");
    assert_eq!(index.genindex_entries[0].anchor, "index-0");
}

#[test]
fn test_analyze_records_the_title_of_a_figure_labelled_inside_a_block_quote() {
    // Given
    let mut figure = rinx_ast::Figure::new(rinx_ast::ImageOptions::new(rinx_ast::AssetUri::new(
        "logo.png",
    )));
    figure.caption = Some(vec![InlineNode::Text("The logo".to_string())]);
    let doc = Document::new(
        "page.rst".to_string(),
        vec![block_quote(vec![
            Node::Target {
                name: TargetName::new("logo").into(),
                destination: None,
                block: None,
            },
            Node::directive(Directive::Figure(Box::new(figure))),
        ])],
    );

    // When
    let index = analyze(&doc);

    // Then
    assert_eq!(
        names_of(&index).target_titles.get(&TargetName::new("logo")),
        Some(&"The logo".to_string())
    );
}

#[test]
fn test_analyze_records_a_toctree_inside_a_block_quote() {
    // Given
    let toctree = rinx_ast::Toctree::default();
    let doc = Document::new(
        "index.rst".to_string(),
        vec![block_quote(vec![Node::directive(Directive::Toctree(
            toctree.clone(),
        ))])],
    );

    // When
    let index = analyze(&doc);

    // Then
    assert_eq!(
        index.toctrees["index.rst"],
        vec![rinx_index::DocumentToctree {
            toctree,
            place: rinx_index::ToctreePlace {
                parent: rinx_index::ToctreeParent::Page,
                sections_before: 0,
            },
        }]
    );
}

#[test]
fn test_index_node_records_what_a_node_itself_defines() {
    // Given
    let nodes = vec![py_data("OWN")];
    let scopes = DocumentScopes::of(&nodes);
    let mut index = ProjectIndex::default();
    let mut names = DefinedNames::default();
    let mut spans = DefinitionSpans::new(None);

    // When
    index_node(
        &nodes[0],
        "page.rst",
        &mut index,
        &mut names,
        &mut spans,
        &scopes,
        &DocumentAnchors::of(&nodes),
    );
    *names_mut(&mut index) = names;

    // Then
    assert_eq!(
        py_data_document(&index, "OWN"),
        Some(&"page.rst".to_string())
    );
}

#[test]
fn test_index_node_leaves_a_containers_children_to_index_nodes() {
    // Given
    let nodes = vec![block_quote(vec![py_data("NESTED")])];
    let scopes = DocumentScopes::of(&nodes);
    let mut index = ProjectIndex::default();
    let mut names = DefinedNames::default();
    let mut spans = DefinitionSpans::new(None);

    // When
    index_node(
        &nodes[0],
        "page.rst",
        &mut index,
        &mut names,
        &mut spans,
        &scopes,
        &DocumentAnchors::of(&nodes),
    );

    // Then
    assert!(names.domain_objects.is_empty());
}
