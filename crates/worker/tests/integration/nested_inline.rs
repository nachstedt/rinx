//! Markup nested in emphasis and links, which reStructuredText cannot write
//! and Markdown can, in every phase after the parser.
//!
//! A phase that looks at the inline nodes of a text but not into them misses
//! a reference written in bold, and nothing says so. The first test therefore
//! asks for more than any one phase: with every text of the repository's own
//! documents made bold and emphasized, everything but the two tags is as it
//! was.

use std::path::Path;

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::{
    ChildMut, Directive, Document, HyperlinkTarget, InlineNode, InventorySelector, LinkDestination,
    Node, Position, SourceMap, Span, explicit_targets, for_each_child_mut,
    for_each_inline_list_mut, inline_nodes,
};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_parser::Parsed;

use super::ast_round_trip::{corpus, parse_from_disk, repository_root};

/// Puts every text of `nodes` in strong emphasis and emphasis. A text that is
/// missing, such as a button's label, stays missing.
fn wrap(nodes: &mut [Node]) {
    for_each_inline_list_mut(nodes, &mut |inlines| {
        if inlines.is_empty() {
            return;
        }
        let content = std::mem::take(inlines);
        *inlines = vec![InlineNode::Strong(vec![InlineNode::Emphasis(content)])];
    });
}

/// Undoes [`wrap`].
fn unwrap(nodes: &mut [Node]) {
    for_each_inline_list_mut(nodes, &mut |inlines| {
        if inlines.is_empty() {
            return;
        }
        for _ in 0..2 {
            let content = inlines[0].children_mut().expect("a wrapped text");
            *inlines = std::mem::take(content);
        }
    });
}

/// Empties every code block of `nodes`, which hold no inline content:
/// highlighting them would take most of the time of rendering a page.
fn empty_code_blocks(nodes: &mut [Node]) {
    for node in nodes {
        if let Node::Directive { directive, .. } = node {
            match directive {
                Directive::CodeBlock(block) => block.content.clear(),
                Directive::RstExample(example) => example.code.content.clear(),
                Directive::MarkupExample(example) => {
                    example.rst.content.clear();
                    example.myst.content.clear();
                }
                _ => {}
            }
        }
        for_each_child_mut(node, &mut |child| {
            if let ChildMut::Nodes(children) = child {
                empty_code_blocks(children);
            }
        });
    }
}

/// `path` parsed, without its code.
fn parse_without_code(path: &Path) -> Parsed {
    let mut parsed = parse_from_disk(path);
    empty_code_blocks(&mut parsed.document.nodes);
    parsed
}

/// The index of `documents`, and what building it reported.
fn index_of(documents: &[Document]) -> (ProjectIndex, String) {
    let settings = IndexSettings::new("index");
    let built = build_project_index_reporting(documents, &settings, &EntitySchema::default());
    let reported = format!("{:?}", built.diagnostics);
    (built.index, reported)
}

#[test]
fn test_wrapping_every_text_in_markup_changes_nothing_else() {
    // Given
    let paths = corpus(&repository_root());
    let (plain, source_maps): (Vec<Document>, Vec<SourceMap>) = paths
        .iter()
        .map(|path| parse_without_code(path))
        .map(|parsed| (parsed.document, parsed.source_map))
        .unzip();
    let mut wrapped: Vec<Document> = paths
        .iter()
        .map(|path| parse_without_code(path).document)
        .collect();
    for document in &mut wrapped {
        wrap(&mut document.nodes);
    }

    // When
    let (plain_index, plain_reported) = index_of(&plain);
    let (mut wrapped_index, wrapped_reported) = index_of(&wrapped);

    // Then — the index holds updates' bodies, which are wrapped as well
    for update in &mut wrapped_index.entity_updates {
        unwrap(&mut update.update.body);
    }
    assert!(wrapped_index == plain_index, "the index differs");
    assert_eq!(wrapped_reported, plain_reported);

    for ((plain, wrapped), source_map) in plain.iter().zip(&wrapped).zip(&source_maps) {
        let path = &plain.path;
        assert_eq!(
            explicit_targets(&wrapped.nodes),
            explicit_targets(&plain.nodes),
            "{path}"
        );
        assert_eq!(
            format!("{:?}", rinx_analyzer::required_declarations(wrapped)),
            format!("{:?}", rinx_analyzer::required_declarations(plain)),
            "{path}"
        );
        assert_eq!(
            rinx_renderer::written_uses(wrapped, source_map),
            rinx_renderer::written_uses(plain, source_map),
            "{path}"
        );

        let expected = rinx_renderer::render(plain, &plain_index, path);
        let output = rinx_renderer::render(wrapped, &plain_index, path);
        let html = output
            .html
            .replace("<strong><em>", "")
            .replace("</em></strong>", "");
        assert!(html == expected.html, "{path}: the page differs");
        assert_eq!(
            format!("{:?}", output.broken_links),
            format!("{:?}", expected.broken_links),
            "{path}"
        );
    }
}

