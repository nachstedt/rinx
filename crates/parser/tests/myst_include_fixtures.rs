//! The includes of `MyST-Parser`'s own tests: what each brings in, and where a
//! problem in an included file is reported. `tests/myst/README.md` says where
//! they are from.

use rinx_ast::{DiagnosticCode, Directive, Domain, Node, inline_plain_text};
use rinx_parser::{LoadedFile, ParseCtx, ParseFileLoader, parse};

const INCLUDES: &str = include_str!("myst/mock_include.md");
const ERRORS: &str = include_str!("myst/mock_include_errors.md");

/// The files MyST-Parser's `test_include_directive.py` writes for the cases of
/// [`INCLUDES`].
const FILES: &[(&str, &str)] = &[("other.md", "a\nb\nc"), ("fmatter.md", "---\na: 1\n---\nb")];

/// Those for the cases of [`ERRORS`].
const FILES_WITH_ERRORS: &[(&str, &str)] = &[
    ("bad.md", "{a}`b`"),
    ("bad_line3.md", "line one\n\n{a}`b`\n"),
    ("bad_skipped.md", "skipped\nskipped2\n\n{a}`b`\n"),
    ("bad_frontmatter.md", "---\nx: 1\n---\n\n{a}`b`\n"),
    ("bad_inner.md", "inner one\n\n{a}`b`\n"),
    (
        "bad_outer.md",
        "outer line\n\n```{include} bad_inner.md\n```\n",
    ),
    (
        "bad_after.md",
        "line one\nline two\nSTART-HERE\nline four\n{a}`b`",
    ),
    ("bad_marker2.md", "x\n<!-- a -->\n<!-- b -->\n\n{a}`b`\n"),
    ("bad_negative.md", "a\nb\nc\n\n{a}`b`\n"),
    ("bad_crlf.md", "a\r\nMARK\r\n\r\n{a}`b`\r\n"),
    ("bad_between.md", "a\nSTART\nmid\n\n{a}`b`\nEND\n{c}`d`\n"),
    ("bad_inner2.md", "skip\ninner\n\n{c}`d`\n"),
    (
        "bad_outer2.md",
        "outer\n\n```{include} bad_inner2.md\n:start-line: 1\n```\n\n{a}`b`\n",
    ),
];

/// The cases of [`ERRORS`] that differ, and why.
const DIFFERENT_ERRORS: &[(&str, &str)] = &[
    (
        "Error in include file with start-after:",
        "its role stands in a paragraph of two lines, and is reported on its own \
         line, 5, not the paragraph's",
    ),
    (
        "Error in include file with start-line and start-after:",
        "as the one before",
    ),
    (
        "No error when the start-after marker ends the file:",
        "options that select nothing are reported, as in reStructuredText",
    ),
];

/// Files at hand, each beside the page `test.md`.
struct Files(&'static [(&'static str, &'static str)]);

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let file = self.0.iter().find(|(name, _)| *name == path);
        let (id, text) = file.ok_or_else(|| "no such file".to_string())?;
        Ok(LoadedFile {
            id: (*id).to_string(),
            text: (*text).to_string(),
        })
    }

    fn document_id(&self) -> Option<String> {
        Some("test.md".to_string())
    }
}

/// The document `text` is as the page `test.md`.
fn document(text: &str, files: &Files) -> rinx_ast::Document {
    parse("test.md", text, &ParseCtx::new(Domain::Py, files)).document
}

/// The title, text and expectation of each case in `file`.
fn cases(file: &str) -> Vec<(&str, &str, &str)> {
    let mut cases = Vec::new();
    let mut parts: Vec<&str> = Vec::new();
    let (mut start, mut offset) = (0, 0);
    for line in file.split_inclusive('\n') {
        if line.trim_end() == "." {
            parts.push(file[start..offset].trim_end_matches('\n'));
            start = offset + line.len();
        }
        offset += line.len();
        if let [title, text, expected] = parts[..] {
            cases.push((title.trim(), text, expected));
            parts.clear();
        }
    }
    cases
}

