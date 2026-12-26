//! Tests, through a whole parse, of the field lists a document holds: the
//! leading one, read as its metadata, and any other, shown as text for want
//! of support but ending where docutils ends it.

use crate::{ParseCtx, parse, parse_document};
use rinx_ast::{DiagnosticCode, Document, Node};

/// The codes `doc` reports, each with its line.
fn reported(doc: &Document) -> Vec<(DiagnosticCode, u32)> {
    doc.diagnostics
        .iter()
        .map(|d| (d.code, d.span.expect("positioned").start.line))
        .collect()
}

/// The metadata of `doc` as pairs.
fn metadata(doc: &Document) -> Vec<(&str, &str)> {
    doc.metadata
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_str()))
        .collect()
}

#[test]
fn test_leading_field_with_its_body_below_is_metadata() {
    // Given
    let input = ":a:\n   x\n:b: y\n\nText.";

    // When
    let doc = parse_document("test.rst", input);

    // Then — only the text is left to show
    assert_eq!(metadata(&doc), [("a", "x"), ("b", "y")]);
    assert!(matches!(doc.nodes[..], [Node::Paragraph { .. }]));
    assert_eq!(reported(&doc), []);
}

#[test]
fn test_leading_fields_go_on_across_blank_lines() {
    // Given
    let input = ":a: x\n     y\n\n   z\n\n:orphan:\n\nTitle\n=====";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(metadata(&doc), [("a", "x\n  y\n\nz"), ("orphan", "")]);
    assert!(matches!(doc.nodes[..], [Node::Heading { .. }]));
    assert_eq!(reported(&doc), []);
}

#[test]
fn test_leading_fields_directly_above_a_title_are_reported() {
    // Given / When
    let doc = parse_document("test.rst", "\n:orphan:\nTitle\n=====\n\nText");

    // Then — the title is kept
    assert_eq!(metadata(&doc), [("orphan", "")]);
    assert!(matches!(
        doc.nodes[..],
        [Node::Heading { .. }, Node::Paragraph { .. }]
    ));
    assert_eq!(reported(&doc), [(DiagnosticCode::ListFieldNoBlankLine, 2)]);
}

#[test]
fn test_leading_abstract_and_dedication_stay_on_the_page() {
    // Given — the two fields docutils shows, among ones it does not
    let input = ":a: x\n:Abstract:\n   *Long\n\n   text*\n:dedication: To you\n:orphan:\n\nText.";

    // When
    let doc = parse_document("test.rst", input);

    // Then — above the document's own text, positioned where written
    assert!(doc.metadata.contains_key("orphan"));
    assert!(matches!(
        doc.nodes[..],
        [
            Node::DefinitionList { .. },
            Node::Paragraph { .. },
            Node::Paragraph { .. }
        ]
    ));
    assert_eq!(reported(&doc)[0], (DiagnosticCode::EmphasisUnclosed, 3));
}

#[test]
fn test_field_above_an_underline_is_no_title() {
    // Given — after text, and as the document's first line
    for input in ["text\n\n:b: y\n=====\n\nmore", ":b: y\n=====\n\nmore"] {
        // When
        let doc = parse_document("test.rst", input);

        // Then — the adornment is a block of its own, a transition
        let [.., above, Node::Paragraph { .. }] = &doc.nodes[..] else {
            panic!("expected text at the end: {:?}", doc.nodes);
        };
        assert!(matches!(above, Node::Transition { .. }), "{:?}", doc.nodes);
        assert_eq!(
            reported(&doc)[0].0,
            DiagnosticCode::ListFieldNoBlankLine,
            "for {input:?}"
        );
    }
}

#[test]
fn test_field_list_ends_at_the_first_unindented_line() {
    // Given / When / Then — a field shown as a paragraph, one shown as a
    // definition list, and the two below each other
    for (fields, line) in [
        (":a: x", 3),
        (":a: x\n   y", 4),
        (":a:\n   x", 4),
        (":a:\n   x\n:b: y", 5),
    ] {
        for next in ["Text.", "- a", ".. c", "Term\n   a"] {
            let doc = parse_document("test.rst", &format!("Text.\n\n{fields}\n{next}"));
            let alone = parse_document("test.rst", &format!("Text.\n\n{fields}\n\n{next}"));

            assert_eq!(
                reported(&doc),
                [(DiagnosticCode::ListFieldNoBlankLine, line)],
                "for {fields:?} above {next:?}"
            );
            assert_eq!(doc.nodes.len(), alone.nodes.len());
            assert_eq!(reported(&alone), []);
        }
    }
}

