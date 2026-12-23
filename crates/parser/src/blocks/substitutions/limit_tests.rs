//! How deep definitions may use each other and how much they may add up to.

use rinx_ast::{AssetUri, ImageOptions, SubstitutionDefinition};

use super::test_support::{reference, replace_def, unicode_def};
use super::*;

/// `|a0|` in a paragraph, and `links` definitions each holding a
/// reference to the next, the last of them text.
fn substitution_chain(links: usize) -> Vec<Node> {
    let mut nodes = vec![Node::paragraph(vec![reference("a0")])];
    nodes.extend((1..links).map(|next| {
        replace_def(
            &format!("a{}", next - 1),
            vec![reference(&format!("a{next}"))],
        )
    }));
    nodes.push(replace_def(
        &format!("a{}", links - 1),
        vec![InlineNode::Text("end".to_string())],
    ));
    nodes
}

#[test]
fn test_resolves_a_chain_as_long_as_the_limit_and_reports_a_longer_one() {
    // Given
    for (links, expected, codes) in [
        (MAX_NESTING, "end".to_string(), vec![]),
        (
            MAX_NESTING + 1,
            format!("|a{MAX_NESTING}|"),
            vec![DiagnosticCode::SubstitutionDepthExceeded],
        ),
        // Enough to overflow the stack, were it followed.
        (
            50_000,
            format!("|a{MAX_NESTING}|"),
            vec![DiagnosticCode::SubstitutionDepthExceeded],
        ),
    ] {
        let mut nodes = substitution_chain(links);
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes[..], &mut diagnostics);

        // Then
        assert_eq!(
            nodes[0],
            Node::paragraph(vec![InlineNode::Text(expected)]),
            "{links}"
        );
        let reported: Vec<_> = diagnostics.entries().iter().map(|d| d.code).collect();
        assert!(reported.starts_with(&codes), "{links}: {reported:?}");
        assert_eq!(reported.is_empty(), codes.is_empty(), "{links}");
    }
}

/// `|a0|` in a paragraph, and `levels` definitions each using the next
/// one twice, the last of them `end`: 2^`levels` copies of it.
fn doubling_definitions(levels: usize, end: Node) -> Vec<Node> {
    let mut nodes = vec![Node::paragraph(vec![reference("a0")])];
    nodes.extend((0..levels).map(|level| {
        let next = reference(&format!("a{}", level + 1));
        replace_def(&format!("a{level}"), vec![next.clone(), next])
    }));
    nodes.push(end);
    nodes
}

fn paragraph_content(node: &Node) -> &[InlineNode] {
    let Node::Paragraph { content, .. } = node else {
        panic!("expected a paragraph");
    };
    content
}

#[test]
fn test_reports_definitions_that_multiply_and_shows_what_was_not_replaced() {
    // Given — text, an empty text and an image, whose nodes count too
    let levels = 30;
    let end = format!("a{levels}");
    let image = SubstitutionDefinition {
        name: end.clone(),
        kind: SubstitutionKind::Image(Box::new(ImageOptions::new(AssetUri::new("a.png")))),
        span: None,
    };
    for end in [
        replace_def(&end, vec![InlineNode::Text("end".to_string())]),
        unicode_def(&end, "", TrimSides::default()),
        Node::directive(Directive::SubstitutionDefinition(image)),
    ] {
        let mut nodes = doubling_definitions(levels, end);
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        let content = paragraph_content(&nodes[0]);
        assert!(serialized_size(content) <= 16 * 1024 * 1024);
        assert!(content.iter().any(|node| matches!(
            node,
            InlineNode::Text(text) if text.starts_with("|a")
        )));
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics
                .entries()
                .iter()
                .all(|d| d.code == DiagnosticCode::SubstitutionTotalExceeded)
        );
    }
}

#[test]
fn test_resolves_definitions_that_multiply_within_the_limit() {
    // Given
    let end = replace_def("a10", vec![InlineNode::Text("end".to_string())]);
    let mut nodes = doubling_definitions(10, end);
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    let expected = vec![InlineNode::Text("end".to_string()); 1024];
    assert_eq!(paragraph_content(&nodes[0]), expected);
    assert!(diagnostics.is_empty());
}

#[test]
fn test_counts_the_uses_all_over_a_document_together() {
    // Given — a definition of 6 MiB used in three paragraphs, and a small one
    let large = "x".repeat(6 * 1024 * 1024);
    let mut nodes = vec![
        replace_def("large", vec![InlineNode::Text(large.clone())]),
        replace_def("small", vec![InlineNode::Text("small".to_string())]),
        Node::paragraph(vec![reference("large")]),
        Node::paragraph(vec![reference("large")]),
        Node::paragraph(vec![reference("large")]),
        Node::paragraph(vec![reference("small")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then — only the use that does not fit is refused
    let shown: Vec<_> = nodes[2..].iter().flat_map(paragraph_content).collect();
    assert_eq!(
        shown,
        [
            &InlineNode::Text(large.clone()),
            &InlineNode::Text(large),
            &InlineNode::Text("|large|".to_string()),
            &InlineNode::Text("small".to_string()),
        ]
    );
    let reported: Vec<_> = diagnostics.entries().iter().map(|d| d.code).collect();
    assert_eq!(reported, [DiagnosticCode::SubstitutionTotalExceeded]);
}

#[test]
fn test_serialized_size_is_the_length_of_the_json() {
    // Given
    let nodes = vec![InlineNode::Text("é\"".to_string()), reference("a")];

    // When
    let size = serialized_size(&nodes);

    // Then
    assert_eq!(size, serde_json::to_string(&nodes).unwrap().len());
}