/// The paragraphs and literal blocks docutils' `tree` has: which it is, and the
/// lines of its text.
fn docutils_blocks(tree: &str) -> Vec<(bool, Vec<String>)> {
    let mut blocks: Vec<(bool, Vec<String>)> = Vec::new();
    for line in tree.lines().skip(1).map(str::trim) {
        if line.starts_with("<paragraph") || line.starts_with("<literal_block") {
            blocks.push((line.starts_with("<literal"), Vec::new()));
        } else if let Some((_, lines)) = blocks.last_mut()
            && !line.is_empty()
            && !line.starts_with('<')
        {
            lines.push(line.to_string());
        }
    }
    blocks
}

/// Those of `document`, in the same form.
fn blocks(document: &rinx_ast::Document) -> Vec<(bool, Vec<String>)> {
    let of_node = |node: &Node| match node {
        Node::Paragraph { content, .. } => (false, inline_plain_text(content)),
        Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        } => (true, block.content.clone()),
        other => panic!("neither a paragraph nor a code block: {other:?}"),
    };
    let nodes = document.nodes.iter().map(of_node);
    nodes
        .map(|(is_literal, text)| (is_literal, text.lines().map(str::to_string).collect()))
        .collect()
}

/// The file, line and code that a line of docutils' report is about.
fn reported(line: &str) -> (String, u32, DiagnosticCode) {
    let mut parts = line.trim_start_matches("tmpdir/").splitn(3, ':');
    let mut part = || parts.next().expect("a file, a line and a message");
    let (file, number, message) = (part(), part(), part());
    let code = if message.contains("Unknown interpreted text role") {
        DiagnosticCode::InterpretedUnknownRole
    } else if message.contains("file not found") {
        DiagnosticCode::IncludeFileUnreadable
    } else {
        DiagnosticCode::DirectiveMissingArgument
    };
    (file.to_string(), number.parse().expect("a line"), code)
}

/// The same of what `document` reports.
fn diagnostics(document: &rinx_ast::Document) -> Vec<(String, u32, DiagnosticCode)> {
    let place = |diagnostic: &rinx_ast::Diagnostic| {
        let span = diagnostic.span.expect("a place");
        let file = span.file.map(|file| &document.source_files[file.index()]);
        let file = file.map_or_else(|| "test.md".to_string(), ToString::to_string);
        (file, span.start.line, diagnostic.code)
    };
    document.diagnostics.iter().map(place).collect()
}

#[test]
fn test_an_include_brings_in_what_it_does_in_myst_parser() {
    let cases = cases(INCLUDES);
    assert_eq!(cases.len(), 5);
    for (title, text, tree) in cases {
        // When
        let document = document(text, &Files(FILES));

        // Then
        assert_eq!(blocks(&document), docutils_blocks(tree), "{title}");
        assert_eq!(diagnostics(&document), [], "{title}");
    }
}

#[test]
fn test_a_problem_in_an_included_file_is_reported_where_myst_parser_does() {
    let cases = cases(ERRORS);
    assert_eq!(cases.len(), 17);
    for (title, text, report) in cases {
        // When
        let found = diagnostics(&document(text, &Files(FILES_WITH_ERRORS)));

        // Then
        let expected: Vec<_> = report.lines().map(reported).collect();
        let is_different = DIFFERENT_ERRORS.iter().any(|(name, _)| *name == title);
        assert_eq!(found != expected, is_different, "{title}: {found:?}");
    }
}

#[test]
fn test_cases_keeps_an_empty_expectation() {
    // Given / When / Then
    assert_eq!(
        cases("A:\n.\nb\n\nc\n.\n.\n\nD:\n.\ne\n.\nf\n.\n"),
        [("A:", "b\n\nc", ""), ("D:", "e", "f")]
    );
}

#[test]
fn test_docutils_blocks_and_reports_are_read() {
    // Given
    let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();

    // When / Then
    assert_eq!(
        docutils_blocks("<document>\n  <paragraph>\n    a\n\n    b\n  <literal_block x>\n    c"),
        [(false, lines("a\nb")), (true, lines("c"))]
    );
    assert_eq!(
        reported("tmpdir/a.md:3: (WARNING/2) Unknown interpreted text role \"a\"."),
        (
            "a.md".to_string(),
            3,
            DiagnosticCode::InterpretedUnknownRole
        )
    );
}
