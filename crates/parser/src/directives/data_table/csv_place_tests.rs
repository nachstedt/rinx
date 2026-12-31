//! Where the text in the cells of a `.. csv-table::` is said to be written.

use std::collections::HashMap;

use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};
use rinx_ast::{
    Child, DiagnosticCode, Domain, InlineNode, Position, Span, TokenKind, for_each_child,
    inline_nodes, walk_nodes,
};

/// Files by the path they are named by.
struct Files(HashMap<&'static str, &'static str>);

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let text = self.0.get(path).ok_or("no such file")?;
        Ok(LoadedFile {
            id: path.to_string(),
            text: (*text).to_string(),
        })
    }
}

/// What stands in the file at the place of each reference of the document
/// `path` with `text`, which can read `files`.
fn references_in(path: &str, text: &str, files: &[(&'static str, &'static str)]) -> Vec<String> {
    let files = Files(files.iter().copied().collect());
    let ctx = ParseCtx::new(Domain::Py, &files);
    let parsed = crate::parse(path, text, &ctx);
    let mut spans = Vec::new();
    walk_nodes(&parsed.document.nodes, &mut |node| {
        for_each_child(node, &mut |child| {
            if let Child::Inline(inlines) = child {
                spans.extend(inline_nodes(inlines).filter_map(InlineNode::span));
            }
        });
    });
    spans
        .into_iter()
        .map(|span| {
            let file = parsed.document.span_path(Some(span)).expect("a known file");
            let text = files.0.get(file).copied().unwrap_or(text);
            written_at(span, text)
        })
        .collect()
}

/// The characters of `text` in `span`.
fn written_at(span: Span, text: &str) -> String {
    let at = |position: Position| {
        let line_start: usize = text
            .split_inclusive('\n')
            .take(position.line as usize - 1)
            .map(|line| line.chars().count())
            .sum();
        line_start + position.column as usize - 1
    };
    let (start, end) = (at(span.start), at(span.end));
    text.chars().skip(start).take(end - start).collect()
}

#[test]
fn test_a_reference_in_a_cell_is_placed_at_its_characters() {
    let table = ".. csv-table::\n";
    for (case, text, expected) in [
        (
            "two in one cell behind non-ASCII text, and one in the last",
            format!("{table}\n   äöü, é :ref:`a` 日本 :ref:`b`, :ref:`c`\n"),
            vec![":ref:`a`", ":ref:`b`", ":ref:`c`"],
        ),
        (
            "quoted, behind spaces, with doubled quotes around and inside",
            format!("{table}\n   1,  \"\"\"x\"\" :ref:`a \"\"b\"\" <c>`\"\" :ref:`d`\", 2\n"),
            vec![":ref:`a \"\"b\"\" <c>`", ":ref:`d`"],
        ),
        (
            "another delimiter, quote and escape",
            format!(
                "{table}   :delim: ;\n   :quote: '\n   :escape: ^\n\n   a, b;'^'c^' :ref:`d`'\n"
            ),
            vec![":ref:`d`"],
        ),
        (
            "characters of several bytes behind an escape",
            format!(
                "{table}   :escape: ^\n   :header: \"^é :ref:`a`\"\n\n   \"^é^é x\n   a^😀 :ref:`b` ^é\"\n"
            ),
            vec![":ref:`a`", ":ref:`b`"],
        ),
        (
            "a quoted cell over several lines, one of them indented",
            format!("{table}\n   \"a\n   :ref:`b`\n\n     - :ref:`c`\", :ref:`d`\n"),
            vec![":ref:`b`", ":ref:`c`", ":ref:`d`"],
        ),
        (
            "`:header:`, beside its name and below",
            format!(
                "{table}   :header: :ref:`a`, \"b\"\n            1, :ref:`c`\n\n   :ref:`d`, 2\n"
            ),
            vec![":ref:`a`", ":ref:`c`", ":ref:`d`"],
        ),
        (
            "tabs between and before the cells",
            format!(
                "{table}\t:delim: tab\n\t:header: a\t:ref:`b`\n\n\tc\t\t:ref:`d`\tx :ref:`e`\n"
            ),
            vec![":ref:`b`", ":ref:`d`", ":ref:`e`"],
        ),
        (
            "tabs that are blanks",
            format!("{table}\n\ta\tb,\t:ref:`c`\n"),
            vec![":ref:`c`"],
        ),
        (
            "in a list in a note, and in a cell of another table",
            ".. note::\n\n   - x\n\n     .. csv-table::\n\n        a, :ref:`b`\n        \
             \".. csv-table::\n\n           1, \"\"q\"\"\"\"r :ref:`c`\"\"\"\n"
                .to_string(),
            vec![":ref:`b`", ":ref:`c`"],
        ),
        (
            "a grid table in a cell",
            format!("{table}\n   \"+----------+\n   | :ref:`a` |\n   +----------+\"\n"),
            vec![":ref:`a`"],
        ),
    ] {
        // Given / When
        let found = references_in("a.rst", &text, &[]);

        // Then
        assert_eq!(found, expected, "{case}");
    }
}

