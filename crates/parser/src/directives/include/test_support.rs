//! Documents parsed with files at hand, for the tests of `.. include::`.

use std::collections::HashMap;

use rinx_ast::{CodeBlock, DiagnosticCode, Directive, Domain, InlineNode, Node};

use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};

/// An in-memory stand-in for the worker's filesystem loader.
///
/// Resolution is deliberately trivial — the written path *is* the id — so
/// these tests exercise this module's logic rather than the loader's path
/// arithmetic, which `parse_files.rs` covers on its own.
pub(super) struct FakeFiles(HashMap<String, String>);

impl FakeFiles {
    pub(super) fn with(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
                .collect(),
        )
    }
}

impl ParseFileLoader for FakeFiles {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        self.0
            .get(path)
            .map(|text| LoadedFile {
                id: path.to_string(),
                text: text.clone(),
            })
            .ok_or_else(|| format!("cannot read '{path}': no such file"))
    }

    fn document_id(&self) -> Option<String> {
        Some("guide.rst".to_string())
    }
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
