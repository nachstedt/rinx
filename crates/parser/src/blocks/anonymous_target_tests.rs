//! What the block parser reads as an anonymous target, in both of its forms:
//! `.. __: destination` and `__ destination`.

use rinx_ast::{DiagnosticCode, LinkDestination, Node, Position, Span, TargetName, walk_nodes};

use super::dispatch::parse_document;

/// A URI destination of `text`.
fn uri(text: &str) -> LinkDestination {
    LinkDestination::Uri(text.to_string())
}

/// A destination naming the target `name`.
fn alias(name: &str) -> LinkDestination {
    LinkDestination::Name(TargetName::new(name))
}

/// The destination of every anonymous target `input` parses to.
fn anonymous_targets(input: &str) -> Vec<Option<LinkDestination>> {
    let document = parse_document("test.rst", input);
    let mut found = Vec::new();
    walk_nodes(&document.nodes, &mut |node| {
        if let Node::AnonymousTarget { destination, .. } = node {
            found.push(destination.clone());
        }
    });
    found
}

#[test]
fn test_parse_joins_an_anonymous_targets_destination() {
    // Given — both ways to write one
    for marker in [".. __:", "__"] {
        // When / Then
        assert_eq!(
            anonymous_targets(&format!("{marker} https://x.org/\n   path\n")),
            vec![Some(uri("https://x.org/path"))]
        );
        assert_eq!(
            anonymous_targets(&format!("{marker}\n   https://x.org/\n   path\n")),
            vec![Some(uri("https://x.org/path"))]
        );
        assert_eq!(
            anonymous_targets(&format!("{marker} `the other\n   target`_\n")),
            vec![Some(alias("the other target"))]
        );
    }
}

#[test]
fn test_parse_reads_consecutive_short_anonymous_targets() {
    // When / Then
    assert_eq!(
        anonymous_targets("__ https://x.org\n__ other_\n"),
        vec![Some(uri("https://x.org")), Some(alias("other"))]
    );
}

#[test]
fn test_parse_reads_no_short_anonymous_target_without_a_blank_or_inside_a_paragraph() {
    // When / Then
    for input in ["__init__ x\n", "___ x\n", "Text\n__ https://x.org\n"] {
        assert!(anonymous_targets(input).is_empty(), "for {input:?}");
    }
}

#[test]
fn test_parse_reports_an_anonymous_target_without_a_blank_after_its_colon() {
    // When / Then
    assert!(anonymous_targets(".. __:https://x.org\n").is_empty());
    assert_eq!(
        parse_document("test.rst", ".. __:https://x.org\n").diagnostics[0].code,
        DiagnosticCode::TargetMalformed
    );
}

#[test]
fn test_parse_reads_an_anonymous_target_without_a_destination_as_internal() {
    // When / Then — an escape at the end writes no destination either
    for input in [
        ".. __:\n\nText.\n",
        ".. __ :\n\nText.\n",
        ".. __: \\\n\nText.\n",
        "__\n\nText.\n",
        "__  \n\nText.\n",
    ] {
        let document = parse_document("test.rst", input);
        assert!(
            matches!(
                document.nodes.as_slice(),
                [
                    Node::AnonymousTarget {
                        destination: None,
                        ..
                    },
                    Node::Paragraph { .. }
                ]
            ),
            "for {input:?}: {:?}",
            document.nodes
        );
        assert!(document.diagnostics.is_empty(), "for {input:?}");
    }
}

#[test]
fn test_parse_reads_several_internal_anonymous_targets_without_a_duplicate_name() {
    // When
    let input = ".. __:\n\nOne.\n\n.. __:\n\nTwo.\n";

    // Then
    assert_eq!(anonymous_targets(input), vec![None, None]);
    assert!(parse_document("test.rst", input).diagnostics.is_empty());
}

#[test]
fn test_parse_records_the_lines_of_an_anonymous_target() {
    // Given — both forms, one nested and wrapped
    let input = ".. __: install_\n\n.. note::\n\n   __ `the\n      guide`_\n";

    // When
    let (document, map) = crate::parse_placed("test.rst", input);

    // Then
    let mut lines = Vec::new();
    walk_nodes(&document.nodes, &mut |node| {
        if let Node::AnonymousTarget { block, .. } = node {
            lines.push(block.and_then(|id| map.block_lines(id)));
        }
    });
    assert_eq!(
        lines,
        [
            Some(Span::new(Position::new(1, 1), Position::new(1, 16))),
            Some(Span::new(Position::new(5, 4), Position::new(6, 14))),
        ]
    );
}
