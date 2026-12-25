//! Files shown as `:literal:` or `:code:` rather than parsed.

use std::num::NonZeroU32;

use rinx_ast::{CodeLanguage, DiagnosticCode, Directive, Node};

use super::test_support::{
    code_block_content, codes, first_code_block, paragraphs, parse_document, parse_source_map,
    shown_with,
};

#[test]
fn test_a_literal_include_records_no_site() {
    // Given / When — nothing in a verbatim include is parsed
    let map = parse_source_map(
        &[("shared.rst", ".. foo::\n")],
        ".. include:: shared.rst\n   :literal:\n",
    );

    // Then
    assert_eq!(map.include_sites, Vec::new());
}

#[test]
fn test_a_literal_include_shows_the_rest_of_the_marker_lines() {
    // Given
    let files = [("f.rst", ".. BEGIN\n\nText.\n\n.. END\n")];

    // When
    let literal = parse_document(
        &files,
        ".. include:: f.rst\n   :literal:\n   :start-after: BEGIN\n   :end-before: END\n",
    );
    let code = parse_document(
        &files,
        ".. include:: f.rst\n   :code: rst\n   :start-after: BEGIN\n   :end-before: END\n",
    );

    // Then as docutils, whose highlighter drops leading blank lines
    assert_eq!(first_code_block(&literal).content, "\n\nText.\n\n.. ");
    assert_eq!(first_code_block(&code).content, "Text.\n\n.. ");
}

#[test]
fn test_a_literal_include_shows_the_text_verbatim() {
    // Given a fragment whose markup should not be interpreted
    let document = parse_document(
        &[("shared.rst", "*not emphasis*\n")],
        ".. include:: shared.rst\n   :literal:\n",
    );

    // Then — one code block, not a parsed paragraph
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    assert_eq!(block.content, "*not emphasis*");
}

#[test]
fn test_a_code_include_names_the_language_it_was_given() {
    // Given / When
    let document = parse_document(
        &[("example.py", "x = 1\n")],
        ".. include:: example.py\n   :code: python\n",
    );

    // Then
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    assert_eq!(block.language, CodeLanguage::parse("python"));
}

#[test]
fn test_number_lines_on_a_literal_include_asks_for_line_numbers() {
    // Given / When
    let document = parse_document(
        &[("shared.rst", "text\n")],
        ".. include:: shared.rst\n   :literal:\n   :number-lines:\n",
    );

    // Then
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    assert!(block.linenos);
}

#[test]
fn test_number_lines_gives_the_first_line_shown_its_number() {
    // Given a file shown either way, whole or in part
    for shown in [
        "   :literal:\n",
        "   :code:\n",
        "   :code: python\n",
        "   :literal:\n   :start-line: 1\n",
        "   :literal:\n   :start-after: one\n",
    ] {
        // When
        let (block, codes) = shown_with(&format!("{shown}   :number-lines: 5\n"));

        // Then — counted from the number written, not from the file's lines
        assert_eq!(codes, vec![], "{shown}");
        assert!(block.linenos, "{shown}");
        assert_eq!(block.lineno_start, NonZeroU32::new(5), "{shown}");
    }
}

#[test]
fn test_number_lines_without_a_value_names_no_first_number() {
    // Given / When
    let (block, codes) = shown_with("   :code: python\n   :number-lines:\n");

    // Then
    assert_eq!(codes, vec![]);
    assert!(block.linenos);
    assert_eq!(block.lineno_start, None);
}

#[test]
fn test_number_lines_that_is_no_positive_integer_is_reported() {
    for value in ["five", "0", "-3", "1.5"] {
        // Given / When
        let (block, codes) = shown_with(&format!("   :literal:\n   :number-lines: {value}\n"));

        // Then — as on a `.. code::`, and the file is still shown
        assert_eq!(
            codes,
            vec![DiagnosticCode::CodeBlockInvalidInteger],
            "{value}"
        );
        assert!(!block.linenos, "{value}");
        assert_eq!(block.content, "one\ntwo\nthree", "{value}");
    }
}

#[test]
fn test_number_lines_on_a_parsed_include_is_checked_but_changes_nothing() {
    // Given / When
    let parse = |value: &str| {
        parse_document(
            &[("shared.rst", "Text.\n")],
            &format!(".. include:: shared.rst\n   :number-lines: {value}\n"),
        )
    };
    let (valid, invalid) = (parse("5"), parse("five"));

    // Then
    assert_eq!(codes(&valid), vec![]);
    assert_eq!(
        codes(&invalid),
        vec![DiagnosticCode::CodeBlockInvalidInteger]
    );
    for document in [valid, invalid] {
        assert_eq!(paragraphs(&document.nodes), vec!["Text.".to_string()]);
    }
}

#[test]
fn test_a_literal_include_expands_the_tabs_of_its_selection() {
    // Given / When
    let document = parse_document(
        &[("tab.rst", "BE\tGIN\na\tb\nE\tND\n")],
        ".. include:: tab.rst\n   :literal:\n   :tab-width: 4\n   \
         :start-after: GIN\n   :end-before: ND\n",
    );

    // Then
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    assert_eq!(block.content, "\na   b\nE   ");
}

#[test]
fn test_a_shown_file_keeps_its_tabs_only_under_a_negative_width() {
    for option in [":literal:", ":code: text"] {
        for (width, expected) in [
            ("", "a       b"),
            ("   :tab-width: 0\n", "ab"),
            ("   :tab-width: -1\n", "a\tb"),
        ] {
            // Given / When
            let document = parse_document(
                &[("tab.txt", "a\tb\n")],
                &format!(".. include:: tab.txt\n   {option}\n{width}"),
            );

            // Then
            assert_eq!(code_block_content(&document), expected);
        }
    }
}

#[test]
fn test_literal_wins_over_code_which_is_reported() {
    // Given / When
    let document = parse_document(
        &[("f.py", "\nx = 1\n")],
        ".. include:: f.py\n   :code: python\n   :literal:\n",
    );

    // Then as in docutils, which keeps the blank line and highlights nothing
    let block = first_code_block(&document);
    assert_eq!(block.language, CodeLanguage::Inherit);
    assert_eq!(block.content, "\nx = 1");
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::IncludeConflictingOptions]
    );
}

#[test]
fn test_a_literal_include_keeps_a_form_feed() {
    // Given / When
    let document = parse_document(
        &[("page.txt", "One\u{c}page.\n")],
        ".. include:: page.txt\n   :literal:\n",
    );

    // Then docutils converts it only in text it parses
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    assert_eq!(block.content, "One\u{c}page.");
}