#[test]
fn test_field_list_that_goes_on_or_ends_cleanly_is_not_reported() {
    // Given / When / Then
    for input in [
        "Text.\n\n:a: x\n:b:\n   y\n:c: z",
        "Text.\n\n:a:\n   x\n\n:b: y\n\nText.",
        "Text.\n\n:a: x",
        ".. note::\n\n   :a: x\n\nText.",
        ":a: x",
        ":a:\n   x",
    ] {
        let doc = parse_document("test.rst", input);
        assert_eq!(reported(&doc), [], "for {input:?}");
    }
}

/// `above`, then a blank line and a leading field list with text below it.
fn above_fields(above: &str) -> String {
    format!("{above}\n\n:orphan:\n:a: b\n   c\n\nText.")
}

#[test]
fn test_fields_below_blocks_the_reader_never_sees_are_metadata() {
    // Given — what docutils' `DocInfo` transform passes over
    for above in [
        ".. A licence header.",
        "..\n   A licence\n\n   header.\n\n.. Another",
        "..",
        ".. noqa: toctree.orphan-document",
        ".. _label:",
        ".. _uri: https://example.com",
        "__ https://example.com",
        ".. |name| replace:: text",
        ".. index:: term",
        ".. role:: custom",
        ".. default-role:: math",
        ".. sectnum::",
        ".. py:module:: m",
        ".. py:currentmodule:: m",
        ".. c:namespace:: n",
        ".. program:: p",
        ".. testsetup::\n\n   x = 1",
        ".. raw:: html\n\n   <b>",
        ".. meta::\n   :description: x",
    ] {
        // When
        let doc = parse_document("test.rst", &above_fields(above));

        // Then
        assert_eq!(
            metadata(&doc),
            [("a", "b\nc"), ("orphan", "")],
            "for {above:?}"
        );
        let paragraphs = doc
            .nodes
            .iter()
            .filter(|node| matches!(node, Node::Paragraph { .. }))
            .count();
        assert_eq!(paragraphs, 1, "for {above:?}: {:?}", doc.nodes);
    }
}

#[test]
fn test_fields_below_content_are_no_metadata() {
    // Given / When / Then — a title among it, which Sphinx does not promote
    for above in [
        "Title\n=====",
        "Text.",
        ".. note:: x",
        ".. contents::",
        ".. highlight:: c",
        ".. toctree::\n   :hidden:",
        ".. py:module:: m\n\n   Text.",
        ".. only:: html\n\n   Text.",
        "   :b: quoted",
        "* :b: x",
        ".. note::\n\n   :b: x",
        ".. comment\n\nText.",
    ] {
        let doc = parse_document("test.rst", &above_fields(above));
        assert_eq!(metadata(&doc), [], "for {above:?}");
    }
}

#[test]
fn test_only_the_first_field_list_is_metadata() {
    // Given
    let input = ":a: x\n\n.. comment\n\n:orphan:\n\nText.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(metadata(&doc), [("a", "x")]);
    assert_eq!(doc.nodes.len(), 3);
}

#[test]
fn test_fields_below_a_comment_are_reported_where_written() {
    // Given — an unclosed emphasis in an abstract, and a title directly below
    let input = ".. comment\n\n:orphan:\n:abstract: *x\nTitle\n=====";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(
        reported(&doc),
        [
            (DiagnosticCode::ListFieldNoBlankLine, 4),
            (DiagnosticCode::EmphasisUnclosed, 4)
        ]
    );
    assert!(matches!(
        doc.nodes[..],
        [Node::Comment, Node::Paragraph { .. }, Node::Heading { .. }]
    ));
}

#[test]
fn test_noqa_above_the_fields_covers_them_and_no_more() {
    // Given
    let input = ".. noqa: list.field-no-blank-line\n\n:orphan:\nTitle\n=====\n\n:b: x\nText";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let kept = rinx_ast::retain_reportable(&doc.diagnostics, &doc.suppressions);
    assert!(doc.metadata.contains_key("orphan"));
    assert_eq!(
        kept.map(|d| d.span.expect("positioned").start.line)
            .collect::<Vec<_>>(),
        [7]
    );
}

#[test]
fn test_a_library_left_out_of_the_search_marks_each_document() {
    // Given
    let config = crate::load_parser_config("search = false\n").expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let left_out = |path: &str, text: &str, ctx: &ParseCtx<'_>| {
        parse(path, text, ctx).document.is_left_out_of_search()
    };

    // When / Then
    for (path, text) in [
        ("a.rst", "Text."),
        ("a.md", "---\norphan: true\n---\nText."),
    ] {
        assert!(left_out(path, text, &ctx), "{path}");
        assert!(!left_out(path, text, &ParseCtx::default()), "{path}");
    }
}
