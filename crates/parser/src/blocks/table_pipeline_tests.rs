//! Tables through the whole parse: where they end when no blank line follows,
//! and lines measured in display columns. The expected readings are those of
//! docutils 0.22.4.

use rinx_ast::{DiagnosticCode, Document, InlineNode, Node, Position, TableRow};

use super::parse_document;

/// The kind of each top-level block of `document`.
fn kinds(document: &Document) -> Vec<&'static str> {
    document
        .nodes
        .iter()
        .map(|node| match node {
            Node::Table { .. } => "table",
            Node::Paragraph { .. } => "paragraph",
            Node::BlockQuote { .. } => "block quote",
            Node::BulletList { .. } => "bullet list",
            Node::Heading { .. } => "heading",
            Node::LineBlock { .. } => "line block",
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

/// Each diagnostic's code and the position it starts at.
fn reported(document: &Document) -> Vec<(DiagnosticCode, Position)> {
    document
        .diagnostics
        .iter()
        .map(|d| (d.code, d.span.expect("a position").start))
        .collect()
}

/// The text of every cell of the table `input` starts with, by row.
fn cell_texts(input: &str) -> Vec<Vec<String>> {
    let document = parse_document("test.rst", input);
    assert!(document.diagnostics.is_empty(), "{document:?}");
    let Some(Node::Table {
        header_rows,
        body_rows,
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a table, found {:?}", document.nodes);
    };
    let text = |row: &TableRow| {
        row.cells
            .iter()
            .map(|cell| match cell.content.as_slice() {
                [] => String::new(),
                [Node::Paragraph { content, .. }] => match content.as_slice() {
                    [InlineNode::Text(text)] => text.clone(),
                    other => panic!("expected text, found {other:?}"),
                },
                other => panic!("expected one paragraph, found {other:?}"),
            })
            .collect()
    };
    header_rows.iter().chain(body_rows).map(text).collect()
}

const GRID: &str = "+---+---+\n| a | b |\n+---+---+\n";
const SIMPLE: &str = "==  ==\na   b\n==  ==\nc   d\n==  ==\n";

#[test]
fn test_a_table_ends_at_its_bottom_border_whatever_follows() {
    for (table, code, last_line) in [
        (GRID, DiagnosticCode::TableGridNoBlankLine, 3),
        (SIMPLE, DiagnosticCode::TableSimpleNoBlankLine, 5),
    ] {
        for (below, kind) in [
            ("text\n", "paragraph"),
            ("  text\n", "block quote"),
            ("- item\n", "bullet list"),
            ("Title\n=====\n", "heading"),
        ] {
            // Given
            let input = format!("{table}{below}");

            // When
            let document = parse_document("test.rst", &input);

            // Then
            assert_eq!(kinds(&document), ["table", kind], "{input}");
            assert_eq!(
                reported(&document),
                [(code, Position::new(last_line, 1))],
                "{input}"
            );
        }
    }
}

#[test]
fn test_a_table_above_a_blank_line_or_nothing_is_not_reported() {
    for table in [GRID, SIMPLE] {
        for below in ["", "\n", "\ntext\n"] {
            // When
            let document = parse_document("test.rst", &format!("{table}{below}"));

            // Then
            assert!(
                document.diagnostics.is_empty(),
                "{:?}",
                document.diagnostics
            );
        }
    }
}

#[test]
fn test_a_missing_blank_line_after_a_table_can_be_suppressed() {
    // Given
    let input = format!(".. noqa: table.grid.no-blank-line\n\n{GRID}text\n");

    // When
    let document = parse_document("test.rst", &input);

    // Then
    let reportable =
        rinx_ast::retain_reportable(&document.diagnostics, &document.suppressions).count();
    assert_eq!(reportable, 0);
}

#[test]
fn test_rows_below_a_grid_tables_last_border_are_not_part_of_it() {
    // Given a last row without a border below it
    let input = "+---+\n| a |\n+---+\n| b |\n";

    // When
    let document = parse_document("test.rst", input);

    // Then — `| b |` is a line block
    assert_eq!(kinds(&document), ["table", "line block"]);
    assert_eq!(
        reported(&document),
        [(DiagnosticCode::TableGridNoBlankLine, Position::new(3, 1))]
    );
}

#[test]
fn test_an_unclosed_grid_table_above_text_stays_refused() {
    // Given
    let input = "+---+\n| a |\ntext\n";

    // When
    let document = parse_document("test.rst", input);

    // Then
    assert_eq!(kinds(&document), ["paragraph"]);
    assert_eq!(
        reported(&document),
        [(DiagnosticCode::TableGridUnterminated, Position::new(1, 1))]
    );
}

#[test]
fn test_a_simple_tables_border_above_an_underline_is_no_title() {
    // Given
    let input = "text\n\n===  ===\n--------\n\ntext\n";

    // When
    let document = parse_document("test.rst", input);

    // Then
    assert_eq!(kinds(&document), ["paragraph"; 3]);
    assert_eq!(
        reported(&document),
        [(
            DiagnosticCode::TableSimpleNoBottomBorder,
            Position::new(3, 1)
        )]
    );
}

#[test]
fn test_a_lone_marker_is_no_overline() {
    // Given a bullet and a line-block marker where an overline would be
    for (marker, kind) in [("-", "bullet list"), ("|", "line block")] {
        // When
        let document = parse_document("test.rst", &format!("{marker}\nz\n{marker}\n"));

        // Then
        assert_eq!(kinds(&document)[0], kind);
    }
}

#[test]
fn test_wide_and_combining_characters_are_measured_in_display_columns() {
    // Given tables whose borders line up on screen
    let grid = "\
+------+----+
| 漢字 | e\u{301}  |
+======+====+
| ab   | 漢 |
+------+----+
";
    let simple = "\
====  ==
漢字  e\u{301}
ab    漢 and more
====  ==
";

    // When / Then
    assert_eq!(cell_texts(grid), [["漢字", "e\u{301}"], ["ab", "漢"]]);
    assert_eq!(
        cell_texts(simple),
        [["漢字", "e\u{301}"], ["ab", "漢 and more"]]
    );
}

#[test]
fn test_a_grid_table_aligned_by_character_count_is_refused() {
    // Given a wide character counted as one column
    let input = "+---+---+\n| 漢 | b |\n+---+---+\n";

    // When
    let document = parse_document("test.rst", input);

    // Then
    assert_eq!(
        reported(&document),
        [(DiagnosticCode::TableGridWidthMismatch, Position::new(2, 1))]
    );
    assert!(document.diagnostics[0].message.contains("width (10)"));
}

#[test]
fn test_a_position_right_of_wide_and_combining_characters_counts_the_files() {
    // Given an unclosed emphasis in the second column of each table
    let grid = "+----+----+\n| 漢 | *a |\n| e\u{301}  | *b |\n+----+----+\n";
    let simple = "==  ==\n漢  *a\ne\u{301}   *b\n==  ==\n";

    // When
    let positions = [grid, simple].map(|input| {
        reported(&parse_document("test.rst", input))
            .into_iter()
            .map(|(_, at)| (at.line, at.column))
            .collect::<Vec<_>>()
    });

    // Then
    assert_eq!(positions[0], [(2, 7), (3, 9)]);
    assert_eq!(positions[1], [(2, 4), (3, 6)]);
}

#[test]
fn test_a_position_in_a_table_inside_a_cell_adds_both_tables_shifts() {
    // Given a wide character left of the inner table and one inside it
    let input = "\
+----+-------------+
| 漢 | +----+----+ |
| 漢 | | 漢 | *a | |
| 漢 | +----+----+ |
+----+-------------+
";

    // When
    let document = parse_document("test.rst", input);

    // Then
    assert_eq!(
        reported(&document),
        [(DiagnosticCode::EmphasisUnclosed, Position::new(3, 13))]
    );
}
