//! `.. csv-table::` — a table whose rows are CSV data.

use crate::diagnostics::Diagnostics;
use crate::directives::inline_text::parse_title_argument;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, IncludeSite, InlineNode, Node, Span, TableCell,
    TableRow, TableSource,
};

use super::csv_dialect::{CsvDialect, CsvDialectOption, parse_csv_rows};
use super::csv_text::{CsvField, CsvText};
use super::options::{DataTableOption, SharedTableOptions, SharedTableReader};
use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::directives::error_node::malformed_node;
use crate::directives::options::{DirectiveOptions, classify_options, directive_options};
use crate::directives::table_options::TableOption;
use crate::directives::table_widths::widths_for_columns;
use crate::embedded_text::EmbeddedText;
use crate::section_levels::SectionLevels;

/// The directive name, used throughout this module's diagnostics.
const DIRECTIVE: &str = "csv-table";

/// The `.. csv-table::` options that say where the data comes from and how it
/// is decoded, as opposed to how it is tokenized (see [`CsvDialect`]) or how
/// the resulting table is presented (see [`SharedTableOptions`]).
#[derive(Default)]
struct CsvSource {
    file: Option<String>,
    url: Option<String>,
    encoding: Option<String>,
}

impl CsvSource {
    /// Applies one of the options saying where the data comes from, but for
    /// `:header:`, whose data is read with its places from the option itself.
    fn read_option(&mut self, option: CsvSourceOption) {
        let (field, value) = match option {
            CsvSourceOption::File(value) => (&mut self.file, value),
            CsvSourceOption::Url(value) => (&mut self.url, value),
            CsvSourceOption::Encoding(value) => (&mut self.encoding, value),
            CsvSourceOption::Header => return,
        };
        *field = Some(value);
    }
}

directive_options! {
    /// The four `.. csv-table::` options saying where its data comes from.
    enum CsvSourceOption {
        /// `:file:`.
        File(String) => (["file"], "The file holding the data, instead of the content."),
        /// `:url:`.
        Url(String) => (["url"], "Refused: fetching would make the build non-hermetic."),
        /// `:encoding:`.
        Encoding(String) => (["encoding"], "The text encoding of the `:file:`."),
        /// `:header:`.
        Header => (["header"], Text, "Header rows, as CSV data, above the content's."),
    }
}

