//! Tests for reading an option list's markers: the flags, their synonyms
//! and the forms an argument is written in.

use super::*;
use crate::parse_document;
use rinx_ast::InlineNode;

#[test]
fn test_detect_option_marker_rejects_a_bullet_item() {
    // Given / When / Then — "- text" has a space right after the bullet
    // char, so it is not a valid short option (no alphanumeric follows).
    assert!(detect_option_marker("- text").is_none());
}

#[test]
fn test_detect_option_marker_rejects_a_plain_paragraph() {
    // Given / When / Then
    assert!(detect_option_marker("Just a sentence.").is_none());
}

#[test]
fn test_parse_option_list_single_short_flag_no_argument() {
    // Given
    let input = "-h  Show this help message.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    assert_eq!(doc.nodes.len(), 1);
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].options.len(), 1);
        assert_eq!(items[0].options[0].flag, "-h");
        assert!(items[0].options[0].argument.is_none());
        if let Node::Paragraph {
            content: inlines, ..
        } = &items[0].description[0]
        {
            assert_eq!(
                inlines[0],
                InlineNode::Text("Show this help message.".to_string())
            );
        } else {
            panic!("Expected Paragraph, got {:?}", items[0].description[0]);
        }
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_multiple_synonyms_comma_separated() {
    // Given
    let input = "-v, --verbose  Increase verbosity.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items[0].options.len(), 2);
        assert_eq!(items[0].options[0].flag, "-v");
        assert_eq!(items[0].options[1].flag, "--verbose");
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_space_delimited_argument() {
    // Given
    let input = "-o FILE  Write output to FILE.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        let arg = items[0].options[0]
            .argument
            .as_ref()
            .expect("expected an argument");
        assert_eq!(arg.text, "FILE");
        assert_eq!(arg.delimiter, OptionArgumentDelimiter::Space);
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_equals_delimited_argument() {
    // Given
    let input = "--output=FILE  Write output to FILE.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        let arg = items[0].options[0]
            .argument
            .as_ref()
            .expect("expected an argument");
        assert_eq!(items[0].options[0].flag, "--output");
        assert_eq!(arg.text, "FILE");
        assert_eq!(arg.delimiter, OptionArgumentDelimiter::Equals);
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_adjacent_short_argument() {
    // Given
    let input = "-oFILE  Write output to FILE.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items[0].options[0].flag, "-o");
        let arg = items[0].options[0]
            .argument
            .as_ref()
            .expect("expected an argument");
        assert_eq!(arg.text, "FILE");
        assert_eq!(arg.delimiter, OptionArgumentDelimiter::Adjacent);
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_bracketed_argument_with_embedded_space() {
    // Given
    let input = "-o <value1 value2>  A bracketed placeholder.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        let arg = items[0].options[0]
            .argument
            .as_ref()
            .expect("expected an argument");
        assert_eq!(arg.text, "<value1 value2>");
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}

#[test]
fn test_parse_option_list_dos_and_plus_markers() {
    // Given
    let input = "/Wall  Enable all warnings.\n+x  Old GNU-style option.";

    // When
    let doc = parse_document("test.rst", input);

    // Then
    if let Node::OptionList { items } = &doc.nodes[0] {
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].options[0].flag, "/Wall");
        assert_eq!(items[1].options[0].flag, "+x");
    } else {
        panic!("Expected OptionList, got {:?}", doc.nodes[0]);
    }
}
