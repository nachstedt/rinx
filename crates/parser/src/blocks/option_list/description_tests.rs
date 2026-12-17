//! Tests for reading an option's description: on the marker's line or
//! below it, with continuation lines at their own indent, as docutils'
//! `get_first_known_indented` reads them.

use super::*;
use crate::parse_document;
use rinx_ast::InlineNode;

#[test]
fn test_parse_option_list_description_starts_on_next_line() {
    // Given — no text follows the marker on its own line.
    let input = "--long\n    A long option whose description starts below.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &items[0].description[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text("A long option whose description starts below.".to_string())
            );
        } else {
            panic!("Expected Paragraph, got {:?}", items[0].description[0]);
        }
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_multi_line_description_continuation() {
    // Given — a same-line description that wraps onto a further,
    // aligned line.
    let input = "-o FILE  Write output to FILE,\n         overwriting any existing file.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 1);
        if let Node::Paragraph {
            content: inlines, ..
        } = &items[0].description[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text(
                    "Write output to FILE,\noverwriting any existing file.".to_string()
                )
            );
        } else {
            panic!("Expected Paragraph, got {:?}", items[0].description[0]);
        }
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_multi_paragraph_description() {
    // Given
    let input = "--long  Para 1.\n\n        Para 2.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].description.len(), 2);
        assert!(matches!(items[0].description[0], Node::Paragraph { .. }));
        assert!(matches!(items[0].description[1], Node::Paragraph { .. }));
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

/// The text of each paragraph in the description of `input`'s first
/// option-list item.
fn first_description_paragraphs(input: &str) -> Vec<String> {
    let doc = parse_document("test.rst", input);
    let Node::OptionList { items } = &doc.nodes[0] else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    };
    items[0]
        .description
        .iter()
        .map(|node| match node {
            Node::Paragraph { content, .. } => match content.as_slice() {
                [InlineNode::Text(text)] => text.clone(),
                other => panic!("Expected one text run, got {other:?}"),
            },
            other => panic!("Expected Paragraph, got {other:?}"),
        })
        .collect()
}

#[test]
fn test_first_description_paragraphs_reads_each_paragraph() {
    // Given / When / Then
    assert_eq!(
        first_description_paragraphs("-a  One.\n\n    Two."),
        ["One.", "Two."]
    );
}

#[test]
fn test_parse_option_list_reads_a_continuation_left_of_the_gap_as_the_description() {
    // Given — docutils reads lines after the first at their own indent
    let input = "-a  Desc\n  more";

    // When / Then
    assert_eq!(first_description_paragraphs(input), ["Desc\nmore"]);
    assert_eq!(parse_document("test.rst", input).diagnostics, []);
}

#[test]
fn test_parse_option_list_reads_a_continuation_right_of_the_gap_at_its_own_indent() {
    // Given / When / Then
    assert_eq!(
        first_description_paragraphs("-a  Desc\n      more"),
        ["Desc\nmore"]
    );
}

#[test]
fn test_parse_option_list_reads_a_later_paragraph_left_of_the_gap() {
    // Given / When / Then
    assert_eq!(
        first_description_paragraphs("-a  Desc\n\n  Para.\n-b  B"),
        ["Desc", "Para."]
    );
}

#[test]
fn test_parse_option_list_reads_a_description_below_a_blank_line() {
    // Given / When / Then
    assert_eq!(
        first_description_paragraphs("--long\n\n    Desc."),
        ["Desc."]
    );
}

#[test]
fn test_parse_option_list_places_a_continuation_where_it_was_written() {
    // Given
    let input = "-a  Desc\n  more\n";

    // When
    let (doc, map) = crate::parse_placed("test.rst", input);

    // Then — from the gap on the marker line to the end of `  more`
    let Node::OptionList { items } = &doc.nodes[0] else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    };
    let span = items[0].description[0]
        .block()
        .and_then(|id| map.block_lines(id))
        .expect("the description paragraph records its lines");
    assert_eq!((span.start.line, span.start.column), (1, 5));
    assert_eq!((span.end.line, span.end.column), (2, 7));
}

#[test]
fn test_collect_description_reads_the_gap_line_and_its_continuation_at_their_own_columns() {
    // Given
    let lines = ["-a  Desc", "  more", "", "  Para.", "", "-b  B"];

    // When
    let description = collect_description(&lines, 0, 0, Some(4));

    // Then — trailing blank lines are consumed but not kept
    assert_eq!(
        description,
        Some(Description {
            lines: vec!["Desc".into(), "more".into(), String::new(), "Para.".into()],
            first_line: 0,
            first_line_column: Some(4),
            indent: 2,
            end: 5,
        })
    );
}

#[test]
fn test_collect_description_keeps_the_gap_column_when_nothing_follows() {
    // Given
    let lines = ["-a  Desc", "Para."];

    // When
    let description = collect_description(&lines, 0, 0, Some(4));

    // Then
    assert_eq!(
        description,
        Some(Description {
            lines: vec!["Desc".into()],
            first_line: 0,
            first_line_column: Some(4),
            indent: 4,
            end: 1,
        })
    );
}

#[test]
fn test_collect_description_skips_blank_lines_above_a_description_below_the_marker() {
    // Given
    let lines = ["--long", "", "    Desc.", "Next."];

    // When
    let description = collect_description(&lines, 0, 0, None);

    // Then
    assert_eq!(
        description,
        Some(Description {
            lines: vec!["Desc.".into()],
            first_line: 2,
            first_line_column: None,
            indent: 4,
            end: 3,
        })
    );
}

#[test]
fn test_collect_description_finds_none_for_a_marker_with_no_text() {
    // Given / When / Then
    assert_eq!(
        collect_description(&["--long", "", "Para."], 0, 0, None),
        None
    );
}
