//! End-to-end `parse()` tests for a marked line directly above an underline,
//! such as `- Title` over `=======`: docutils tries the bullet, option-list,
//! line-block and doctest markers before it reads a line as text, and only
//! text can carry a section underline. The adornment left behind once the
//! marked block ends is a transition.

use crate::parse_document;
use rinx_ast::{InlineNode, Node};

/// The variant name of each top-level node of `input`, in order.
fn node_kinds(input: &str) -> Vec<&'static str> {
    parse_document("test.rst", input)
        .nodes
        .iter()
        .map(|node| match node {
            Node::Heading { .. } => "Heading",
            Node::Paragraph { .. } => "Paragraph",
            Node::BulletList { .. } => "BulletList",
            Node::EnumeratedList { .. } => "EnumeratedList",
            Node::OptionList { .. } => "OptionList",
            Node::LineBlock { .. } => "LineBlock",
            Node::DoctestBlock { .. } => "DoctestBlock",
            Node::Transition { .. } => "Transition",
            _ => "other",
        })
        .collect()
}

#[test]
fn test_node_kinds_names_each_top_level_node() {
    // Given / When / Then
    assert_eq!(
        node_kinds("Title\n=====\n\nText."),
        ["Heading", "Paragraph"]
    );
}

#[test]
fn test_parse_reads_a_bullet_item_over_an_underline_as_a_list_and_a_transition() {
    // Given / When / Then
    assert_eq!(
        node_kinds("- Title\n=======\n\nNext."),
        ["BulletList", "Transition", "Paragraph"]
    );
}

#[test]
fn test_parse_reads_a_bare_bullet_over_an_underline_as_a_list_and_a_transition() {
    // Given / When / Then
    assert_eq!(
        node_kinds("-\n=======\n\nNext."),
        ["BulletList", "Transition", "Paragraph"]
    );
}

#[test]
fn test_parse_ends_a_longer_bullet_list_at_an_underline_with_a_transition() {
    // Given / When / Then
    assert_eq!(
        node_kinds("- a\n- Title\n=======\n\nNext."),
        ["BulletList", "Transition", "Paragraph"]
    );
}

#[test]
fn test_parse_reads_an_option_item_over_an_underline_as_a_list_and_a_transition() {
    // Given / When / Then
    assert_eq!(
        node_kinds("-a  Description\n===============\n\nNext."),
        ["OptionList", "Transition", "Paragraph"]
    );
}

#[test]
fn test_parse_reads_a_line_block_over_an_underline_as_a_line_block_and_a_transition() {
    // Given / When / Then
    assert_eq!(
        node_kinds("| a\n=======\n\nNext."),
        ["LineBlock", "Transition", "Paragraph"]
    );
}

#[test]
fn test_parse_keeps_an_underline_below_a_doctest_prompt_in_the_doctest_block() {
    // Given / When / Then — a doctest block runs to the next blank line
    assert_eq!(
        node_kinds(">>> x\n=======\n\nNext."),
        ["DoctestBlock", "Paragraph"]
    );
}

#[test]
fn test_parse_keeps_a_marked_line_with_its_underline_inside_a_paragraph() {
    // Given — the marked line is a paragraph's second line, so it opens no
    // block and the paragraph does not end before it
    let input = "Para.\n- Title\n=======\n\nNext.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(
        doc.nodes,
        [
            Node::paragraph(vec![InlineNode::Text(
                "Para.\n- Title\n=======".to_string()
            )]),
            Node::paragraph(vec![InlineNode::Text("Next.".to_string())]),
        ]
    );
}

#[test]
fn test_parse_keeps_an_enumerated_line_over_an_underline_as_a_heading() {
    // Given — docutils refuses `1. Title` as an item when an unindented line
    // follows it, and reads it as a title after all
    // When / Then
    assert_eq!(
        node_kinds("1. Title\n========\n\nNext."),
        ["Heading", "Paragraph"]
    );
}
