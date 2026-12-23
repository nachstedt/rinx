//! Which names a role, a directive and a substitution may have, through the
//! whole parse: docutils' simple names, and nothing else.

use rinx_ast::{DiagnosticCode, Directive, InlineNode, Node};

use crate::parse_document;

/// The inline nodes of the last paragraph of `source`, and every code
/// reported.
fn paragraph(source: &str) -> (Vec<InlineNode>, Vec<DiagnosticCode>) {
    let doc = parse_document("test.rst", source);
    let codes = doc.diagnostics.iter().map(|d| d.code).collect();
    match doc.nodes.into_iter().last() {
        Some(Node::Paragraph { content, .. }) => (content, codes),
        other => panic!("a paragraph, got {other:?}"),
    }
}

#[test]
fn test_a_role_of_any_simple_name_is_reported_when_unknown() {
    // Given
    for name in ["a.b", "é", "2py", "c+1", "x:語"] {
        let source = format!("See :{name}:`x`.");

        // When
        let doc = parse_document("test.rst", &source);

        // Then
        assert!(
            matches!(
                &doc.diagnostics[..],
                [diagnostic] if diagnostic.code == DiagnosticCode::InterpretedUnknownRole
                    && diagnostic.message.contains(&format!("'{name}'"))
            ),
            "{:?}",
            doc.diagnostics
        );
    }
}

#[test]
fn test_a_name_that_is_not_simple_leaves_the_text_to_the_default_role() {
    // Given
    for name in ["s-", "a__b", "a..b"] {
        let source = format!(":{name}:`x`");

        // When
        let (content, codes) = paragraph(&source);

        // Then
        assert_eq!(codes, [], "{source}");
        assert_eq!(
            content.last(),
            Some(&InlineNode::TitleReference("x".to_string())),
            "{source}"
        );
    }
}

#[test]
fn test_a_defined_role_may_have_any_simple_name() {
    // Given
    for name in ["a.b", "é", "2py", "x:y"] {
        for written in [format!(":{name}:`x`"), format!("`x`:{name}:")] {
            let source = format!(".. role:: {name}(code)\n\n{written}\n");

            // When
            let (content, codes) = paragraph(&source);

            // Then
            assert_eq!(codes, [], "{source}");
            assert!(
                matches!(&content[..], [InlineNode::Code { text, .. }] if text == "x"),
                "{content:?}"
            );
        }
    }
}

#[test]
fn test_colons_after_no_directive_name_make_no_directive() {
    // Given
    let source = ".. this comment names std::vector\n   and more\n\n\
                  .. _std::vector: https://example.org/vector\n";

    // When
    let doc = parse_document("test.rst", source);

    // Then
    assert_eq!(doc.diagnostics, []);
    assert!(
        matches!(&doc.nodes[..], [Node::Comment, Node::Target { name, .. }]
            if name.value().as_str() == "std::vector"),
        "{:?}",
        doc.nodes
    );
}

#[test]
fn test_an_unknown_directive_of_any_simple_name_is_reported() {
    // Given
    for name in ["a.b", "é", "x+y"] {
        // When
        let doc = parse_document("test.rst", &format!(".. {name}:: text"));

        // Then
        assert!(
            matches!(
                &doc.nodes[..],
                [Node::Directive { directive: Directive::Unknown { name: read, .. }, .. }]
                    if read == name
            ),
            "{:?}",
            doc.nodes
        );
    }
}

#[test]
fn test_a_substitutions_name_may_hold_colons_and_bars() {
    // Given
    for name in ["std::vector", "a|b", "::"] {
        let source = format!(".. |{name}| replace:: text\n\n|{name}|\n");

        // When
        let (content, codes) = paragraph(&source);

        // Then
        assert_eq!(codes, [], "{source}");
        assert_eq!(content, [InlineNode::Text("text".to_string())], "{source}");
    }
}

#[test]
fn test_a_mistyped_directive_name_is_reported_with_the_name_it_was_meant_for() {
    // Given
    for (written, meant) in [
        ("code block", "code-block"),
        ("code_block", "code-block"),
        ("py: function", "py:function"),
        ("note-", "note"),
    ] {
        // When
        let doc = parse_document("test.rst", &format!(".. {written}:: x\n\n   body\n"));

        // Then
        assert_eq!(doc.diagnostics.len(), 1, "{:?}", doc.diagnostics);
        assert_eq!(doc.diagnostics[0].code, DiagnosticCode::DirectiveUnknown);
        assert_eq!(
            doc.diagnostics[0].message,
            format!("unknown directive type '{written}'; did you mean '{meant}'?")
        );
        assert!(
            matches!(
                &doc.nodes[..],
                [Node::Directive { directive: Directive::Unknown { name, body, .. }, .. }]
                    if name == written && body.trim() == "body"
            ),
            "{:?}",
            doc.nodes
        );
    }
}

#[test]
fn test_prose_and_commented_out_markup_stay_comments() {
    // Given
    for line in [
        ".. For example::",
        ".. .. index:: single: x",
        ".. | a:: x",
        ".. see std::vector",
        ".. The code block:: below",
    ] {
        // When
        let doc = parse_document("test.rst", line);

        // Then
        assert_eq!(doc.diagnostics, [], "{line}");
        assert_eq!(doc.nodes, [Node::Comment], "{line}");
    }
}
