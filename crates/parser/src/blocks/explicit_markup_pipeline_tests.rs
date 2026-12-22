//! Whole parses of explicit markup docutils reads or refuses with a warning,
//! which must not vanish as a comment.

use crate::parse_document;
use rinx_ast::{DiagnosticCode, Directive, Document, InlineNode, Node};

/// The codes `document` reports.
fn codes(document: &Document) -> Vec<DiagnosticCode> {
    document.diagnostics.iter().map(|d| d.code).collect()
}

/// The text of the last paragraph of `document`.
fn last_text(document: &Document) -> &[InlineNode] {
    match document.nodes.last() {
        Some(Node::Paragraph { content, .. }) => content,
        other => panic!("expected a paragraph, got {other:?}"),
    }
}

#[test]
fn test_a_malformed_substitution_definition_stays_visible_and_is_reported_once() {
    // Given
    for definition in [
        ".. |name| some text",
        ".. |a::b| text",
        ".. |name|",
        ".. |name",
        ".. |name | replace:: x",
        "..  |name| text",
        ".. |name| text\n   more",
    ] {
        // When
        let document = parse_document("test.rst", &format!("{definition}\n\nEnd.\n"));

        // Then
        assert_eq!(
            codes(&document),
            [DiagnosticCode::SubstitutionMalformed],
            "{definition}"
        );
        assert!(
            matches!(&document.nodes[..], [Node::Directive {
                directive: Directive::MalformedSubstitutionDefinition { source, .. },
                ..
            }, Node::Paragraph { .. }] if source == definition),
            "{:?}",
            document.nodes
        );
    }
}

#[test]
fn test_a_substitution_definition_may_wrap_or_be_spaced_as_docutils_allows() {
    // Given
    for definition in [
        "..  |a name| replace:: x",
        ".. |a name|\n   replace:: x",
        ".. |a\n   name| replace:: x",
        ".. |a  name| replace::\n\n   x",
    ] {
        // When
        let document = parse_document("test.rst", &format!("{definition}\n\n|a name|\n"));

        // Then
        assert_eq!(codes(&document), [], "{definition}");
        assert_eq!(
            last_text(&document),
            [InlineNode::Text("x".to_string())],
            "{definition}"
        );
    }
}

#[test]
fn test_a_substitution_reference_may_space_the_name_differently() {
    // When
    let document = parse_document("test.rst", ".. |a b| replace:: x\n\n|a  b|\n");

    // Then
    assert_eq!(codes(&document), []);
    assert_eq!(last_text(&document), [InlineNode::Text("x".to_string())]);
}

#[test]
fn test_a_target_after_several_spaces_is_a_target() {
    // When — an external, an internal and an anonymous one
    let document = parse_document(
        "test.rst",
        "..  _w: https://example.org/w\n\n..   _in:\n\n..  __: https://example.org/a\n",
    );

    // Then
    assert_eq!(codes(&document), []);
    assert!(
        matches!(&document.nodes[..], [
            Node::Target { name: w, destination: Some(_), .. },
            Node::Target { name: internal, destination: None, .. },
            Node::AnonymousTarget { .. },
        ] if w.value().as_str() == "w" && internal.value().as_str() == "in"),
        "{:?}",
        document.nodes
    );
}

#[test]
fn test_a_malformed_target_after_several_spaces_is_reported() {
    // When
    let document = parse_document("test.rst", "..  _w\n");

    // Then
    assert_eq!(codes(&document), [DiagnosticCode::TargetMalformed]);
}
