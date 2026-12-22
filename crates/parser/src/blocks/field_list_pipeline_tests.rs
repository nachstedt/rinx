//! Tests, through a whole parse, of the field lists a document holds: the
//! leading one, read as its metadata, and any other, shown as text for want
//! of support but ending where docutils ends it.

use crate::parse_document;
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
