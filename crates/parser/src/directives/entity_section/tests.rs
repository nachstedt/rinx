use rinx_ast::{Directive, Node};
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};

use crate::context::ParseCtx;

fn schema() -> EntitySchema {
    load_schema(
        r#"
        [[entity_type]]
        name = "req"

          [[entity_type.section]]
          name = "rationale"
        "#,
        &NoReservedNames,
    )
    .unwrap()
}

fn parse(rst: &str) -> rinx_ast::Document {
    let schema = schema();
    let ctx = ParseCtx::with_domain(rinx_ast::Domain::Py).with_schema(&schema);
    crate::parse("d", rst, &ctx).document
}

#[test]
fn test_a_declared_section_is_recognised_inside_its_entity() {
    // Given
    let rst = ".. req::\n\n   .. rationale::\n\n      Because.\n";

    // When
    let doc = parse(rst);

    // Then
    let Some(Node::Directive {
        directive: Directive::Entity(entity),
        ..
    }) = doc.nodes.first()
    else {
        panic!("expected an entity");
    };
    assert_eq!(entity.named_sections("rationale").len(), 1);
}

#[test]
fn test_a_section_outside_an_entity_is_reported_and_kept() {
    // Given — losing its body would turn one mistake into several
    let rst = ".. rationale::\n\n   Because.\n";

    // When
    let doc = parse(rst);

    // Then
    assert!(matches!(
        doc.nodes.first(),
        Some(Node::Directive {
            directive: Directive::EntitySection { .. },
            ..
        })
    ));
    assert_eq!(
        doc.diagnostics[0].code,
        rinx_ast::DiagnosticCode::EntitySectionOutsideEntity
    );
}

#[test]
fn test_a_name_no_type_declares_is_left_to_the_ordinary_chain() {
    // Given — not this module's business
    let rst = ".. not-a-section::\n\n   Body.\n";

    // When
    let doc = parse(rst);

    // Then
    assert!(matches!(
        doc.nodes.first(),
        Some(Node::Directive {
            directive: Directive::Unknown { .. },
            ..
        })
    ));
    assert_eq!(
        doc.diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<rinx_ast::DiagnosticCode>>(),
        vec![rinx_ast::DiagnosticCode::DirectiveUnknown],
    );
}

#[test]
fn test_an_argument_on_a_section_is_diagnosed() {
    // Given — text on the marker line would otherwise vanish
    let rst = ".. req::\n\n   .. rationale:: stray text\n\n      Because.\n";

    // When
    let doc = parse(rst);

    // Then
    assert!(
        doc.diagnostics
            .iter()
            .any(|d| d.code == rinx_ast::DiagnosticCode::EntityMalformedArgument)
    );
}

#[test]
fn test_a_section_name_is_inert_without_a_schema() {
    // Given
    let ctx = ParseCtx::with_domain(rinx_ast::Domain::Py);

    // When
    let doc = crate::parse("d", ".. rationale::\n\n   Because.\n", &ctx).document;

    // Then
    assert!(matches!(
        doc.nodes.first(),
        Some(Node::Directive {
            directive: Directive::Unknown { .. },
            ..
        })
    ));
    assert_eq!(
        doc.diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<rinx_ast::DiagnosticCode>>(),
        vec![rinx_ast::DiagnosticCode::DirectiveUnknown],
    );
}

#[test]
fn test_a_section_loses_no_text_left_of_its_first_line() {
    // Given — the second line's text starts where the first is indented
    let rst = ".. rationale::\n\n       Quoted.\n\n     Because.\n";

    // When
    let doc = parse(rst);

    // Then
    let Some(Node::Directive {
        directive: Directive::EntitySection { body, .. },
        ..
    }) = doc.nodes.first()
    else {
        panic!("expected a section");
    };
    let [Node::BlockQuote { .. }, Node::Paragraph { content, .. }] = body.as_slice() else {
        panic!("expected a quote and a paragraph, found {body:?}");
    };
    assert_eq!(content, &[rinx_ast::InlineNode::Text("Because.".into())]);
}