/// A span on `line`, from column `start` to column `end`.
fn on_line(line: u32, start: u32, end: u32) -> Span {
    Span::new(Position::new(line, start), Position::new(line, end))
}

fn text(text: &str) -> InlineNode {
    InlineNode::Text(text.to_string())
}

/// A bare `:ref:` to `target`.
fn reference(target: &str) -> InlineNode {
    InlineNode::Reference {
        display: None,
        target: target.to_string(),
        link: true,
        span: Some(on_line(5, 8, 20)),
        inventory: InventorySelector::Any,
    }
}

/// A link to `uri` showing `content`.
fn link(content: Vec<InlineNode>, uri: &str) -> InlineNode {
    InlineNode::Hyperlink {
        text: content,
        target: HyperlinkTarget::embedded(LinkDestination::Uri(uri.to_string())),
        span: Some(on_line(5, 1, 40)),
    }
}

/// The page of a document whose section "Set up" is labelled `setup`, below a
/// paragraph of `content`, and how many broken links it reports.
fn page(content: Vec<InlineNode>) -> (String, usize) {
    let source = "x\n\n.. _setup:\n\nSet up\n------\n";
    let mut document =
        rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;
    document.nodes[0] = Node::paragraph(content);
    let documents = [document];
    let (index, _) = index_of(&documents);
    let output = rinx_renderer::render(&documents[0], &index, "page.rst");
    (output.html, output.broken_links.len())
}

#[test]
fn test_a_reference_in_bold_in_a_link_shows_its_title_and_leaves_the_link_whole() {
    // Given — [see **{ref}`setup`** `now`](https://e.example)
    let content = vec![link(
        vec![
            text("see "),
            InlineNode::Strong(vec![reference("setup")]),
            InlineNode::Literal("<now>".to_string()),
        ],
        "https://e.example",
    )];

    // When
    let (html, broken) = page(content);

    // Then
    assert!(
        html.contains(
            "<a href=\"https://e.example\">see <strong>Set up</strong>\
             <code>&lt;now&gt;</code></a>"
        ),
        "{html}"
    );
    assert_eq!(broken, 0);
}

#[test]
fn test_a_broken_reference_in_a_link_is_reported_and_drawn_as_broken() {
    // Given
    let content = vec![link(vec![reference("nowhere")], "https://e.example")];

    // When
    let (html, broken) = page(content);

    // Then
    assert!(
        html.contains(
            "<a href=\"https://e.example\"><span class=\"broken-link\">nowhere</span></a>"
        ),
        "{html}"
    );
    assert_eq!(broken, 1);
}

#[test]
fn test_a_link_in_a_link_and_a_linked_image_in_one_keep_the_outer_link_only() {
    // Given
    let mut image = rinx_ast::ImageOptions::new(rinx_ast::AssetUri::new("https://e.example/a.png"));
    image.target = Some(rinx_ast::ImageTarget::Uri(
        "https://e.example/a>b".to_string(),
    ));
    let content = vec![link(
        vec![
            InlineNode::Emphasis(vec![link(vec![text("inner")], "https://inner.example")]),
            InlineNode::InlineImage(Box::new(image)),
        ],
        "https://outer.example",
    )];
    assert_eq!(inline_nodes(&content).count(), 5);

    // When
    let (html, _) = page(content);

    // Then
    assert!(
        html.contains("<a href=\"https://outer.example\"><em>inner</em><img "),
        "{html}"
    );
    assert!(!html.contains("inner.example"), "{html}");
    assert!(!html.contains("a&gt;b"), "{html}");
}
