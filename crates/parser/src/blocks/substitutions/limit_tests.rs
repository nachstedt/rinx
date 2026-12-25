//! How deep definitions may use each other and how much they may add up to.

use rinx_ast::{AssetUri, ImageOptions, MAX_INLINE_NESTING, SubstitutionDefinition};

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

/// `core` with `levels` emphases around it.
fn emphasized(core: InlineNode, levels: usize) -> InlineNode {
    (0..levels).fold(core, |content, _| InlineNode::Emphasis(vec![content]))
}

/// `|d0|` in `around` emphases in a paragraph, and `links` definitions, each
/// holding a reference to the next in `levels` emphases, the last of them
/// `core`.
fn emphasized_chain(around: usize, links: usize, levels: usize) -> Vec<Node> {
    let mut nodes = vec![Node::paragraph(vec![emphasized(reference("d0"), around)])];
    nodes.extend((0..links).map(|link| {
        let next = if link + 1 == links {
            InlineNode::Text("core".to_string())
        } else {
            reference(&format!("d{}", link + 1))
        };
        replace_def(&format!("d{link}"), vec![emphasized(next, levels)])
    }));
    nodes
}

/// How many emphases `content` holds, all inside each other in these tests.
fn emphases(content: &[InlineNode]) -> usize {
    rinx_ast::inline_nodes(content)
        .filter(|node| matches!(node, InlineNode::Emphasis(_)))
        .count()
}

/// The codes of what was reported, in order.
fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
    diagnostics.entries().iter().map(|d| d.code).collect()
}

#[test]
fn test_a_chain_of_definitions_nests_its_markup_no_deeper_than_the_limit() {
    // Given — a chain short enough, but nesting four emphases too many
    let mut nodes = emphasized_chain(0, 12, 2);
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then — reported once, not for each definition that loses some
    let content = paragraph_content(&nodes[0]);
    assert_eq!(emphases(content), MAX_INLINE_NESTING);
    assert_eq!(rinx_ast::inline_plain_text(content), "core");
    assert_eq!(codes(&diagnostics), [DiagnosticCode::InlineDepthExceeded]);
}

#[test]
fn test_every_reference_to_a_chain_nesting_too_deeply_is_reported() {
    // Given — the same definition twice, and one that is within the limit
    let mut nodes = emphasized_chain(0, 12, 2);
    nodes.push(Node::paragraph(vec![reference("d0"), reference("d8")]));
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        codes(&diagnostics),
        [DiagnosticCode::InlineDepthExceeded; 2]
    );
}

#[test]
fn test_a_definition_keeps_the_markup_there_is_room_for_at_each_reference() {
    // Given — the deep reference comes first
    let mut nodes = emphasized_chain(MAX_INLINE_NESTING - 1, 1, 3);
    nodes.push(Node::paragraph(vec![reference("d0")]));
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    let at = |node: usize| emphases(paragraph_content(&nodes[node]));
    assert_eq!(at(0), MAX_INLINE_NESTING);
    assert_eq!(at(2), 3);
    assert_eq!(codes(&diagnostics), [DiagnosticCode::InlineDepthExceeded]);
}

#[test]
fn test_the_markup_around_a_reference_counts_towards_the_length_of_a_chain() {
    // Given
    for (links, reported) in [
        (MAX_NESTING - 5, vec![]),
        (
            MAX_NESTING - 4,
            vec![DiagnosticCode::SubstitutionDepthExceeded],
        ),
    ] {
        let mut nodes = emphasized_chain(5, links, 0);
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(codes(&diagnostics), reported, "{links}");
    }
}

#[test]
fn test_the_deepest_markup_in_the_longest_chain_needs_no_more_than_half_a_stack() {
    // Given — as much of both as a text and a chain may have. Were each
    // definition followed as deep as a text, this took 1.4 MiB.
    let mut nodes = emphasized_chain(MAX_INLINE_NESTING, MAX_NESTING, MAX_INLINE_NESTING);
    nodes.push(Node::paragraph(vec![reference("d0")]));

    // When — on half of what a language server's worker thread has. One that
    // is too small aborts the test process.
    let (nodes, diagnostics) = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let mut diagnostics = Diagnostics::default();
            resolve_substitutions(&mut nodes, &mut diagnostics);
            (nodes, diagnostics)
        })
        .expect("a thread")
        .join()
        .expect("both are resolved");

    // Then
    let first = paragraph_content(&nodes[0]);
    let unreplaced = format!("|d{}|", MAX_NESTING - MAX_INLINE_NESTING);
    assert_eq!(emphases(first), MAX_INLINE_NESTING);
    assert_eq!(rinx_ast::inline_plain_text(first), unreplaced);
    let last = paragraph_content(nodes.last().expect("the paragraph pushed"));
    assert_eq!(emphases(last), MAX_INLINE_NESTING);
    assert_eq!(
        codes(&diagnostics),
        [
            DiagnosticCode::SubstitutionDepthExceeded,
            DiagnosticCode::InlineDepthExceeded,
            DiagnosticCode::InlineDepthExceeded,
        ]
    );
}
