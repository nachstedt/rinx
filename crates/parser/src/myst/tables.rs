//! Tables.

use rinx_ast::{
    BlockKind as SyntaxBlockKind, Diagnostic, DiagnosticCode, Node, TableAlign, TableCell,
};
use rinx_markdown::{Alignment, Block, Table, TableRow, Text, ZeroBasedSpan};

use super::blocks::{Lowering, place_all};
use super::places::span;
use crate::context::ParseCtx;

impl Lowering<'_, '_> {
    /// The `table` written as `block`.
    pub(super) fn table(&mut self, block: &Block, table: &Table, ctx: &ParseCtx<'_>) -> Node {
        let extent = self.lines.extent(block.start(), block.lines.end, ctx);
        ctx.record_block(SyntaxBlockKind::Table, extent);
        let aligns: Vec<_> = table.alignments.iter().map(|&at| table_align(at)).collect();
        let head = self.table_row(&table.head, &aligns, ctx);
        let mut body_rows = Vec::with_capacity(table.rows.len());
        let mut short_rows = None;
        for row in &table.rows {
            self.report_surplus(row, aligns.len(), ctx);
            let mut cells = self.table_row(row, &aligns, ctx);
            let missing = &aligns[cells.cells.len()..];
            if missing.is_empty() || self.state.spend_on_cells(missing.len()) {
                let filled = missing.iter().map(|&align| cell(Vec::new(), align));
                cells.cells.extend(filled);
            } else {
                short_rows.get_or_insert(row.line);
            }
            body_rows.push(cells);
        }
        if let Some(line) = short_rows {
            let start = rinx_markdown::ZeroBasedPosition { line, column: 0 };
            self.diagnostics.push(Diagnostic::at(
                DiagnosticCode::TableMarkdownTotalExceeded,
                "the tables of this document leave out too many cells to add them all; \
                 this row stays short, and so may others below it",
                self.lines.rest_of_line(start, ctx),
            ));
        }
        Node::Table {
            header_rows: vec![head],
            body_rows,
            block: None,
            classes: Vec::new(),
        }
    }

    /// The cells written in `row`, one for each of `aligns` at most.
    fn table_row(
        &mut self,
        row: &TableRow,
        aligns: &[Option<TableAlign>],
        ctx: &ParseCtx<'_>,
    ) -> rinx_ast::TableRow {
        let cells = row.cells.iter().zip(aligns);
        rinx_ast::TableRow {
            cells: cells
                .map(|(text, &align)| cell(self.cell_content(text, ctx), align))
                .collect(),
        }
    }

    /// What a cell holding `text` contains: a paragraph, or nothing.
    fn cell_content(&mut self, text: &Text, ctx: &ParseCtx<'_>) -> Vec<Node> {
        let mut nodes = self.paragraphs(text, ctx).nodes;
        nodes.retain(|node| !matches!(node, Node::Paragraph { content, .. } if content.is_empty()));
        let written = extent_of(text).and_then(|written| span(written, ctx));
        place_all(&mut nodes, written, ctx);
        nodes
    }

    /// Reports the cells of `row` that a table of `columns` has no place for.
    fn report_surplus(&mut self, row: &TableRow, columns: usize, ctx: &ParseCtx<'_>) {
        let Some(first) = row.surplus.first() else {
            return;
        };
        let last = row.surplus.last().and_then(extent_of);
        let written = extent_of(first).map(|first| ZeroBasedSpan {
            start: first.start,
            end: last.map_or(first.end, |last| last.end),
        });
        self.diagnostics.push(Diagnostic::at(
            DiagnosticCode::TableMarkdownSurplusCell,
            format!(
                "row has {} cells, but the table {columns} columns; the others are left out",
                columns + row.surplus.len()
            ),
            written.and_then(|written| span(written, ctx)),
        ));
    }
}

/// A cell of one column in one row.
const fn cell(content: Vec<Node>, align: Option<TableAlign>) -> TableCell {
    TableCell {
        colspan: 1,
        rowspan: 1,
        align,
        content,
    }
}

/// The side the text of a column's cells is aligned to.
fn table_align(alignment: Option<Alignment>) -> Option<TableAlign> {
    alignment.map(|alignment| match alignment {
        Alignment::Left => TableAlign::Left,
        Alignment::Center => TableAlign::Center,
        Alignment::Right => TableAlign::Right,
    })
}

