//! What an included file adds to the document, and how it is placed and reported.

use rinx_ast::{DiagnosticCode, Directive, Domain, FileId, InlineNode, Node};

use crate::context::ParseCtx;

use super::test_support::{FakeFiles, codes, paragraphs, parse_document, parse_source_map};

#[test]
fn test_an_included_paragraph_becomes_a_node_of_the_including_document() {
    // Given
    let document = parse_document(
        &[("shared.rst", "From the fragment.\n")],
        "Before.\n\n.. include:: shared.rst\n\nAfter.\n",
    );

    // Then — spliced in place, not wrapped in a container
    assert_eq!(
        paragraphs(&document.nodes),
        vec![
            "Before.".to_string(),
            "From the fragment.".to_string(),
            "After.".to_string()
        ]
    );
    assert!(document.diagnostics.is_empty());
}

#[test]
fn test_an_included_block_keeps_the_lines_it_was_written_on_in_its_file() {
    // Given
    let loader = FakeFiles::with(&[("shared.rst", "\n\nFrom the fragment.\n")]);
    let ctx = ParseCtx::new(Domain::Py, &loader);

    // When
    let parsed = crate::parse("guide.rst", "Before.\n\n.. include:: shared.rst\n", &ctx);

    // Then — its own line of its own file, not the include's marker
    let spliced = &parsed.document.nodes[1];
    let lines = spliced
        .block()
        .and_then(|id| parsed.source_map.block_lines(id))
        .expect("the spliced paragraph is placed");
    assert_eq!(lines.start.line, 3);
    assert!(lines.file.is_some(), "{lines:?}");
}

#[test]
fn test_an_included_block_is_a_suppression_site_in_its_file() {
    // Given / When
    let map = parse_source_map(
        &[("shared.rst", "\n\nFrom the fragment.\n")],
        "Before.\n\n.. include:: shared.rst\n",
    );

    // Then — a `.. noqa:` covering it is written in the fragment
    let in_fragment: Vec<u32> = map
        .suppression_sites()
        .iter()
        .filter(|site| site.block.file.is_some())
        .map(|site| site.block.start.line)
        .collect();
    assert_eq!(in_fragment, [3]);
}

#[test]
fn test_a_role_defined_in_a_fragment_applies_after_the_include() {
    // Given a fragment defining a role, as docutils would apply it
    let document = parse_document(
        &[("roles.rst", ".. role:: py(code)\n   :language: python\n")],
        ".. include:: roles.rst\n\nCall :py:`f()`.\n",
    );

    // Then — the including document sees the role
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    let Node::Paragraph {
        content: inline, ..
    } = &document.nodes[0]
    else {
        panic!("expected a paragraph, got {:?}", document.nodes);
    };
    assert!(
        matches!(&inline[1], InlineNode::Code { text, .. } if text == "f()"),
        "{inline:?}"
    );
}

#[test]
fn test_a_title_in_a_fragment_included_at_top_level_is_allowed() {
    // Given — the splice is transparent, so the fragment's title is the
    // document's own
    let document = parse_document(
        &[("part.rst", "Part Title\n==========\n\nText.\n")],
        ".. include:: part.rst\n",
    );

    // Then
    assert_eq!(codes(&document), Vec::new());
    assert!(matches!(document.nodes[0], Node::Heading { level: 1, .. }));
}

#[test]
fn test_a_title_in_a_fragment_included_inside_a_note_is_unexpected() {
    // Given — a fragment takes the permission of where it is included
    let document = parse_document(
        &[("part.rst", "Part Title\n==========\n")],
        ".. note::\n\n   .. include:: part.rst\n",
    );

    // Then
    assert_eq!(codes(&document), vec![DiagnosticCode::HeadingUnexpected]);
}

#[test]
fn test_a_default_role_chosen_in_a_fragment_applies_after_the_include() {
    // Given a fragment choosing a default role, as docutils would apply it
    let document = parse_document(
        &[("roles.rst", ".. default-role:: sub\n")],
        ".. include:: roles.rst\n\nH\\ `2`\\ O\n",
    );

    // Then — the including document reads bare text with it
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    let Node::Paragraph {
        content: inline, ..
    } = &document.nodes[0]
    else {
        panic!("expected a paragraph, got {:?}", document.nodes);
    };
    assert!(
        matches!(&inline[1], InlineNode::Script { text, .. } if text == "2"),
        "{inline:?}"
    );
}

#[test]
fn test_an_included_file_contributes_several_nodes() {
    // Given a fragment with two paragraphs
    let document = parse_document(
        &[("shared.rst", "One.\n\nTwo.\n")],
        ".. include:: shared.rst\n",
    );

    // Then — both, side by side at the top level
    assert_eq!(
        paragraphs(&document.nodes),
        vec!["One.".to_string(), "Two.".to_string()]
    );
}

#[test]
fn test_an_included_heading_joins_the_documents_own_section_structure() {
    // Given a fragment holding a section
    let document = parse_document(
        &[("shared.rst", "Section\n=======\n\nBody.\n")],
        "Title\n=====\n\n.. include:: shared.rst\n",
    );

    // Then — the fragment's heading takes its level from the document's
    // own section levels, which is what makes transclusion transparent
    let levels: Vec<u8> = document
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::Heading { level, .. } => Some(*level),
            _ => None,
        })
        .collect();
    assert_eq!(levels, vec![1, 1]);
}

#[test]
fn test_the_included_file_is_recorded_on_the_document() {
    // Given
    let document = parse_document(&[("shared.rst", "Text.\n")], ".. include:: shared.rst\n");

    // Then — the table a span's `FileId` indexes
    assert_eq!(document.source_files, vec!["shared.rst".to_string()]);
}