directive_options! {
    /// The options `.. csv-table::` takes: docutils' fifteen.
    enum CsvTableOption {
        ;
        Source(CsvSourceOption),
        Dialect(CsvDialectOption),
        Data(DataTableOption),
        Table(TableOption),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const CSV_TABLE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["csv-table"],
    doc: "A table written as comma-separated values, inline or in a file.",
    arguments: Arguments::OPTIONAL_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <CsvTableOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. csv-table::`.
pub(in crate::directives) fn interpret_csv_table(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_csv_table(
        input,
        state.section_levels,
        state.diagnostics,
    ))
}

/// Parses a `.. csv-table::` directive: a table whose rows are CSV data,
/// either inline in the directive body or in the file named by `:file:`.
pub(in crate::directives) fn parse_csv_table(
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let ctx = &invocation.ctx;
    let title = parse_title_argument(invocation);

    let directive = TableSource::Csv.as_str();
    let mut reader = SharedTableReader::new();
    let mut dialect = CsvDialect::default();
    let mut source = CsvSource::default();
    let mut header_line = None;
    for (option, line) in
        classify_options::<CsvTableOption>(&invocation.options, directive, diagnostics, ctx)
    {
        match option {
            CsvTableOption::Source(option) => {
                if option == CsvSourceOption::Header {
                    header_line = Some(line);
                }
                source.read_option(option);
            }
            CsvTableOption::Dialect(option) => dialect.read_option(&option, line, diagnostics, ctx),
            CsvTableOption::Data(option) => {
                reader.read_data(&option);
            }
            CsvTableOption::Table(option) => {
                reader.read_table(option, line, directive, diagnostics, ctx);
            }
        }
    }
    let options = reader.finish();

    // **Deliberate deviation from docutils:** it splits the rows after the
    // document's tabs were expanded, so `:delim: tab` silently makes one
    // column of the content. The tabs the author wrote are what separates the
    // fields.
    let with_tabs = dialect.delimiter == b'\t';
    let content = invocation.content();
    let inline_data = CsvData {
        text: CsvText::of_content(&content, with_tabs),
        ctx: content.ctx,
    };
    let header = header_line.map(|line| CsvData {
        text: CsvText::of_option(line, ctx, with_tabs),
        ctx: ctx.nested(0, 0),
    });

    // Every diagnostic about the table's *data* as a whole points at its first
    // line, or the marker when the data comes from a `:file:`.
    let table_span = invocation.content_span();

    let Some(data) = resolve_csv_data(inline_data, &source, invocation, diagnostics) else {
        return malformed_csv_table(invocation);
    };

    let Some(rows) = collect_csv_rows(&data, header.as_ref(), &dialect, diagnostics, table_span)
    else {
        return malformed_csv_table(invocation);
    };

    build_csv_table(
        CsvTableSpec { title, options },
        rows,
        section_levels,
        diagnostics,
        table_span,
    )
    .unwrap_or_else(|| malformed_csv_table(invocation))
}

/// CSV data, and the context its places are counted in.
struct CsvData<'c> {
    text: CsvText,
    ctx: ParseCtx<'c>,
}

/// The rows of a table, each as wide as the widest.
struct CsvRows<'d> {
    /// Those of the `:header:` option first.
    rows: Vec<CsvRow<'d>>,
    /// How many the `:header:` option gives.
    of_header_option: usize,
}

/// One row, and the data it was read from.
struct CsvRow<'d> {
    data: &'d CsvData<'d>,
    fields: Vec<CsvField>,
}

/// Obtains the CSV text, from the directive body or from `:file:`.
///
/// Reproduces docutils' two mutual-exclusion errors — data given both ways,
/// or neither way — and adds one of its own for `:url:`, which rinx
/// does not implement: fetching over the network inside a cached, sandboxed
/// build action would make the build non-hermetic, so it is refused rather
/// than silently ignored.
fn resolve_csv_data<'c>(
    inline_data: CsvData<'c>,
    source: &CsvSource,
    invocation: &DirectiveInvocation<'_, 'c>,
    diagnostics: &mut Diagnostics,
) -> Option<CsvData<'c>> {
    let ctx = &invocation.ctx;
    let span = invocation.content_span();
    if source.url.is_some() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvUrlUnsupported,
            format!(
                "{DIRECTIVE}: the :url: option is not supported — fetching over the network \
                 would make the build non-hermetic; download the data and use :file: instead"
            ),
            span,
        ));
        return None;
    }

    let has_inline = !inline_data.text.as_str().trim().is_empty();
    match (&source.file, has_inline) {
        (Some(_), true) => {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::CsvFileAndContent,
                format!("{DIRECTIVE}: cannot have both a :file: option and directive content"),
                span,
            ));
            None
        }
        (None, false) => {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::CsvNoData,
                format!("{DIRECTIVE}: no table data"),
                span,
            ));
            None
        }
        (None, true) => Some(inline_data),
        (Some(path), false) => {
            check_encoding(source.encoding.as_deref(), diagnostics, span)?;
            ctx.note_included(path, ctx.current_file());
            match ctx.load_file(path, ctx.current_file()) {
                Ok(loaded) => {
                    let file = diagnostics.intern_source_file(&loaded.id);
                    diagnostics.record_include_site(IncludeSite {
                        directive: invocation.span,
                        file,
                    });
                    Some(CsvData {
                        text: CsvText::of_file(&loaded.text),
                        ctx: ctx.spliced(file),
                    })
                }
                Err(message) => {
                    diagnostics.push(Diagnostic::at(
                        DiagnosticCode::CsvFileUnreadable,
                        format!("{DIRECTIVE}: {message}"),
                        span,
                    ));
                    None
                }
            }
        }
    }
}

/// Accepts only the encodings that are UTF-8 (or a subset of it).
///
/// **Deliberate deviation from docutils:** it decodes any encoding Python
/// knows. Supporting that here would mean a transcoding dependency for a case
/// no document in the benchmark corpus exercises, so anything else is refused
/// with a diagnostic naming the limitation rather than mis-decoding the file
/// into replacement characters.
fn check_encoding(
    encoding: Option<&str>,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<()> {
    let Some(encoding) = encoding else {
        return Some(());
    };
    let normalized = encoding.to_ascii_lowercase().replace('_', "-");
    if matches!(normalized.as_str(), "utf-8" | "utf8" | "ascii" | "us-ascii") {
        Some(())
    } else {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvEncodingUnsupported,
            format!(
                "{DIRECTIVE}: :encoding: '{encoding}' is not supported — only UTF-8 \
                 (and its ASCII subset) can be decoded"
            ),
            span,
        ));
        None
    }
}

/// Tokenizes the `:header:` option's data and the table's own data into one
/// list of rows, header rows first, padded to the widest row.
///
/// Padding rather than rejecting matches docutils, which extends every short
/// row to `max_cols` with empty cells.
fn collect_csv_rows<'d>(
    data: &'d CsvData<'d>,
    header: Option<&'d CsvData<'d>>,
    dialect: &CsvDialect,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<CsvRows<'d>> {
    let mut read = |data: &'d CsvData<'d>, code, what| match parse_csv_rows(&data.text, dialect) {
        Ok(rows) => Some(rows.into_iter().map(move |fields| CsvRow { data, fields })),
        Err(message) => {
            diagnostics.push(Diagnostic::at(
                code,
                format!("{DIRECTIVE}: malformed {what} data: {message}"),
                span,
            ));
            None
        }
    };
    let mut rows = Vec::new();
    if let Some(header) = header {
        rows.extend(read(
            header,
            DiagnosticCode::CsvMalformedHeader,
            ":header:",
        )?);
    }
    let of_header_option = rows.len();
    rows.extend(read(data, DiagnosticCode::CsvMalformedData, "CSV")?);

    let max_cols = rows.iter().map(|row| row.fields.len()).max().unwrap_or(0);
    for row in &mut rows {
        row.fields.resize(max_cols, CsvField::default());
    }
    Some(CsvRows {
        rows,
        of_header_option,
    })
}

/// Turns the field strings into an AST node, re-parsing every field as
/// block-level RST so a cell is "a miniature document" exactly as a
/// list-table's or grid table's cell is.
///
/// Returns `None` when `:header-rows:` or `:stub-columns:` exceeds the
/// table's actual dimensions — docutils' `check_table_dimensions` errors
/// there, and unlike a list-table (whose row count is nothing but the bullet
/// list's length) a csv-table's author has stated a count that the data
/// contradicts, which is worth reporting rather than quietly clamping.
/// What the author declared about a `.. csv-table::`, as opposed to the data
/// it holds.
///
/// Bundled because they travel together and are *claims* that the data may
/// contradict.
struct CsvTableSpec {
    title: Option<Vec<InlineNode>>,
    options: SharedTableOptions,
}

fn build_csv_table(
    spec: CsvTableSpec,
    field_rows: CsvRows<'_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<Directive> {
    let CsvTableSpec { title, options } = spec;
    let header_rows = field_rows.of_header_option + options.header_rows;
    let field_rows = field_rows.rows;
    let ncols = field_rows.first().map_or(0, |row| row.fields.len());

    if header_rows > field_rows.len() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvHeaderRowsExceed,
            format!(
                "{DIRECTIVE}: {header_rows} header row(s) requested, but the table has only {} row(s)",
                field_rows.len()
            ),
            span,
        ));
        return None;
    }
    if options.stub_columns > ncols {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::CsvStubColumnsExceed,
            format!(
                "{DIRECTIVE}: :stub-columns: {} exceeds the table's {ncols} column(s)",
                options.stub_columns
            ),
            span,
        ));
        return None;
    }

    let widths = options
        .widths
        .and_then(|widths| widths_for_columns(widths, ncols, DIRECTIVE, diagnostics));

    let rows = field_rows
        .into_iter()
        .map(|row| TableRow {
            cells: row
                .fields
                .iter()
                .map(|field| TableCell {
                    colspan: 1,
                    rowspan: 1,
                    align: None,
                    content: parse_cell_content(field, row.data, section_levels, diagnostics),
                })
                .collect(),
        })
        .collect();

    Some(Directive::DataTable {
        source: TableSource::Csv,
        title,
        header_rows,
        stub_columns: options.stub_columns,
        widths,
        width: options.width,
        align: options.align,
        classes: options.classes,
        name: options.name,
        rows,
    })
}

/// Re-parses one field's text as block-level RST. A field may span several
/// lines (a quoted field can contain newlines), so it is split back into
/// lines for the block parser.
///
/// The nested parse runs under a context that knows where each character of the
/// field is written, which its line and column do not say: quotes and escapes
/// are left out of a field, and its lines after the first start at the margin.
fn parse_cell_content(
    field: &CsvField,
    data: &CsvData<'_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Vec<Node> {
    let lines: Vec<&str> = field.as_str().lines().collect();
    let written = EmbeddedText::in_pieces(&data.ctx, field.written_lines(&data.text));
    let ctx = data.ctx.in_csv_cell(&written);
    parse_blocks(&lines, section_levels, diagnostics, &ctx)
}

/// The degraded node for a `.. csv-table::` whose data would not become a
/// table.
///
/// Every path here has its reason reported already, by the helper that found
/// it (`resolve_csv_data`, `collect_csv_rows`, `build_csv_table`) — see
/// [`malformed_node`]'s doc comment for why that means this states the outcome
/// rather than restating the cause.
fn malformed_csv_table(invocation: &DirectiveInvocation<'_, '_>) -> Directive {
    malformed_node(
        invocation,
        format!("{DIRECTIVE}: this data could not be read as a table"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{LoadedFile, ParseFileLoader};
    use rinx_ast::{Domain, InlineNode, TableAlign, TableWidths, TargetName};
    use std::collections::HashMap;

    #[test]
    fn test_parse_records_the_csv_tables_marker_line_as_its_span() {
        // Given — a named table below a paragraph
        let input = "Intro\n\n.. csv-table:: Sizes\n   :name: sizes\n\n   a, b\n   1, 2\n";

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
                rinx_ast::Position::new(3, 21)
            )))
        );
    }

    /// An in-memory stand-in for the worker's filesystem loader, so `:file:`
    /// can be exercised without touching the disk.
    struct FakeCsvFiles(HashMap<String, String>);

    impl FakeCsvFiles {
        fn with(path: &str, data: &str) -> Self {
            let mut files = HashMap::new();
            files.insert(path.to_string(), data.to_string());
            Self(files)
        }
    }

    impl ParseFileLoader for FakeCsvFiles {
        fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
            self.0
                .get(path)
                .map(|text| LoadedFile {
                    id: path.to_string(),
                    text: text.clone(),
                })
                .ok_or_else(|| format!("cannot read '{path}': no such file"))
        }
    }

    fn parse_with(body_lines: &[&str], ctx: &ParseCtx<'_>) -> (Directive, Diagnostics) {
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();
        let written = crate::directives::rst_block::written_after_blank(body_lines);
        let invocation = crate::directives::rst_block::test_invocation(
            "csv-table",
            &CSV_TABLE_SPEC,
            "",
            &written,
            &mut diagnostics,
            ctx,
        );
        let directive = parse_csv_table(&invocation, &mut section_levels, &mut diagnostics);
        (directive, diagnostics)
    }

    fn parse(body_lines: &[&str]) -> (Directive, Diagnostics) {
        parse_with(body_lines, &ParseCtx::with_domain(Domain::Py))
    }

    /// The plain text of every cell, row by row — the shape most tests here
    /// actually care about.
    fn cell_texts(directive: &Directive) -> Vec<Vec<String>> {
        let Directive::DataTable { rows, .. } = directive else {
            panic!("Expected DataTable directive, got {directive:?}");
        };
        rows.iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|cell| match cell.content.as_slice() {
                        [
                            Node::Paragraph {
                                content: inlines, ..
                            },
                        ] => inlines
                            .iter()
                            .map(|inline| match inline {
                                InlineNode::Text(text) => text.clone(),
                                other => format!("{other:?}"),
                            })
                            .collect(),
                        [] => String::new(),
                        other => format!("{other:?}"),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn test_parse_csv_table_basic_inline_data() {
        // Given
        let body_lines = vec!["   Fruit, Colour", "   Apple, Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            cell_texts(&directive),
            vec![vec!["Fruit", "Colour"], vec!["Apple", "Red"]]
        );
        let Directive::DataTable {
            source,
            header_rows,
            ..
        } = directive
        else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(source, TableSource::Csv);
        assert_eq!(header_rows, 0);
    }

    #[test]
    fn test_parse_csv_table_with_title() {
        // Given
        let body_lines = vec!["   Apple, Red"];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When
        let ctx = ParseCtx::with_domain(Domain::Py);
        let written = crate::directives::rst_block::written_after_blank(&body_lines);
        let invocation = crate::directives::rst_block::test_invocation(
            "csv-table",
            &CSV_TABLE_SPEC,
            "Popular Fruits",
            &written,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_csv_table(&invocation, &mut section_levels, &mut diagnostics);

        // Then
        let Directive::DataTable { title, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(
            title,
            Some(vec![rinx_ast::InlineNode::Text(
                "Popular Fruits".to_string()
            )])
        );
    }

    #[test]
    fn test_parse_csv_table_reads_every_shared_option() {
        // Given
        let body_lines = vec![
            "   :header-rows: 1",
            "   :stub-columns: 1",
            "   :widths: 30 70",
            "   :width: 50%",
            "   :align: center",
            "   :class: compact",
            "   :name: fruit-csv",
            "",
            "   Fruit, Colour",
            "   Apple, Red",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Directive::DataTable {
            header_rows,
            stub_columns,
            widths,
            width,
            align,
            classes,
            name,
            ..
        } = directive
        else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(header_rows, 1);
        assert_eq!(stub_columns, 1);
        assert_eq!(widths, Some(TableWidths::Explicit(vec![30, 70])));
        assert_eq!(width, Some("50%".to_string()));
        assert_eq!(align, Some(TableAlign::Center));
        assert_eq!(classes, vec!["compact".to_string()]);
        assert_eq!(name, Some(TargetName::new("fruit-csv").into()));
    }

    #[test]
    fn test_parse_csv_table_header_option_prepends_rows_and_counts_as_header() {
        // Given
        let body_lines = vec!["   :header: Fruit, Colour", "", "   Apple, Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            cell_texts(&directive),
            vec![vec!["Fruit", "Colour"], vec!["Apple", "Red"]]
        );
        let Directive::DataTable { header_rows, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(header_rows, 1);
    }

    #[test]
    fn test_parse_csv_table_header_option_over_two_lines_is_two_rows() {
        // Given
        let body_lines = vec![
            "   :header: Fruit, Colour",
            "      Name, Hue",
            "",
            "   Apple, Red",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            cell_texts(&directive),
            vec![
                vec!["Fruit", "Colour"],
                vec!["Name", "Hue"],
                vec!["Apple", "Red"]
            ]
        );
        let Directive::DataTable { header_rows, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(header_rows, 2);
    }

    #[test]
    fn test_parse_csv_table_header_option_adds_to_header_rows_option() {
        // Given
        let body_lines = vec![
            "   :header: Fruit, Colour",
            "   :header-rows: 1",
            "",
            "   Citrus, Group",
            "   Lemon, Yellow",
        ];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Directive::DataTable { header_rows, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert_eq!(header_rows, 2);
    }

    #[test]
    fn test_parse_csv_table_pads_short_rows_to_the_widest_row() {
        // Given
        let body_lines = vec!["   a, b, c", "   d, e"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            cell_texts(&directive),
            vec![vec!["a", "b", "c"], vec!["d", "e", ""]]
        );
    }

    #[test]
    fn test_parse_csv_table_keeps_a_comma_inside_a_quoted_field() {
        // Given
        let body_lines = vec!["   \"Apple, Braeburn\", Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(cell_texts(&directive), vec![vec!["Apple, Braeburn", "Red"]]);
    }

    #[test]
    fn test_parse_csv_table_honours_the_delim_option() {
        // Given
        let body_lines = vec!["   :delim: ;", "", "   Apple; Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(cell_texts(&directive), vec![vec!["Apple", "Red"]]);
    }

    #[test]
    fn test_parse_csv_table_honours_the_quote_option() {
        // Given
        let body_lines = vec!["   :quote: '", "", "   'Apple, Braeburn', Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(cell_texts(&directive), vec![vec!["Apple, Braeburn", "Red"]]);
    }

    #[test]
    fn test_parse_csv_table_accepts_the_keepspace_flag() {
        // Given — `:keepspace:` takes no value; what it changes is the field
        // text handed to the block parser, which is asserted directly in
        // `csv_dialect`'s tests. Here it only has to be recognized rather
        // than reported as an unknown option. The preserved leading spaces
        // are then genuinely significant to the cell's own RST re-parse —
        // they read as indentation, so the second cell becomes a block quote
        // around its text, exactly as real Sphinx would render it.
        let body_lines = vec!["   :keepspace:", "", "   Apple,   Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Directive::DataTable { rows, .. } = &directive else {
            panic!("Expected DataTable directive, got {directive:?}");
        };
        assert_eq!(
            rows[0].cells[1].content,
            vec![Node::BlockQuote {
                content: vec![Node::paragraph(vec![InlineNode::Text("Red".to_string())])],
                attribution: None,
                block: None,
                classes: Vec::new(),
            }]
        );
    }

    #[test]
    fn test_parse_csv_table_cell_content_is_parsed_as_rst() {
        // Given
        let body_lines = vec!["   *emphasis*, plain"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Directive::DataTable { rows, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert!(
            matches!(
                rows[0].cells[0].content.as_slice(),
                [Node::Paragraph { content: inlines, .. }] if matches!(inlines.as_slice(), [InlineNode::Emphasis(_)])
            ),
            "expected emphasis, got {:?}",
            rows[0].cells[0].content
        );
    }

    #[test]
    fn test_parse_csv_table_empty_field_becomes_an_empty_cell() {
        // Given
        let body_lines = vec!["   Apple,"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Directive::DataTable { rows, .. } = directive else {
            panic!("Expected DataTable directive");
        };
        assert!(rows[0].cells[1].content.is_empty());
    }

    #[test]
    fn test_parse_csv_table_reads_the_file_option() {
        // Given
        let loader = FakeCsvFiles::with("data/fruits.csv", "Apple, Red\nBanana, Yellow\n");
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let body_lines = vec!["   :file: data/fruits.csv"];

        // When
        let (directive, diagnostics) = parse_with(&body_lines, &ctx);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            cell_texts(&directive),
            vec![vec!["Apple", "Red"], vec!["Banana", "Yellow"]]
        );
    }

    #[test]
    fn test_parse_csv_table_reports_an_unreadable_file() {
        // Given
        let loader = FakeCsvFiles::with("data/fruits.csv", "Apple, Red\n");
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let body_lines = vec!["   :file: data/missing.csv"];

        // When
        let (directive, diagnostics) = parse_with(&body_lines, &ctx);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("data/missing.csv"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { name, .. } if name == "csv-table"));
    }

    #[test]
    fn test_parse_csv_table_rejects_a_file_option_without_a_loader() {
        // Given — the default context has no filesystem access.
        let body_lines = vec!["   :file: data/fruits.csv"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        // The loader is shared with `.. include::` and so cannot name the
        // option; the directive that asked wraps its own name around it.
        let message = &diagnostics[0].message;
        assert!(message.starts_with("csv-table: "), "{message}");
        assert!(message.contains("data/fruits.csv"), "{message}");
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_rejects_the_url_option() {
        // Given
        let body_lines = vec!["   :url: https://example.com/fruits.csv"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains(":url:"),
            "{}",
            diagnostics[0].message
        );
        assert!(
            diagnostics[0].message.contains("hermetic"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_rejects_both_file_and_inline_content() {
        // Given
        let loader = FakeCsvFiles::with("data/fruits.csv", "Apple, Red\n");
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let body_lines = vec!["   :file: data/fruits.csv", "", "   Banana, Yellow"];

        // When
        let (directive, diagnostics) = parse_with(&body_lines, &ctx);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("both"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_rejects_a_directive_with_no_data_at_all() {
        // Given
        let body_lines: Vec<&str> = Vec::new();

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("no table data"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_accepts_a_utf8_encoding() {
        // Given
        let loader = FakeCsvFiles::with("data/fruits.csv", "Äpfel, Rot\n");
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let body_lines = vec!["   :file: data/fruits.csv", "   :encoding: UTF-8"];

        // When
        let (directive, diagnostics) = parse_with(&body_lines, &ctx);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(cell_texts(&directive), vec![vec!["Äpfel", "Rot"]]);
    }

    #[test]
    fn test_parse_csv_table_rejects_a_non_utf8_encoding() {
        // Given
        let loader = FakeCsvFiles::with("data/fruits.csv", "Apple, Red\n");
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let body_lines = vec!["   :file: data/fruits.csv", "   :encoding: latin-1"];

        // When
        let (directive, diagnostics) = parse_with(&body_lines, &ctx);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("latin-1"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_rejects_more_header_rows_than_rows() {
        // Given
        let body_lines = vec!["   :header-rows: 3", "", "   Apple, Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("header row"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_rejects_more_stub_columns_than_columns() {
        // Given
        let body_lines = vec!["   :stub-columns: 3", "", "   Apple, Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains(":stub-columns:"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_reports_malformed_data() {
        // Given — a quoted field that is never closed.
        let body_lines = vec!["   \"unterminated, Red", "   Apple, Red"];

        // When
        let (directive, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("malformed CSV"),
            "{}",
            diagnostics[0].message
        );
        assert!(matches!(directive, Directive::Malformed { .. }));
    }

    #[test]
    fn test_parse_csv_table_reports_malformed_header_data() {
        // Given
        let body_lines = vec!["   :header: \"unterminated", "", "   Apple, Red"];

        // When
        let (_, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains(":header:"),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_parse_csv_table_emits_diagnostic_for_unknown_option() {
        // Given
        let body_lines = vec!["   :bogus: x", "", "   Apple, Red"];

        // When
        let (_, diagnostics) = parse(&body_lines);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0]
                .message
                .contains("Invalid or non-standard Sphinx csv-table option"),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_parse_csv_table_via_full_parse_pipeline() {
        // Given
        let input = "\
.. csv-table:: Fruit
   :header-rows: 1

   Fruit, Colour
   Apple, Red
";

        // When
        let doc = crate::parse_document("test.rst", input);

        // Then
        assert_eq!(doc.nodes.len(), 1);
        assert!(matches!(
            &doc.nodes[0],
            Node::Directive { directive: Directive::DataTable { source, title, header_rows, rows, .. }, .. }
                if *source == TableSource::Csv
                    && title.as_deref().map(rinx_ast::inline_plain_text).as_deref() == Some("Fruit")
                    && *header_rows == 1
                    && rows.len() == 2
        ));
    }

    #[test]
    fn test_check_encoding_accepts_the_utf8_family() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When / Then
        for encoding in ["utf-8", "UTF8", "us_ascii", "ascii"] {
            assert_eq!(
                check_encoding(Some(encoding), &mut diagnostics, None),
                Some(()),
                "{encoding} should be accepted"
            );
        }
        assert_eq!(check_encoding(None, &mut diagnostics, None), Some(()));
        assert!(diagnostics.is_empty());
    }

    /// `text` as the data of a table.
    fn data(text: &str) -> CsvData<'static> {
        CsvData {
            text: CsvText::of_file(text),
            ctx: ParseCtx::default(),
        }
    }

    /// What the fields of `rows` say.
    fn field_texts<'r>(rows: &'r CsvRows<'_>) -> Vec<Vec<&'r str>> {
        let rows = rows.rows.iter();
        rows.map(|row| row.fields.iter().map(CsvField::as_str).collect())
            .collect()
    }

    #[test]
    fn test_collect_csv_rows_pads_every_row_to_the_widest() {
        // Given
        let mut diagnostics = Diagnostics::default();
        let body = data("a,b,c\nd\n");

        // When
        let rows = collect_csv_rows(&body, None, &CsvDialect::default(), &mut diagnostics, None)
            .expect("well-formed CSV");

        // Then
        assert_eq!(field_texts(&rows), [["a", "b", "c"], ["d", "", ""]]);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_collect_csv_rows_puts_header_rows_first() {
        // Given
        let mut diagnostics = Diagnostics::default();
        let (body, header) = (data("Apple,Red\n"), data("Fruit,Colour"));

        // When
        let rows = collect_csv_rows(
            &body,
            Some(&header),
            &CsvDialect::default(),
            &mut diagnostics,
            None,
        )
        .expect("well-formed CSV");

        // Then
        assert_eq!(field_texts(&rows), [["Fruit", "Colour"], ["Apple", "Red"]]);
        assert_eq!(rows.of_header_option, 1);
    }

    #[test]
    fn test_csv_source_read_option_records_the_file() {
        // Given
        let mut source = CsvSource::default();

        // When
        source.read_option(CsvSourceOption::File("data/fruits.csv".to_string()));

        // Then
        assert_eq!(source.file.as_deref(), Some("data/fruits.csv"));
    }

    #[test]
    fn test_malformed_csv_table_carries_argument_and_body() {
        // Given
        let body_lines = ["", "   Apple, Red"];
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "csv-table",
            &CSV_TABLE_SPEC,
            "My Title",
            &body_lines,
            &mut Diagnostics::default(),
            &ctx,
        );

        // When
        let directive = malformed_csv_table(&invocation);

        // Then
        assert_eq!(
            directive,
            Directive::Malformed {
                name: "csv-table".to_string(),
                argument: "My Title".to_string(),
                body: "\nApple, Red".to_string(),
                source: ".. csv-table:: My Title\n\n   Apple, Red".to_string(),
                message: "csv-table: this data could not be read as a table".to_string(),
            }
        );
    }

    #[test]
    fn test_a_data_finding_is_reported_on_the_first_content_line() {
        // Given — more header rows asked for than the data has
        let input = "Intro.\n\n.. csv-table::\n   :header-rows: 5\n\n   a,b\n";

        // When / Then — the data's first line, never the option line
        assert_eq!(
            crate::diagnostics::lines_reported(input, DiagnosticCode::CsvHeaderRowsExceed),
            [6]
        );
    }
}