/// Where `text`, a cell's, is written, from its first character to its last.
fn extent_of(text: &Text) -> Option<ZeroBasedSpan> {
    let (first, last) = (text.lines().first()?, text.lines().last()?);
    let mut end = last.slice.start();
    end.column += last.slice.text.chars().count();
    Some(ZeroBasedSpan {
        start: first.slice.start(),
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::{markdown, reported};
    use rinx_ast::{InlineNode, inline_plain_text};

    /// Header and body rows of the only node of `text`, a table: of each cell
    /// its alignment and plain text, `None` for a cell without content.
    fn rows(text: &str) -> Vec<Vec<(Option<TableAlign>, Option<String>)>> {
        let nodes = markdown(text);
        let [
            Node::Table {
                header_rows,
                body_rows,
                ..
            },
        ] = nodes.as_slice()
        else {
            panic!("a table: {nodes:?}");
        };
        let shown = |cell: &TableCell| match cell.content.as_slice() {
            [] => None,
            [Node::Paragraph { content, .. }] => Some(inline_plain_text(content)),
            content => panic!("a paragraph: {content:?}"),
        };
        header_rows
            .iter()
            .chain(body_rows)
            .map(|row| {
                let cells = row.cells.iter();
                cells.map(|cell| (cell.align, shown(cell))).collect()
            })
            .collect()
    }

    /// A cell showing `text`.
    fn shown(align: Option<TableAlign>, text: &str) -> (Option<TableAlign>, Option<String>) {
        (align, Some(text.to_string()))
    }

    #[test]
    fn test_each_cell_has_the_alignment_of_its_column() {
        // Given
        let text = "|a|b|c|d|\n|:-|:-:|-:|-|\n|1||3|\n";

        // When
        let rows = rows(text);

        // Then — the empty and the missing cell are the same
        let (left, center, right) = (
            Some(TableAlign::Left),
            Some(TableAlign::Center),
            Some(TableAlign::Right),
        );
        assert_eq!(
            rows,
            [
                vec![
                    shown(left, "a"),
                    shown(center, "b"),
                    shown(right, "c"),
                    shown(None, "d")
                ],
                vec![
                    shown(left, "1"),
                    (center, None),
                    shown(right, "3"),
                    (None, None)
                ]
            ]
        );
    }

    #[test]
    fn test_an_escaped_bar_joins_the_text_of_a_cell() {
        // Given
        let text = "|a|\n|-|\n|b\\|c `d\\|e` *f\\|g*|\n";

        // When
        let nodes = markdown(text);

        // Then
        let Node::Table { body_rows, .. } = &nodes[0] else {
            panic!("a table: {nodes:?}");
        };
        let Node::Paragraph { content, .. } = &body_rows[0].cells[0].content[0] else {
            panic!("a paragraph: {body_rows:?}");
        };
        let text = |text: &str| InlineNode::Text(text.to_string());
        let expected = [
            text("b|c "),
            InlineNode::Literal("d|e".to_string()),
            text(" "),
            InlineNode::Emphasis(vec![text("f|g")]),
        ];
        assert_eq!(content.as_slice(), expected);
    }

    #[test]
    fn test_surplus_cells_are_reported_and_left_out() {
        // Given
        let text = "|a|\n|-|\n|1| two | 3 |\n";

        // When
        let rows = rows(text);

        // Then
        assert_eq!(rows[1], [shown(None, "1")]);
        assert_eq!(reported(text), [("table.markdown.surplus-cell", 3, 5)]);
        let diagnostic = &crate::parse_document("a.md", text).diagnostics[0];
        assert_eq!(
            diagnostic.message,
            "row has 3 cells, but the table 1 columns; the others are left out"
        );
        let end = diagnostic.span.expect("positioned").end;
        assert_eq!((end.line, end.column), (3, 12));
    }

    #[test]
    fn test_only_so_many_missing_cells_are_added_to_a_document() {
        // Given — six tables of 60 rows, each without 999 of its 1000 cells
        let table = format!(
            "{}\n{}\n{}\n",
            "|a".repeat(1000),
            "|-".repeat(1000),
            "|1\n".repeat(60)
        );
        let text = table.repeat(6);

        // When
        let nodes = markdown(&text);

        // Then
        let rows = nodes.iter().flat_map(|node| match node {
            Node::Table { body_rows, .. } => body_rows,
            node => panic!("a table: {node:?}"),
        });
        let widths: Vec<_> = rows.map(|row| row.cells.len()).collect();
        assert_eq!(widths.len(), 360);
        assert!(widths[..262].iter().all(|&width| width == 1000));
        assert!(widths[262..].iter().all(|&width| width == 1));
        assert_eq!(
            reported(&text),
            [
                ("table.markdown.total-exceeded", 277, 1),
                ("table.markdown.total-exceeded", 318, 1)
            ]
        );
    }
}
