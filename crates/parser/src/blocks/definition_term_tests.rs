//! End-to-end `parse()` tests for which lines may be a definition-list term.
//!
//! docutils reads only *text* as a term: `DefinitionList` disables every
//! transition of `Body` but `text`, so a line opening any other block ends the
//! list, and `Body` itself starts a list only at a line it reads as text. Each
//! expected structure below is what docutils 0.23 gives, unless it says so.

use crate::parse_document;
use rinx_ast::{Directive, Node};

/// The shape of each node of `nodes`, a definition list with its item count.
fn shapes(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .map(|node| match node {
            Node::DefinitionList { items, .. } => format!("terms:{}", items.len()),
            Node::Paragraph { .. } => "paragraph".to_string(),
            Node::Heading { .. } => "heading".to_string(),
            Node::BulletList { .. } => "bullets".to_string(),
            Node::EnumeratedList { .. } => "enumerated".to_string(),
            Node::OptionList { .. } => "options".to_string(),
            Node::LineBlock { .. } => "lines".to_string(),
            Node::DoctestBlock { .. } => "doctest".to_string(),
            Node::Table { .. } => "table".to_string(),
            Node::Comment => "comment".to_string(),
            Node::Target { .. } => "target".to_string(),
            Node::AnonymousTarget { .. } => "anonymous-target".to_string(),
            Node::Directive { .. } => "directive".to_string(),
            _ => "other".to_string(),
        })
        .collect()
}

/// The shapes `input` parses into at the top level.
fn document_shapes(input: &str) -> Vec<String> {
    shapes(&parse_document("test.rst", input).nodes)
}

/// Asserts that `block`, written after a definition both with and without a
/// blank line in between, ends the list and parses into `expected`.
fn assert_ends_the_list(block: &str, expected: &[&str]) {
    for gap in ["\n", "\n\n"] {
        let input = format!("Term\n   Definition.{gap}{block}\n\nLast.");
        let mut all = vec!["terms:1"];
        all.extend(expected);
        all.push("paragraph");
        assert_eq!(document_shapes(&input), all, "for {input:?}");
    }
}

#[test]
fn test_shapes_names_a_definition_list_with_its_item_count() {
    // Given / When / Then
    assert_eq!(
        document_shapes("A\n   a\n\nB\n   b\n\nText."),
        ["terms:2", "paragraph"]
    );
}

#[test]
fn test_parse_ends_a_definition_list_at_a_directive_and_reads_it() {
    // Given — CPython's `re.rst`: index entries between two definitions
    let input = "``?``\n   Matches 0 or 1.\n\n.. index::\n   single: *?; in regular expressions\n\n``*?``\n   Lazy.";

    // When
    let doc = parse_document("test.rst", input);

    // Then — the directive is read between two lists, and its entry's `*?`
    // is not inline markup
    assert_eq!(shapes(&doc.nodes), ["terms:1", "directive", "terms:1"]);
    assert!(matches!(
        &doc.nodes[1],
        Node::Directive {
            directive: Directive::Index { .. },
            ..
        }
    ));
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
}

#[test]
fn test_parse_ends_a_definition_list_at_every_kind_of_explicit_markup() {
    assert_ends_the_list(".. note::\n   body", &["directive"]);
    assert_ends_the_list(".. a comment\n   body", &["comment"]);
    assert_ends_the_list("..\n   body", &["comment"]);
    assert_ends_the_list(".. _label:", &["target"]);
    assert_ends_the_list(".. _label:\n   https://example.org", &["target"]);
    assert_ends_the_list(".. __:\n   https://example.org", &["anonymous-target"]);
    assert_ends_the_list(".. |s| replace::\n   text", &["directive"]);
}

#[test]
fn test_parse_ends_a_definition_list_at_another_list() {
    assert_ends_the_list("- item\n     more", &["bullets"]);
    assert_ends_the_list("1. item\n   more", &["enumerated"]);
    assert_ends_the_list("-a  description\n    more", &["options"]);
    assert_ends_the_list("--long\n   description", &["options"]);
}

#[test]
fn test_parse_ends_a_definition_list_at_a_line_block_or_doctest() {
    assert_ends_the_list("| line\n  continued", &["lines"]);
    assert_ends_the_list(">>> f()\n   output", &["doctest"]);
}

#[test]
fn test_parse_ends_a_definition_list_at_an_overlined_title() {
    // Given — the overline sits above an inset title, the shape of a term
    // above its definition
    assert_ends_the_list("=======\n Title\n=======", &["heading"]);
    assert_ends_the_list("==\n T\n==", &["heading"]);
}

#[test]
fn test_parse_starts_a_new_definition_list_at_a_marker_that_turns_out_text() {
    // Given — a run too short for an overline and a malformed roman numeral,
    // which docutils tries as markup first and then reads as text
    assert_ends_the_list("...\n   body", &["terms:1"]);
    assert_ends_the_list("::\n   body", &["terms:1"]);
    assert_ends_the_list("iiii. x\n   body", &["terms:1"]);
}

#[test]
fn test_parse_keeps_fields_and_terms_in_separate_definition_lists() {
    // Given — field lists are not supported, so each run of fields is shown
    // as a definition list where docutils has one field list
    assert_ends_the_list(":a: x\n   body\n:b:\n   body", &["terms:2"]);
    assert_ends_the_list(":a:\n   body\n\nTerm\n   body", &["terms:1", "terms:1"]);
}

#[test]
fn test_parse_continues_a_definition_list_at_text_that_resembles_a_marker() {
    // Given — no blank after the marker, or a role rather than a field
    for term in [
        "..x",
        "... x",
        "__init__",
        "-Wall x y",
        "1.5",
        "|x| y",
        ">>>x",
        ":func:`f`",
        "``*``",
    ] {
        let input = format!("Term\n   Definition.\n\n{term}\n   body");

        // When / Then
        assert_eq!(document_shapes(&input), ["terms:2"], "for {term:?}");
    }
}

#[test]
fn test_parse_reads_a_doctest_with_indented_output_as_a_doctest() {
    // Given — the shape of a term above its definition, starting a block
    // When / Then
    assert_eq!(
        document_shapes(">>> f()\n    1\n\nText."),
        ["doctest", "paragraph"]
    );
}

#[test]
fn test_parse_shows_a_refused_marker_above_indented_text_as_a_paragraph() {
    // Given — lines docutils never reads as text, refused by the construct
    // they open. docutils drops most of them with an error;
    // here they stay visible, but not as a term.
    for line in [".. _malformed", "========", "===  ==="] {
        let input = format!("Intro.\n\n{line}\n   body\n\nText.");

        // When / Then
        assert_eq!(
            document_shapes(&input),
            ["paragraph", "paragraph", "paragraph"],
            "for {line:?}"
        );
    }

    // Then — a grid table ends at an indented line even when it is refused
    assert_eq!(
        document_shapes("Intro.\n\n+---+---+\n   body\n\nText."),
        ["paragraph", "paragraph", "other", "paragraph"]
    );
}

#[test]
fn test_parse_ends_a_definition_list_nested_in_a_list_item() {
    // Given
    let input = "- Term\n     Definition.\n\n  .. note::\n     body";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    let Node::BulletList { items, .. } = &doc.nodes[0] else {
        panic!("expected a bullet list, found {:?}", doc.nodes[0]);
    };
    assert_eq!(shapes(&items[0].nodes), ["terms:1", "directive"]);
}
