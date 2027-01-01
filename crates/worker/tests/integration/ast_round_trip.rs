//! A document read back from its `.ast` is the document that was parsed.
//!
//! Every later build phase reads a `Document` from a `.ast`, while the
//! language server reads the one it just parsed. Were any of the document left
//! out of the file, the two would hold different documents, and code reading
//! the missing part would work in the editor and find nothing in the build.
//! What only the editor reads is the `rinx_ast::SourceMap` beside the
//! document instead, which has no wire form at all.

use std::path::{Path, PathBuf};

use rinx_ast::{Document, Domain};
use rinx_parser::{LoadedFile, ParseCtx, ParseFileLoader, Parsed, load_parser_config};

pub(crate) fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root exists")
}

/// Every document, in either format, under `examples/` and `docs/`, sorted.
pub(crate) fn corpus(root: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).expect("a readable directory") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                collect(&path, found);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "rst" || extension == "md")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    collect(&root.join("examples"), &mut found);
    collect(&root.join("docs"), &mut found);
    found.sort();
    found
}

/// Reads a file a directive names from beside the document, or beside the
/// fragment that named it, as the parse action's loader does — so a document
/// with `.. include::`s round-trips with its included files' table filled.
pub(crate) struct DiskFiles {
    document: String,
}

impl DiskFiles {
    pub(crate) fn beside(document: &Path) -> Self {
        Self {
            document: document.to_string_lossy().into_owned(),
        }
    }
}

impl ParseFileLoader for DiskFiles {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let resolved = rinx_ast::resolve_from_document(
            path,
            rinx_ast::WrittenIn::new(relative_to.unwrap_or(&self.document), None),
        )
        .map_err(|above| above.to_string())?;
        let id = resolved.to_string_lossy().into_owned();
        std::fs::read_to_string(&resolved)
            .map(|text| LoadedFile { id, text })
            .map_err(|error| error.to_string())
    }
}

/// The table `[myst]` with each extension of Markdown rinx has.
pub(crate) const ALL_EXTENSIONS: &str = r#"[myst]
enable_extensions = [
    "alert", "amsmath", "attrs_block", "attrs_inline", "colon_fence", "deflist", "dollarmath",
    "gfm_autolink", "html_admonition", "html_image", "linkify", "replacements", "smartquotes",
    "strikethrough", "substitution", "tasklist",
]
"#;

/// `document` parsed as the build's parse action parses it.
pub(crate) fn parse_from_disk(document: &Path) -> Parsed {
    let text = std::fs::read_to_string(document).expect("a readable document");
    let files = DiskFiles::beside(document);
    let ctx = ParseCtx::new(Domain::Py, &files);
    rinx_parser::parse(&files.document, &text, &ctx)
}

/// `document` parsed, and the document the `.ast` it would write reads back
/// as.
fn parsed_and_read_back(document: &Path) -> (Document, Document) {
    let parsed = parse_from_disk(document).document;
    let ast = serde_json::to_string(&parsed).expect("the document serializes");
    let read_back = serde_json::from_str(&ast).expect("the `.ast` deserializes");
    (parsed, read_back)
}

#[test]
fn test_directives_in_markdown_read_back_as_they_were_parsed() {
    // Given directives as Markdown writes them, one that is wrong and one in
    // reStructuredText
    let text = "````{admonition} *A*\n---\nclass: b\n---\n[c]\n\n[c]: https://d.org\n\n\
                ```{list-table}\n* - a\n  - b\n```\n````\n\n> ```{none} d\n> :e: f\n> ```\n\n\
                ```{eval-rst}\n.. py:function:: f(a)\n\n   *g*\n```\n";
    let parsed = rinx_parser::parse("a.md", text, &ParseCtx::default()).document;
    assert_eq!(parsed.nodes.len(), 3);

    // When
    let ast = serde_json::to_string(&parsed).expect("the document serializes");
    let read_back: Document = serde_json::from_str(&ast).expect("the `.ast` deserializes");

    // Then
    assert_eq!(read_back, parsed);
}

#[test]
fn test_the_extensions_of_markdown_read_back_as_they_were_parsed() {
    // Given something of each extension
    let text = "> [!TIP]\n> a\n\n\\begin{align}a\\end{align}\n\n{#i .b}\n[c]{.d} $e$\n\n\
                $$f$$ (g)\n\n:::{note}\nh\n:::\n\nj\n: k\n: l\n\nwww.m.org n.org -- \"o\" (c)\n\n\
                <div class=\"admonition\">p</div>\n\n<img src=\"q.png\" width=\"9\">\n\n\
                ~~r~~ {{ s }}\n\n{{ s }}\n\n- [x] t\n\n| u |\n| -: |\n| v |\n";
    let config = load_parser_config(&format!(
        "{ALL_EXTENSIONS}[myst.substitutions]\ns = \"*t*\""
    ))
    .expect("a configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let parsed = rinx_parser::parse("a.md", text, &ctx).document;
    assert_eq!(parsed.diagnostics, [], "all of it is read");

    // When
    let ast = serde_json::to_string(&parsed).expect("the document serializes");
    let read_back: Document = serde_json::from_str(&ast).expect("the `.ast` deserializes");

    // Then
    assert_eq!(read_back, parsed);
    for node in [
        "DefinitionList",
        "Math",
        "checkbox",
        "Strikethrough",
        "Emphasis",
    ] {
        assert!(ast.contains(node), "{node}: {ast}");
    }
}

#[test]
fn test_links_in_markdown_read_back_as_they_were_parsed() {
    // Given one of each kind, and names no encoding may change
    let text = "[*a*](b.md#c \"d\") [](#e%20f) <project:g.md> [](path:h.txt) [i][j]\n\
                [](inv:k:std:label#l*) [](#a%2Fb) [](m%23n.md) <https://o.org>\n\n\
                [j]: p#q\n\n(r)=\n# S\n";
    let parsed = rinx_parser::parse("a.md", text, &ParseCtx::default()).document;

    // When
    let ast = serde_json::to_string(&parsed).expect("the document serializes");
    let read_back: Document = serde_json::from_str(&ast).expect("the `.ast` deserializes");

    // Then
    assert_eq!(read_back, parsed);
    assert_eq!(ast.matches("MarkdownLink").count(), 8);
}

#[test]
fn test_every_corpus_document_reads_back_from_its_ast_as_it_was_parsed() {
    // Given
    let root = repository_root();
    let documents = corpus(&root);
    assert!(documents.len() > 50, "found only {documents:?}");

    // When
    let differing: Vec<String> = documents
        .iter()
        .filter(|document| {
            let (parsed, read_back) = parsed_and_read_back(document);
            parsed != read_back
        })
        .map(|document| document.display().to_string())
        .collect();

    // Then
    assert_eq!(differing, Vec::<String>::new());
}

#[test]
fn test_an_included_fragment_reads_back_with_its_file_table() {
    // Given the example document that includes fragments
    let including = repository_root().join("docs/features/structure/includes.rst");

    // When
    let (parsed, read_back) = parsed_and_read_back(&including);

    // Then — the comparison above covers the include path too
    assert!(!parsed.source_files.is_empty(), "{}", including.display());
    assert_eq!(parsed, read_back);
}
