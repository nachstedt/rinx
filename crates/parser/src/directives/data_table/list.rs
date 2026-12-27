//! `.. list-table::` — a table whose rows are a nested bullet list.

use crate::diagnostics::Diagnostics;
use crate::directives::inline_text::parse_title_argument;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, InlineNode, ListItem, Node, Span, TableCell, TableRow,
    TableSource, TableWidths,
};

use super::options::{ListTableOption, SharedTableOptions, parse_list_table_options};
use crate::directives::error_node::{malformed_directive, malformed_node};
use crate::directives::options::DirectiveOptions;
use crate::directives::shape::missing_content_message;
use crate::directives::table_widths::widths_for_columns;
use crate::section_levels::SectionLevels;

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const LIST_TABLE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["list-table"],
    doc: "A table written as a two-level bullet list.",
    arguments: Arguments::OPTIONAL_TEXT,
    content: ContentRule::Required,
    content_hint: None,
    options: <ListTableOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. list-table::`.
pub(in crate::directives) fn interpret_list_table(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_list_table(
        input,
        state.section_levels,
        state.diagnostics,
    ))
}

/// Parses a `.. list-table::` directive: a table specified as a nested
/// bullet list (outer list = rows, each row's own bullet list = cells)
/// rather than character-art.
pub(in crate::directives) fn parse_list_table(
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let ctx = &invocation.ctx;
    let title = parse_title_argument(invocation);

    let options = parse_list_table_options(&invocation.options, diagnostics, ctx);

    // A comment beside the list would make it no list table.
    let content = invocation.content().without_suppression_sites();
    let body_nodes = content.parse(section_levels, diagnostics);

    let [
        Node::BulletList {
            items: row_items, ..
        },
    ] = body_nodes.as_slice()
    else {
        return malformed_list_table(invocation, diagnostics);
    };

    // Rows are lowered from already-parsed nodes, which carry no position of
    // their own, so every row-level diagnostic points at the table's first line.
    let table_span = invocation.content_span();
    let (rows, ncols) = lower_list_table_rows(row_items, diagnostics, table_span);
    build_list_table(title, options, rows, ncols, diagnostics)
}

/// Assembles the parsed pieces into the AST node, resolving `:widths:` (which
/// needs `ncols`) and clamping the two count options to the table's actual
/// dimensions.
///
/// list-table clamps where csv-table rejects: a bullet list has no
/// independent statement of its own size to contradict, so an oversized
/// `:header-rows:` is a harmless over-count rather than the dimension
/// mismatch docutils diagnoses for CSV data.
fn build_list_table(
    title: Option<Vec<InlineNode>>,
    options: SharedTableOptions,
    rows: Vec<TableRow>,
    ncols: usize,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let widths: Option<TableWidths> = options
        .widths
        .and_then(|widths| widths_for_columns(widths, ncols, "list-table", diagnostics));

    Directive::DataTable {
        source: TableSource::List,
        title,
        header_rows: options.header_rows.min(rows.len()),
        stub_columns: options.stub_columns.min(ncols),
        widths,
        width: options.width,
        align: options.align,
        classes: options.classes,
        name: options.name,
        rows,
    }
}

/// Lowers the outer bullet list's row items into `TableRow`s, each row's own
/// nested bullet list becoming that row's cells (`colspan`/`rowspan` always
/// 1 — list-table has no span syntax). Returns the rows plus the column
/// count taken from the first row; a later row with a different cell count
/// gets a diagnostic but is still included with its own actual cell count
/// (HTML tolerates ragged rows fine, and there's no ambiguity to resolve
/// here unlike a grid table's character alignment).
fn lower_list_table_rows(
    row_items: &[ListItem],
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> (Vec<TableRow>, usize) {
    let mut rows = Vec::new();
    let mut expected_ncols: Option<usize> = None;
    for row_item in row_items {
        let [
            Node::BulletList {
                items: cell_items, ..
            },
        ] = row_item.nodes.as_slice()
        else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableDataNotABulletList,
                "list-table: each row must itself be a bullet list of cells",
                span,
            ));
            continue;
        };
        let cells: Vec<TableCell> = cell_items
            .iter()
            .map(|cell_item| TableCell {
                colspan: 1,
                rowspan: 1,
                align: None,
                content: cell_item.nodes.clone(),
            })
            .collect();
        match expected_ncols {
            None => expected_ncols = Some(cells.len()),
            Some(n) if n != cells.len() => diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableDataRowCellCount,
                format!(
                    "list-table: row has {} cell(s), expected {n} (from the table's first row) — cell counts should match across rows",
                    cells.len()
                ),
                span,
            )),
            _ => {}
        }
        rows.push(TableRow { cells });
    }
    let ncols = expected_ncols.unwrap_or(0);
    (rows, ncols)
}

/// Degrades a `.. list-table::` whose body is not the single bullet list of
/// rows it must be, reporting why.
fn malformed_list_table(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    // The reader has reported a body that is not there at all.
    if !invocation.has_content() {
        return malformed_node(invocation, missing_content_message(invocation.name));
    }
    malformed_directive(
        invocation,
        DiagnosticCode::TableDataNotABulletList,
        "list-table: directive body must be a single bullet list of rows".to_string(),
        diagnostics,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use rinx_ast::{Domain, InlineNode, TableAlign, TargetName};

    #[test]
    fn test_parse_records_the_list_tables_marker_line_as_its_span() {
        // Given — a named table below a paragraph
        let input = "Intro\n\n.. list-table:: Sizes\n   :name: sizes\n\n   * - a\n     - b\n";

        // When
        let (doc, map) = crate::parse_placed("test.rst", input);

        // Then
        let span = doc.nodes.iter().find_map(|node| match node {
            Node::Directive {
                directive: Directive::DataTable { .. },
                block,
            } => Some(block.and_then(|id| map.block_lines(id))),
            _ => None,
        });
        assert_eq!(
            span,
            Some(Some(rinx_ast::Span::new(
                rinx_ast::Position::new(3, 1),
                rinx_ast::Position::new(3, 22)
            )))
        );
    }

    fn parse(body_lines: &[&str]) -> (Directive, Diagnostics) {
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let written = crate::directives::rst_block::written_after_blank(body_lines);
        let invocation = crate::directives::rst_block::test_invocation(
            "list-table",
            &LIST_TABLE_SPEC,
            "",
            &written,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_list_table(&invocation, &mut section_levels, &mut diagnostics);
        (directive, diagnostics)
    }

    #[test]
    fn test_parse_list_table_basic_two_by_two() {
        // Given
        let body_lines = vec![
            "   * - Header 1",
            "     - Header 2",
            "   * - Row 1 Col 1",
            "     - Row 1 Col 2",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable {
            source,
            header_rows,
            rows,
            ..
        } = directive
        {
            assert_eq!(source, TableSource::List);
            assert_eq!(header_rows, 0);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].cells.len(), 2);
            assert_eq!(rows[1].cells.len(), 2);
        } else {
            panic!("Expected DataTable directive, got {directive:?}");
        }
    }

    #[test]
    fn test_parse_list_table_with_title() {
        // Given
        let body_lines = vec!["   * - Cell"];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When
        let ctx = ParseCtx::with_domain(Domain::Py);
        let written = crate::directives::rst_block::written_after_blank(&body_lines);
        let invocation = crate::directives::rst_block::test_invocation(
            "list-table",
            &LIST_TABLE_SPEC,
            "My Title",
            &written,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_list_table(&invocation, &mut section_levels, &mut diagnostics);

        // Then
        if let Directive::DataTable { title, .. } = directive {
            assert_eq!(
                title,
                Some(vec![rinx_ast::InlineNode::Text("My Title".to_string())])
            );
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_header_rows_option() {
        // Given
        let body_lines = vec![
            "   :header-rows: 1",
            "",
            "   * - Header 1",
            "     - Header 2",
            "   * - Row 1 Col 1",
            "     - Row 1 Col 2",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { header_rows, .. } = directive {
            assert_eq!(header_rows, 1);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_stub_columns_option() {
        // Given
        let body_lines = vec!["   :stub-columns: 1", "", "   * - Stub", "     - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { stub_columns, .. } = directive {
            assert_eq!(stub_columns, 1);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_widths_auto() {
        // Given
        let body_lines = vec!["   :widths: auto", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { widths, .. } = directive {
            assert_eq!(widths, Some(TableWidths::Auto));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_widths_grid() {
        // Given
        let body_lines = vec!["   :widths: grid", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { widths, .. } = directive {
            assert_eq!(widths, Some(TableWidths::Grid));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_widths_explicit_matching_count() {
        // Given
        let body_lines = vec!["   :widths: 30 70", "", "   * - A", "     - B"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { widths, .. } = directive {
            assert_eq!(widths, Some(TableWidths::Explicit(vec![30, 70])));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_widths_explicit_mismatched_count_emits_diagnostic() {
        // Given
        let body_lines = vec!["   :widths: 30 30 40", "", "   * - A", "     - B"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains(":widths:"));
        if let Directive::DataTable { widths, .. } = directive {
            assert_eq!(widths, None);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_width_option() {
        // Given
        let body_lines = vec!["   :width: 50%", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { width, .. } = directive {
            assert_eq!(width, Some("50%".to_string()));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_align_option() {
        // Given
        let body_lines = vec!["   :align: right", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { align, .. } = directive {
            assert_eq!(align, Some(TableAlign::Right));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_rejects_invalid_align_value() {
        // Given
        let body_lines = vec!["   :align: diagonal", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains(":align:"));
        if let Directive::DataTable { align, .. } = directive {
            assert_eq!(align, None);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_class_option_splits_on_whitespace() {
        // Given
        let body_lines = vec!["   :class: foo bar", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { classes, .. } = directive {
            assert_eq!(classes, vec!["foo".to_string(), "bar".to_string()]);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_parses_name_option() {
        // Given
        let body_lines = vec!["   :name: My Table", "", "   * - Cell"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { name, .. } = directive {
            assert_eq!(name, Some(TargetName::new("My Table").into()));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_emits_diagnostic_for_unknown_option() {
        // Given
        let body_lines = vec!["   :bogus:", "", "   * - Cell"];

        // When
        let (_, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0]
                .message
                .contains("Invalid or non-standard Sphinx list-table option")
        );
    }

    #[test]
    fn test_parse_list_table_emits_diagnostic_for_uneven_row_cell_counts_but_still_builds_table() {
        // Given
        let body_lines = vec!["   * - A", "     - B", "   * - C", "     - D", "     - E"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("uneven")
                || diagnostics[0].message.contains("cell counts")
                || diagnostics[0].message.contains("expected")
        );
        if let Directive::DataTable { rows, .. } = directive {
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].cells.len(), 2);
            assert_eq!(rows[1].cells.len(), 3);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_clamps_header_rows_exceeding_actual_row_count() {
        // Given
        let body_lines = vec!["   :header-rows: 5", "", "   * - A", "   * - B"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable {
            header_rows, rows, ..
        } = directive
        {
            assert_eq!(header_rows, rows.len());
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_clamps_stub_columns_exceeding_actual_column_count() {
        // Given
        let body_lines = vec!["   :stub-columns: 5", "", "   * - A", "     - B"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { stub_columns, .. } = directive {
            assert_eq!(stub_columns, 2);
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_parse_list_table_falls_back_to_unknown_for_non_bullet_list_body() {
        // Given
        let body_lines = vec!["   This is just a paragraph, not a bullet list."];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(matches!(directive, Directive::Malformed { name, .. } if name == "list-table"));
    }

    #[test]
    fn test_parse_list_table_nested_domain_object_in_cell_is_fully_parsed() {
        // Given — regression case for the docs/dev/known_bugs.md list-table gap: a
        // cell nesting a domain-object definition must be reparsed as a
        // real node, not swallowed as opaque text.
        let body_lines = vec![
            "   * - .. py:attribute:: method.__self__",
            "     - Description",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty());
        if let Directive::DataTable { rows, .. } = directive {
            assert_eq!(rows.len(), 1);
            assert!(matches!(
                rows[0].cells[0].content.as_slice(),
                [Node::Directive {
                    directive: Directive::DomainObject { .. },
                    ..
                }]
            ));
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_malformed_list_table_carries_argument_body_and_reason() {
        // Given
        let body_lines = ["", "   not a list"];
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "list-table",
            &LIST_TABLE_SPEC,
            "My Title",
            &body_lines,
            &mut Diagnostics::default(),
            &ctx,
        );
        let mut diagnostics = Diagnostics::default();

        // When
        let directive = malformed_list_table(&invocation, &mut diagnostics);

        // Then
        assert_eq!(
            directive,
            Directive::Malformed {
                name: "list-table".to_string(),
                argument: "My Title".to_string(),
                body: "\nnot a list".to_string(),
                source: ".. list-table:: My Title\n\n   not a list".to_string(),
                message: "list-table: directive body must be a single bullet list of rows"
                    .to_string(),
            }
        );
        let (found, _, _) = diagnostics.into_parts();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, DiagnosticCode::TableDataNotABulletList);
    }

    #[test]
    fn test_parse_list_table_via_full_parse_pipeline() {
        // Given
        let input = "\
.. list-table:: Fruit
   :header-rows: 1

   * - Fruit
     - Colour
   * - Apple
     - Red
";

        // When
        let doc = crate::parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        assert!(matches!(
            &doc.nodes[0],
            Node::Directive { directive: Directive::DataTable { source, title, header_rows, rows, .. }, .. }
                if *source == TableSource::List
                    && title.as_deref().map(rinx_ast::inline_plain_text).as_deref() == Some("Fruit")
                    && *header_rows == 1
                    && rows.len() == 2
        ));
    }

    #[test]
    fn test_parse_list_table_cell_content_supports_inline_markup() {
        // Given
        let body_lines = vec!["   * - Plain text cell"];

        // When
        let (directive, _) = parse(&body_lines);

        // Then
        if let Directive::DataTable { rows, .. } = directive {
            assert_eq!(
                rows[0].cells[0].content,
                vec![Node::paragraph(vec![InlineNode::Text(
                    "Plain text cell".to_string()
                )])]
            );
        } else {
            panic!("Expected DataTable directive");
        }
    }

    #[test]
    fn test_a_body_that_is_no_bullet_list_is_reported_on_the_marker_line() {
        // Given
        let input = "Intro.\n\n.. list-table::\n\n   Just text.\n";

        // When / Then
        assert_eq!(
            crate::diagnostics::lines_reported(input, DiagnosticCode::TableDataNotABulletList),
            [3]
        );
    }

    #[test]
    fn test_a_row_finding_is_reported_on_the_first_content_line() {
        // Given — options, a blank line, then a short second row
        let input =
            "Intro.\n\n.. list-table::\n   :header-rows: 1\n\n   * - a\n     - b\n   * - c\n";

        // When / Then — the rows carry no position of their own, so the
        // table's first line, never the option line
        assert_eq!(
            crate::diagnostics::lines_reported(input, DiagnosticCode::TableDataRowCellCount),
            [6]
        );
    }

    #[test]
    fn test_a_row_that_is_no_bullet_list_is_reported_on_the_first_content_line() {
        // Given
        let input = "Intro.\n\n.. list-table::\n\n   * not nested\n";

        // When / Then — not the blank line above it
        assert_eq!(
            crate::diagnostics::lines_reported(input, DiagnosticCode::TableDataNotABulletList),
            [5]
        );
    }
}
