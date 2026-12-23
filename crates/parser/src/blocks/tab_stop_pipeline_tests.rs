//! A document's tabs through the whole parse: read as spaces up to the next
//! multiple of eight columns, as docutils expands them before parsing, while
//! every position still counts the file's own characters.

use rinx_ast::{Directive, Domain, InlineNode, Node, Position, Span};

use super::{parse, parse_document, parse_placed};
use crate::context::{ParseCtx, SplicedText};
use crate::{LoadedFile, ParseFileLoader};

/// Asserts that `tabbed` is read as `spaced`, its expansion.
fn assert_read_alike(tabbed: &str, spaced: &str) {
    assert_eq!(
        parse_document("test.rst", tabbed),
        parse_document("test.rst", spaced),
        "{tabbed:?}"
    );
}

/// The span of `line` from column `start` up to `end`.
fn on_line(line: u32, start: u32, end: u32) -> Span {
    Span::new(Position::new(line, start), Position::new(line, end))
}

#[test]
fn test_a_tab_indents_to_the_next_multiple_of_eight() {
    // When / Then
    assert_read_alike(
        "- a\n\n\tb\n\n        c\n",
        "- a\n\n        b\n\n        c\n",
    );
    assert_read_alike(
        ".. note::\n   a\n\n  \tb\n",
        ".. note::\n   a\n\n        b\n",
    );
}

#[test]
fn test_a_tab_separates_a_marker_from_its_text() {
    // When / Then
    assert_read_alike("1.\ta\n", "1.      a\n");
    assert_read_alike("-\ta\n", "-       a\n");
    assert_read_alike("|\ta\n", "|       a\n");
    assert_read_alike("-x\tAn option.\n", "-x      An option.\n");
    assert_read_alike("..\tnote:: Text.\n", "..      note:: Text.\n");
    assert_read_alike("..\t_a:\n\nText.\n", "..      _a:\n\nText.\n");
    assert_read_alike(":author:\tA\n\nText.\n", ":author:        A\n\nText.\n");
}

#[test]
fn test_a_tab_separates_a_simple_tables_columns() {
    // When / Then
    assert_read_alike(
        "=====\t=====\na\tb\n=====\t=====\n",
        "=====   =====\na       b\n=====   =====\n",
    );
}

#[test]
fn test_a_literal_block_shows_its_tabs_as_spaces() {
    // When / Then
    assert_read_alike(
        "::\n\n\ta\n        b\tc\n",
        "::\n\n        a\n        b       c\n",
    );
    assert_read_alike(
        ".. code-block:: make\n\n   all:\n   \tcc\n",
        ".. code-block:: make\n\n   all:\n        cc\n",
    );
}

#[test]
fn test_a_diagnostic_behind_tabs_counts_the_files_characters() {
    // Given
    let document = parse_document("test.rst", "-\tSee\t|nosub| here.\n");

    // Then
    assert_eq!(document.diagnostics[0].span, Some(on_line(1, 7, 14)));
}

#[test]
fn test_a_diagnostic_behind_tabs_inside_nested_blocks_counts_the_files_characters() {
    // Given a directive's body behind one tab, below leading metadata
    let document = parse_document("test.rst", ":author:\tA\n\n.. note::\n\n\t-\t|nosub|\n");

    // Then
    assert_eq!(document.diagnostics[0].span, Some(on_line(5, 4, 11)));
}

#[test]
fn test_the_source_map_records_a_tabbed_name_where_it_is_written() {
    // Given
    let (_, map) = parse_placed("test.rst", "..\t_install:\n\nText.\n");

    // Then
    let spans: Vec<Span> = map.syntax.tokens.iter().map(|token| token.span).collect();
    assert_eq!(spans, vec![on_line(1, 5, 12)]);
}

/// A loader holding no file, for a parse that reads none.
struct NoFiles;

impl ParseFileLoader for NoFiles {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        Err(path.to_string())
    }
}

#[test]
fn test_a_templated_documents_diagnostic_behind_a_tab_counts_the_files_characters() {
    // Given a tab and a `{{ }}` rendering shorter, both before the reference
    let context = [("release".to_string(), "3.14".to_string())];
    let ctx = ParseCtx::new(Domain::Py, &NoFiles).with_jinja(&context);

    // When
    let document = parse("test.rst", "{{ release }}\tsee |nosub|\n", &ctx).document;

    // Then
    assert_eq!(document.diagnostics[0].span, Some(on_line(1, 19, 26)));
}

#[test]
fn test_a_prologs_tabs_are_kept() {
    // Given — Sphinx only splits `rst_prolog` into lines
    let ctx = ParseCtx::with_domain(Domain::Py).with_prolog(SplicedText {
        name: "prolog.rst",
        text: "a\tb\n",
    });

    // When
    let document = parse("test.rst", "", &ctx).document;

    // Then
    let Some(Node::Paragraph { content, .. }) = document.nodes.first() else {
        panic!("expected a paragraph, got {:?}", document.nodes);
    };
    assert_eq!(*content, vec![InlineNode::Text("a\tb".to_string())]);
}

/// The number of columns and of header rows of the data table `source` holds.
fn table_shape(source: &str) -> (usize, usize) {
    let document = parse_document("test.rst", source);
    assert_eq!(document.diagnostics, [], "{source:?}");
    let Some(Node::Directive {
        directive: Directive::DataTable {
            header_rows, rows, ..
        },
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a table, got {:?}", document.nodes);
    };
    (rows[0].cells.len(), *header_rows)
}

#[test]
fn test_tab_delimited_content_keeps_its_columns() {
    // Given — docutils would make one column of it, its tabs being spaces by
    // the time the rows are split
    let source = ".. csv-table::\n   :delim: tab\n   :header: Name\tColour\n\n   \
                  Apple\tRed\n   Fig\t\n";

    // When / Then
    assert_eq!(table_shape(source), (2, 1));
}

#[test]
fn test_tab_delimited_content_indented_by_a_tab_keeps_its_columns() {
    // Given — the first tab indents, the second separates
    let source = ".. csv-table::\n\t:delim: tab\n\n\tApple\tRed\n";

    // When / Then
    assert_eq!(table_shape(source), (2, 0));
}