#[test]
fn test_a_file_included_twice_is_recorded_once() {
    // Given
    let document = parse_document(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n\n.. include:: shared.rst\n",
    );

    // Then — one entry, so spans in the two copies agree on their file
    assert_eq!(document.source_files, vec!["shared.rst".to_string()]);
}

#[test]
fn test_a_diagnostic_from_inside_a_fragment_names_that_fragment() {
    // Given a fragment whose second line is a broken grid table
    let document = parse_document(
        &[("shared.rst", "Text.\n\n+---+\n")],
        "Before.\n\n.. include:: shared.rst\n",
    );

    // Then — the span points into the fragment, not into `guide.rst`
    let diagnostic = document
        .diagnostics
        .first()
        .expect("the malformed table should be reported");
    let span = diagnostic.span.expect("a positioned diagnostic");
    assert_eq!(span.file, Some(FileId::new(0)));
    assert_eq!(document.span_path(Some(span)), Some("shared.rst"));
}

#[test]
fn test_an_unreadable_file_is_reported_on_the_directives_line() {
    // Given / When
    let document = parse_document(&[], "Text.\n\n.. include:: nope.rst\n\nAfter.\n");

    // Then — the marker line, not the blank line below it
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");
    assert_eq!(span.start.line, 3);
}

#[test]
fn test_syntax_inside_a_fragment_is_recorded_in_the_fragments_file() {
    // Given a fragment holding a directive
    let map = parse_source_map(
        &[("shared.rst", ".. note::\n\n   Text.\n")],
        "Intro.\n\n.. include:: shared.rst\n",
    );

    // Then — the include's own block in the document, the note's in the
    // fragment
    let files: Vec<(Option<FileId>, u32)> = map
        .syntax
        .blocks
        .iter()
        .map(|block| (block.lines.file, block.lines.start.line))
        .collect();
    assert_eq!(files, vec![(None, 3), (Some(FileId::new(0)), 1)]);
}

#[test]
fn test_each_include_of_a_file_records_its_own_site() {
    // Given the same fragment included on lines 1 and 3
    let map = parse_source_map(
        &[("shared.rst", "Text.\n")],
        ".. include:: shared.rst\n\n.. include:: shared.rst\n",
    );

    // Then — two sites, one file
    let lines: Vec<(Option<u32>, FileId)> = map
        .include_sites
        .iter()
        .map(|site| (site.directive.map(|span| span.start.line), site.file))
        .collect();
    assert_eq!(
        lines,
        vec![(Some(1), FileId::new(0)), (Some(3), FileId::new(0))]
    );
}

#[test]
fn test_a_nested_include_site_is_written_in_its_fragment() {
    // Given
    let map = parse_source_map(
        &[
            ("outer.rst", "Text.\n\n.. include:: inner.rst\n"),
            ("inner.rst", "Inner.\n"),
        ],
        ".. include:: outer.rst\n",
    );

    // Then — the inner directive is on line 3 of `outer.rst`
    let inner = map.include_sites[1];
    let span = inner.directive.expect("a positioned directive");
    assert_eq!((span.file, span.start.line), (Some(FileId::new(0)), 3));
    assert_eq!(inner.file, FileId::new(1));
}

#[test]
fn test_a_diagnostic_from_the_document_itself_carries_no_file() {
    // Given a document that includes something and also has its own fault
    let document = parse_document(
        &[("shared.rst", "Fine.\n")],
        ".. include:: shared.rst\n\n+---+\n",
    );

    // Then — `None` still means "this document"
    let diagnostic = document
        .diagnostics
        .first()
        .expect("the malformed table should be reported");
    assert_eq!(diagnostic.span.expect("a positioned diagnostic").file, None);
    assert_eq!(document.span_path(diagnostic.span), Some("guide.rst"));
}

#[test]
fn test_a_missing_argument_is_reported() {
    // Given / When
    let document = parse_document(&[], ".. include::\n");

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::DirectiveMissingArgument]
    );
}

#[test]
fn test_an_unreadable_file_is_reported_and_degrades_the_directive() {
    // Given — what an undeclared `parse_data` entry looks like
    let document = parse_document(&[], ".. include:: nowhere.rst\n");

    // Then
    assert_eq!(
        codes(&document),
        vec![DiagnosticCode::IncludeFileUnreadable]
    );
    assert!(matches!(
        document.nodes.first(),
        Some(Node::Directive {
            directive: Directive::Malformed { .. },
            ..
        })
    ));
}

#[test]
fn test_a_nested_include_is_spliced_too() {
    // Given a fragment that includes a fragment
    let document = parse_document(
        &[
            ("outer.rst", "Outer.\n\n.. include:: inner.rst\n"),
            ("inner.rst", "Inner.\n"),
        ],
        ".. include:: outer.rst\n",
    );

    // Then
    assert_eq!(
        paragraphs(&document.nodes),
        vec!["Outer.".to_string(), "Inner.".to_string()]
    );
}

#[test]
fn test_a_nested_fragments_diagnostics_name_the_inner_file() {
    // Given a fault two levels down
    let document = parse_document(
        &[
            ("outer.rst", ".. include:: inner.rst\n"),
            ("inner.rst", "+---+\n"),
        ],
        ".. include:: outer.rst\n",
    );

    // Then — the innermost file is the one to open
    let span = document.diagnostics[0]
        .span
        .expect("a positioned diagnostic");
    assert_eq!(document.span_path(Some(span)), Some("inner.rst"));
}
