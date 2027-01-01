//! Documents parsed with files at hand, for the tests of `.. include::`.

use rinx_ast::{WrittenIn, resolve_from_document};
use std::cell::Cell;
use std::collections::HashMap;

use rinx_ast::{
    CodeBlock, DiagnosticCode, Directive, Domain, InlineNode, Node, inline_nodes, inline_plain_text,
};

use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};

/// An in-memory stand-in for the worker's filesystem loader. A path resolves
/// from the file it is written in, and `document` is the one being parsed.
pub(super) struct FakeFiles {
    files: HashMap<String, String>,
    document: String,
    loads: Cell<usize>,
}

impl FakeFiles {
    pub(super) fn with(files: &[(&str, &str)]) -> Self {
        Self::of_document("guide.rst", files)
    }

    pub(super) fn of_document(document: &str, files: &[(&str, &str)]) -> Self {
        Self {
            files: files
                .iter()
                .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
                .collect(),
            document: document.to_string(),
            loads: Cell::new(0),
        }
    }

    /// How often a file was asked for.
    pub(super) fn loads(&self) -> usize {
        self.loads.get()
    }
}

impl ParseFileLoader for FakeFiles {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        self.loads.set(self.loads.get() + 1);
        let written_in = WrittenIn::new(relative_to.unwrap_or(&self.document), None);
        let id = resolve_from_document(path, written_in)
            .map_err(|above| format!("cannot read {above}"))?;
        let id = id.to_string_lossy().into_owned();
        self.files
            .get(&id)
            .map(|text| LoadedFile {
                id,
                text: text.clone(),
            })
            .ok_or_else(|| format!("cannot read '{path}': no such file"))
    }

    fn document_id(&self) -> Option<String> {
        Some(self.document.clone())
    }
}

/// Parses `text` as the document at `path`, whose suffix says its format.
pub(super) fn parse_at(path: &str, files: &[(&str, &str)], text: &str) -> crate::Parsed {
    let loader = FakeFiles::of_document(path, files);
    crate::parse(path, text, &ParseCtx::new(Domain::Py, &loader))
}

/// The document [`parse_at`] makes of a page `guide.md`.
pub(super) fn parse_markdown(files: &[(&str, &str)], text: &str) -> rinx_ast::Document {
    parse_at("guide.md", files, text).document
}

/// The level and the text of every heading of `document`.
pub(super) fn headings(document: &rinx_ast::Document) -> Vec<(u8, String)> {
    document
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::Heading { level, text, .. } => Some((*level, inline_plain_text(text))),
            _ => None,
        })
        .collect()
}

/// Every inline node of the paragraphs of `document`.
pub(super) fn inlines(document: &rinx_ast::Document) -> Vec<&InlineNode> {
    document
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::Paragraph { content, .. } => Some(inline_nodes(content)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Where each diagnostic of `document` is reported: its code, the file, empty
/// for the document itself, and the line and column.
pub(super) fn places(document: &rinx_ast::Document) -> Vec<(DiagnosticCode, &str, u32, u32)> {
    document
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span.expect("a place");
            let file = span
                .file
                .map_or("", |file| document.source_files[file.index()].as_str());
            (diagnostic.code, file, span.start.line, span.start.column)
        })
        .collect()
}

/// Parses a whole document through the public entry point, so the
/// multi-node splice is exercised the way the block loop drives it.
pub(super) fn parse_document(files: &[(&str, &str)], rst: &str) -> rinx_ast::Document {
    let loader = FakeFiles::with(files);
    let ctx = ParseCtx::new(Domain::Py, &loader);
    crate::parse("guide.rst", rst, &ctx).document
}

/// Where the markup of [`parse_document`]'s document was written.
pub(super) fn parse_source_map(files: &[(&str, &str)], rst: &str) -> rinx_ast::SourceMap {
    let loader = FakeFiles::with(files);
    let ctx = ParseCtx::new(Domain::Py, &loader);
    crate::parse("guide.rst", rst, &ctx).source_map
}

pub(super) fn codes(document: &rinx_ast::Document) -> Vec<DiagnosticCode> {
    document.diagnostics.iter().map(|d| d.code).collect()
}

/// The text of every paragraph in `nodes`, for asserting on spliced prose.
pub(super) fn paragraphs(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Paragraph {
                content: inline, ..
            } => Some(
                inline
                    .iter()
                    .map(|part| match part {
                        InlineNode::Text(text) => text.clone(),
                        other => format!("{other:?}"),
                    })
                    .collect::<String>(),
            ),
            _ => None,
        })
        .collect()
}

/// The first node of `document`, which must be a code block.
pub(super) fn first_code_block(document: &rinx_ast::Document) -> &CodeBlock {
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    block
}

/// The code block a file shown under `options` becomes, with the codes
/// reported for it.
pub(super) fn shown_with(options: &str) -> (CodeBlock, Vec<DiagnosticCode>) {
    let document = parse_document(
        &[("shared.txt", "one\ntwo\nthree\n")],
        &format!(".. include:: shared.txt\n{options}"),
    );
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.first()
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    (block.clone(), codes(&document))
}

/// The content of the code block `document` starts with.
pub(super) fn code_block_content(document: &rinx_ast::Document) -> &str {
    code_block_content_at(document, 0)
}

/// The content of the code block that is node `index` of `document`.
pub(super) fn code_block_content_at(document: &rinx_ast::Document, index: usize) -> &str {
    let Some(Node::Directive {
        directive: Directive::CodeBlock(block),
        ..
    }) = document.nodes.get(index)
    else {
        panic!("expected a code block, got {:?}", document.nodes);
    };
    &block.content
}