#[test]
fn test_a_reference_in_a_cell_of_markdown_is_placed_at_its_characters() {
    for (text, expected) in [
        (
            "> ```{csv-table}\n> :header: \"é {ref}`a`, {ref}`b`\"\n>\n> ä, \"\"\"x\"\" {ref}`c`\"\n> ```\n",
            vec!["{ref}`a`", "{ref}`b`", "{ref}`c`"],
        ),
        (
            "- x\n\n  ```{csv-table}\n  ---\n  header: |\n    a, {ref}`b`\n  ---\n  1, {ref}`c`\n  ```\n",
            vec!["{ref}`b`", "{ref}`c`"],
        ),
        (
            "```{eval-rst}\n.. csv-table::\n\n   a, :ref:`b`\n```\n",
            vec![":ref:`b`"],
        ),
    ] {
        // Given / When
        let found = references_in("a.md", text, &[]);

        // Then
        assert_eq!(found, expected, "{text}");
    }
}

#[test]
fn test_a_reference_in_a_cell_of_a_file_is_placed_in_the_file() {
    // Given a table reading a file, itself in a file that is included
    let files = [
        (
            "part.rst",
            "x\n\n.. csv-table::\n   :file: data.csv\n   :header: :ref:`h`\n",
        ),
        ("data.csv", "é,\"a \"\"b\"\"\n:ref:`c`\"\n\t:ref:`d`,2\n"),
    ];

    // When
    let found = references_in("a.rst", "Text.\n\n.. include:: part.rst\n", &files);

    // Then
    assert_eq!(found, [":ref:`h`", ":ref:`c`", ":ref:`d`"]);
}

#[test]
fn test_a_finding_in_a_cell_is_placed_and_can_be_silenced() {
    // Given
    let table = ".. csv-table::\n\n   a, :nosuch:`b`\n";
    let silenced = format!(".. noqa: interpreted.unknown-role\n\n{table}");

    // When
    let found = |text: &str| {
        let parsed = crate::parse("a.rst", text, &ParseCtx::default());
        let document = parsed.document;
        rinx_ast::retain_reportable(&document.diagnostics, &document.suppressions)
            .map(|found| (found.code, found.span.map(|span| written_at(span, text))))
            .collect::<Vec<_>>()
    };

    // Then
    let place = Some(":nosuch:`b`".to_string());
    assert_eq!(
        found(table),
        [(DiagnosticCode::InterpretedUnknownRole, place)]
    );
    assert_eq!(found(&silenced), []);
}

#[test]
fn test_the_names_in_a_cell_are_coloured() {
    // Given / When
    let parsed = crate::parse(
        "a.rst",
        ".. csv-table::\n\n   :ref:`b`\n",
        &ParseCtx::default(),
    );

    // Then
    let tokens = &parsed.source_map.syntax.tokens;
    assert!(tokens.iter().any(|token| token.kind == TokenKind::Role));
}
