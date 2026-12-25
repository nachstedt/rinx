//! Tests, through a whole parse, that every construct with an indented body
//! takes the body's indentation from the least indented of its lines, as
//! docutils does, whichever line comes first.

use crate::{parse_document, parse_placed};
use rinx_ast::{DiagnosticCode, Directive, InlineNode, LineBlockItem, Node};

/// The structure of `nodes`: a paragraph or literal block as its text, a
/// block quote as `quote(…)`.
fn outline(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .map(|node| match node {
            Node::Paragraph { content, .. } => inline_text(content),
            Node::LiteralBlock { content, .. } => format!("literal({content})"),
            Node::BlockQuote {
                content,
                attribution,
                ..
            } => match attribution {
                Some(by) => format!(
                    "quote({} -- {})",
                    outline(content).join(" | "),
                    inline_text(by)
                ),
                None => format!("quote({})", outline(content).join(" | ")),
            },
            Node::BulletList { items, .. } | Node::EnumeratedList { items, .. } => {
                let items: Vec<String> = items
                    .iter()
                    .map(|i| outline(&i.nodes).join(" | "))
                    .collect();
                format!("list({})", items.join(" / "))
            }
            Node::DefinitionList { items, .. } => {
                let items: Vec<String> = items
                    .iter()
                    .map(|i| outline(&i.definition).join(" | "))
                    .collect();
                format!("definitions({})", items.join(" / "))
            }
            other => panic!("unexpected node {other:?}"),
        })
        .collect()
}

/// `content`'s text, which must be plain.
fn inline_text(content: &[InlineNode]) -> String {
    content
        .iter()
        .map(|inline| match inline {
            InlineNode::Text(text) => text.as_str(),
            other => panic!("unexpected inline {other:?}"),
        })
        .collect()
}

/// The outline of `input` and the codes it reports.
fn read(input: &str) -> (Vec<String>, Vec<DiagnosticCode>) {
    let doc = parse_document("test.rst", input);
    let codes = doc.diagnostics.iter().map(|d| d.code).collect();
    (outline(&doc.nodes), codes)
}

#[test]
fn test_bare_bullet_reads_a_body_at_any_indentation() {
    // Given / When / Then — docutils' `list_item`
    for input in ["-\n     body", "-\n body", "-\n\n     body", "-\n  body"] {
        assert_eq!(
            read(input),
            (vec!["list(body)".into()], vec![]),
            "for {input:?}"
        );
    }
}

#[test]
fn test_bare_marker_dedents_its_body_by_the_least_indented_line() {
    // Given / When / Then
    for marker in ["-", "1."] {
        let input = format!("{marker}\n     a\n\n   b");
        assert_eq!(
            read(&input),
            (vec!["list(quote(a) | b)".into()], vec![]),
            "for {marker:?}"
        );
    }
}

#[test]
fn test_item_with_text_beside_its_marker_ends_at_a_line_left_of_the_text() {
    // Given / When / Then — there the indentation is known
    assert_eq!(
        read("-   a\n\n  b"),
        (vec!["list(a)".into(), "quote(b)".into()], vec![])
    );
}

#[test]
fn test_definition_keeps_a_line_left_of_its_first() {
    // Given / When / Then
    assert_eq!(
        read("Term\n     a\n   b"),
        (
            vec!["definitions(quote(a) | b)".into()],
            vec![DiagnosticCode::BlockQuoteUnindentNoBlankLine]
        )
    );
}

#[test]
fn test_block_quote_keeps_a_line_left_of_its_first() {
    // Given / When / Then
    assert_eq!(
        read("     a\n\n   b"),
        (vec!["quote(quote(a) | b)".into()], vec![])
    );
}

#[test]
fn test_block_quote_takes_an_attribution_left_of_its_first_line() {
    // Given / When / Then
    assert_eq!(
        read("     a\n\n   -- Me"),
        (vec!["quote(quote(a) -- Me)".into()], vec![])
    );
}

#[test]
fn test_literal_block_keeps_a_line_left_of_its_first() {
    // Given / When / Then
    assert_eq!(
        read("::\n\n     a\n   b\n\nEnd."),
        (vec!["literal(  a\nb)".into(), "End.".into()], vec![])
    );
}

#[test]
fn test_line_block_line_continues_at_any_indentation() {
    // Given / When / Then — left of its text, right of it, and below a bare `|`
    for (input, text) in [
        ("| a\n b", "a\nb"),
        ("| a\n     b", "a\nb"),
        ("|\n    b", "b"),
    ] {
        let doc = parse_document("test.rst", input);
        let [Node::LineBlock { items, .. }] = doc.nodes.as_slice() else {
            panic!("expected a line block, found {:?}", doc.nodes);
        };
        assert_eq!(
            items,
            &[LineBlockItem::Line(vec![InlineNode::Text(text.into())])],
            "for {input:?}"
        );
        assert_eq!(doc.diagnostics, [], "for {input:?}");
    }
}

#[test]
fn test_glossary_definition_loses_no_text_left_of_its_first_line() {
    // Given
    let input = ".. glossary::\n\n   term\n       a\n\n     bcd";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let Node::Directive { directive, .. } = &doc.nodes[0] else {
        panic!("expected a directive, found {:?}", doc.nodes[0]);
    };
    let Directive::Glossary { entries, .. } = directive else {
        panic!("expected a glossary, found {directive:?}");
    };
    assert_eq!(outline(&entries[0].definition), ["quote(a)", "bcd"]);
}

#[test]
fn test_body_below_a_bare_bullet_is_placed_where_it_was_written() {
    // Given / When
    let (doc, map) = parse_placed("test.rst", "-\n\n     body");

    // Then
    let Node::BulletList { items, .. } = &doc.nodes[0] else {
        panic!("expected a bullet list, found {:?}", doc.nodes[0]);
    };
    let span = items[0].nodes[0]
        .block()
        .and_then(|id| map.block_lines(id))
        .expect("the paragraph records its lines");
    assert_eq!((span.start.line, span.start.column), (3, 6));
}

#[test]
fn test_definition_list_ending_without_a_blank_line_is_reported() {
    // Given / When / Then — whatever follows directly: text, a list, explicit
    // markup, a field
    for next in ["Text.", "- a", ".. c", ":field: a", ">>> a"] {
        let doc = parse_document("test.rst", &format!("Term\n   a\n{next}"));
        let reported: Vec<_> = doc
            .diagnostics
            .iter()
            .map(|d| (d.code, d.span.map(|span| span.start.line)))
            .collect();
        assert_eq!(
            reported,
            [(DiagnosticCode::ListDefinitionNoBlankLine, Some(2))],
            "for {next:?}"
        );
    }
}

#[test]
fn test_definition_list_that_goes_on_or_ends_cleanly_is_not_reported() {
    // Given / When / Then — a further term, a blank line, the end, and fields,
    // which only look like one
    for input in [
        "Term\n   a\nTerm\n   b",
        "Term\n   a\n\nText.",
        "Term\n   a",
        "Text.\n\n:a:\n   x\n:b: y",
    ] {
        let doc = parse_document("test.rst", input);
        assert_eq!(doc.diagnostics, [], "for {input:?}");
    }
}
