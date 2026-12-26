//! Which references resolve to what, and which are reported.

use rinx_ast::{AssetUri, ImageOptions, SubstitutionDefinition};

use super::test_support::{reference, replace_def, unicode_def};
use super::*;

#[test]
fn test_resolves_a_reference_written_before_its_definition() {
    // Given — the common real-world shape: the definition lives near the
    // bottom of the document, the reference is used throughout it.
    let mut nodes = vec![
        Node::paragraph(vec![reference("release")]),
        replace_def("release", vec![InlineNode::Text("3.13.0".to_string())]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[0],
        Node::paragraph(vec![InlineNode::Text("3.13.0".to_string())])
    );
    assert!(diagnostics.entries().is_empty());
}

#[test]
fn test_resolves_a_reference_used_more_than_once() {
    // Given
    let mut nodes = vec![
        replace_def("x", vec![InlineNode::Text("value".to_string())]),
        Node::paragraph(vec![reference("x")]),
        Node::paragraph(vec![reference("x")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[1],
        Node::paragraph(vec![InlineNode::Text("value".to_string())])
    );
    assert_eq!(
        nodes[2],
        Node::paragraph(vec![InlineNode::Text("value".to_string())])
    );
}

#[test]
fn test_falls_back_case_insensitively() {
    // Given
    let mut nodes = vec![
        replace_def("ReST", vec![InlineNode::Text("reST".to_string())]),
        Node::paragraph(vec![reference("rest")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[1],
        Node::paragraph(vec![InlineNode::Text("reST".to_string())])
    );
    assert!(diagnostics.entries().is_empty());
}

#[test]
fn test_ambiguous_case_insensitive_match_is_left_undefined() {
    // Given — two definitions differing only in case: neither is picked
    // over the other, so a case-insensitive reference resolves to neither
    let mut nodes = vec![
        replace_def("Foo", vec![InlineNode::Text("upper".to_string())]),
        replace_def("foo", vec![InlineNode::Text("lower".to_string())]),
        Node::paragraph(vec![reference("FOO")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[2],
        Node::paragraph(vec![InlineNode::Text("|FOO|".to_string())])
    );
    assert_eq!(
        diagnostics
            .entries()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec![DiagnosticCode::SubstitutionUndefined]
    );
}

#[test]
fn test_reports_an_undefined_reference_and_keeps_the_written_text() {
    // Given
    let mut nodes = vec![Node::paragraph(vec![reference("nope")])];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[0],
        Node::paragraph(vec![InlineNode::Text("|nope|".to_string())])
    );
    assert_eq!(
        diagnostics
            .entries()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec![DiagnosticCode::SubstitutionUndefined]
    );
}

#[test]
fn test_reports_a_duplicate_definition_and_keeps_the_first() {
    // Given
    let mut nodes = vec![
        replace_def("x", vec![InlineNode::Text("first".to_string())]),
        replace_def("x", vec![InlineNode::Text("second".to_string())]),
        Node::paragraph(vec![reference("x")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[2],
        Node::paragraph(vec![InlineNode::Text("first".to_string())])
    );
    assert_eq!(
        diagnostics
            .entries()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec![DiagnosticCode::SubstitutionDuplicateDefinition]
    );
}

#[test]
fn test_reports_a_direct_circular_reference() {
    // Given — `a` refers to itself
    let mut nodes = vec![
        replace_def("a", vec![reference("a")]),
        Node::paragraph(vec![reference("a")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then — degrades instead of overflowing the stack
    assert_eq!(
        diagnostics
            .entries()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec![DiagnosticCode::SubstitutionCircularReference]
    );
}

#[test]
fn test_reports_an_indirect_circular_reference() {
    // Given — `a` refers to `b`, which refers back to `a`
    let mut nodes = vec![
        replace_def("a", vec![reference("b")]),
        replace_def("b", vec![reference("a")]),
        Node::paragraph(vec![reference("a")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        diagnostics
            .entries()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec![DiagnosticCode::SubstitutionCircularReference]
    );
}

#[test]
fn test_resolves_a_chain_of_replace_substitutions() {
    // Given — `a` embeds `b`'s reference, `b` is plain text
    let mut nodes = vec![
        replace_def(
            "a",
            vec![InlineNode::Text("see ".to_string()), reference("b")],
        ),
        replace_def("b", vec![InlineNode::Text("here".to_string())]),
        Node::paragraph(vec![reference("a")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[2],
        Node::paragraph(vec![
            InlineNode::Text("see ".to_string()),
            InlineNode::Text("here".to_string())
        ])
    );
    assert!(diagnostics.entries().is_empty());
}

#[test]
fn test_resolves_an_image_substitution_reference_to_an_inline_image() {
    // Given
    let options = ImageOptions::new(AssetUri::new("logo.png"));
    let mut nodes = vec![
        Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
            name: "logo".to_string(),
            kind: SubstitutionKind::Image(Box::new(options.clone())),
            span: None,
        })),
        Node::paragraph(vec![reference("logo")]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[1],
        Node::paragraph(vec![InlineNode::InlineImage(Box::new(options))])
    );
}

#[test]
fn test_trim_strips_whitespace_on_both_sides_of_the_reference() {
    // Given
    let mut nodes = vec![
        unicode_def(
            "nbsp",
            "\u{a0}",
            TrimSides {
                ltrim: true,
                rtrim: true,
            },
        ),
        Node::paragraph(vec![
            InlineNode::Text("left ".to_string()),
            reference("nbsp"),
            InlineNode::Text(" right".to_string()),
        ]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[1],
        Node::paragraph(vec![
            InlineNode::Text("left".to_string()),
            InlineNode::Text("\u{a0}".to_string()),
            InlineNode::Text("right".to_string())
        ])
    );
}

#[test]
fn test_ltrim_alone_leaves_the_trailing_side_untouched() {
    // Given
    let mut nodes = vec![
        unicode_def(
            "x",
            "X",
            TrimSides {
                ltrim: true,
                rtrim: false,
            },
        ),
        Node::paragraph(vec![
            InlineNode::Text("left ".to_string()),
            reference("x"),
            InlineNode::Text(" right".to_string()),
        ]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[1],
        Node::paragraph(vec![
            InlineNode::Text("left".to_string()),
            InlineNode::Text("X".to_string()),
            InlineNode::Text(" right".to_string())
        ])
    );
}

#[test]
fn test_resolves_a_definition_nested_inside_an_admonition() {
    // Given — a definition need not be top-level
    let mut nodes = vec![Node::directive(Directive::Admonition {
        kind: rinx_ast::AdmonitionKind::Note,
        title: None,
        collapsible: None,
        body: vec![
            replace_def("x", vec![InlineNode::Text("value".to_string())]),
            Node::paragraph(vec![reference("x")]),
        ],
        classes: Vec::new(),
        name: None,
    })];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    let Node::Directive {
        directive: Directive::Admonition { body, .. },
        ..
    } = &nodes[0]
    else {
        panic!("expected an admonition");
    };
    assert_eq!(
        body[1],
        Node::paragraph(vec![InlineNode::Text("value".to_string())])
    );
}

#[test]
fn test_resolves_a_reference_inside_a_heading() {
    // Given
    let mut nodes = vec![
        replace_def("v", vec![InlineNode::Text("2.0".to_string())]),
        Node::Heading {
            slug: None,
            name: None,
            level: 1,
            text: vec![InlineNode::Text("Version ".to_string()), reference("v")],
            block: None,
            classes: Vec::new(),
        },
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    let Node::Heading { text, .. } = &nodes[1] else {
        panic!("expected a heading");
    };
    assert_eq!(
        text,
        &vec![
            InlineNode::Text("Version ".to_string()),
            InlineNode::Text("2.0".to_string())
        ]
    );
}

#[test]
fn test_resolves_a_reference_inside_nested_markup() {
    // Given — a trimming definition acts on the neighbours inside the markup
    let text = |text: &str| InlineNode::Text(text.to_string());
    let trim = TrimSides {
        ltrim: true,
        rtrim: true,
    };
    let mut nodes = vec![
        unicode_def("dash", "-", trim),
        replace_def("bold", vec![InlineNode::Strong(vec![reference("dash")])]),
        Node::paragraph(vec![
            text("a "),
            InlineNode::Emphasis(vec![text("b "), reference("dash"), text(" c")]),
            reference("bold"),
        ]),
    ];
    let mut diagnostics = Diagnostics::default();

    // When
    resolve_substitutions(&mut nodes, &mut diagnostics);

    // Then
    assert_eq!(
        nodes[2],
        Node::paragraph(vec![
            text("a "),
            InlineNode::Emphasis(vec![text("b"), text("-"), text("c")]),
            InlineNode::Strong(vec![text("-")]),
        ])
    );
    assert!(diagnostics.entries().is_empty());
}
