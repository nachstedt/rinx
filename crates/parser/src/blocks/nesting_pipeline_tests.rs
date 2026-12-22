//! The limit on how deep blocks nest, through the whole parser: which
//! markup counts towards it, and what becomes of the blocks past it.

use rinx_ast::{
    Child, DiagnosticCode, Directive, Document, Domain, LineBlockItem, Node, Position, Span,
    for_each_child,
};

use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};
use crate::nesting::MAX_NESTING;

use super::parse_document;

/// `text` inside `levels` list items, all of them opened on one line.
fn list_items(levels: usize, text: &str) -> String {
    "- ".repeat(levels) + text + "\n"
}

fn codes(document: &Document) -> Vec<DiagnosticCode> {
    document.diagnostics.iter().map(|d| d.code).collect()
}

/// How many blocks the innermost of `nodes` is nested in.
fn depth(nodes: &[Node]) -> usize {
    let mut deepest = 0;
    for node in nodes {
        for_each_child(node, &mut |child| {
            if let Child::Nodes(children) = child {
                deepest = deepest.max(1 + depth(children));
            }
        });
    }
    deepest
}

/// The source quoted by each refused block in `nodes`, nested ones included.
fn refused(nodes: &[Node]) -> Vec<&str> {
    let mut found = Vec::new();
    rinx_ast::walk_nodes(nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::RefusedSource { source, .. },
            ..
        } = node
        {
            found.push(source.as_str());
        }
    });
    found
}

#[test]
fn test_blocks_nested_as_deep_as_the_limit_are_read() {
    // Given
    let text = list_items(MAX_NESTING, "a");

    // When
    let document = parse_document("test.rst", &text);

    // Then
    assert_eq!(codes(&document), []);
    assert_eq!(depth(&document.nodes), MAX_NESTING);
}

#[test]
fn test_blocks_nested_past_the_limit_are_reported_and_quoted() {
    // Given
    for (levels, source) in [
        (MAX_NESTING + 1, "a".to_string()),
        (MAX_NESTING + 3, "- - a".to_string()),
        (5000, "- ".repeat(5000 - MAX_NESTING - 1) + "a"),
    ] {
        // When
        let document = parse_document("test.rst", &list_items(levels, "a"));

        // Then
        assert_eq!(
            codes(&document),
            [DiagnosticCode::BlockDepthExceeded],
            "{levels}"
        );
        let column = u32::try_from(2 * (MAX_NESTING + 1) + 1).unwrap();
        let end = column + u32::try_from(source.len()).unwrap();
        assert_eq!(
            document.diagnostics[0].span,
            Some(Span::new(Position::new(1, column), Position::new(1, end))),
            "{levels}"
        );
        assert_eq!(refused(&document.nodes), [source], "{levels}");
    }
}

#[test]
fn test_refused_blocks_are_quoted_with_their_own_indentation() {
    // Given
    let margin = " ".repeat(2 * (MAX_NESTING + 1));
    let text = list_items(MAX_NESTING + 1, "a") + &format!("\n{margin}* b\n\n{margin}  c\n");

    // When
    let document = parse_document("test.rst", &format!("{text}\nAfter.\n"));

    // Then
    assert_eq!(refused(&document.nodes), ["a\n\n* b\n\n  c"]);
    assert!(matches!(
        document.nodes.last(),
        Some(Node::Paragraph { .. })
    ));
}

#[test]
fn test_an_empty_item_past_the_limit_is_no_nested_block() {
    // Given
    let text = "- ".repeat(MAX_NESTING + 1);

    // When
    let document = parse_document("test.rst", &text);

    // Then
    assert_eq!(codes(&document), []);
}

#[test]
fn test_a_noqa_before_the_outermost_block_covers_the_refused_one() {
    // Given
    let list = list_items(MAX_NESTING + 1, "a");

    // When
    let document = parse_document(
        "test.rst",
        &format!(".. noqa: block.depth-exceeded\n\n{list}"),
    );

    // Then
    assert_eq!(
        rinx_ast::retain_reportable(&document.diagnostics, &document.suppressions).count(),
        0
    );
}

/// Files `0.rst`, `1.rst` and so on, each including the next inside
/// `levels` list items.
struct IncludeChain {
    levels: usize,
}

impl ParseFileLoader for IncludeChain {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let number: usize = path.trim_end_matches(".rst").parse().unwrap();
        Ok(LoadedFile {
            id: path.to_string(),
            text: list_items(self.levels, &format!(".. include:: {}.rst", number + 1)),
        })
    }
}

#[test]
fn test_included_files_continue_the_nesting_they_are_included_at() {
    // Given — a chain of the 16 files the parser follows, which is 1600 lists
    let files = IncludeChain { levels: 100 };
    let ctx = ParseCtx::new(Domain::Py, &files);

    // When
    let document = crate::parse("test.rst", ".. include:: 0.rst\n", &ctx).document;

    // Then — the include is one level itself
    assert_eq!(codes(&document), [DiagnosticCode::BlockDepthExceeded]);
    assert_eq!(depth(&document.nodes), MAX_NESTING);
    assert_eq!(document.source_files, ["0.rst"]);
}

/// How deep the lines of `items` nest.
fn line_depth(items: &[LineBlockItem]) -> usize {
    items
        .iter()
        .map(|item| match item {
            LineBlockItem::Line(_) => 0,
            LineBlockItem::Nested(nested) => 1 + line_depth(nested),
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn test_the_lines_of_a_line_block_nest_as_deep_as_blocks_do() {
    // Given — each line indented past the one above
    let line_block = |levels: usize| {
        let lines: Vec<String> = (0..=levels)
            .map(|level| format!("| {}line", " ".repeat(level)))
            .collect();
        lines.join("\n")
    };
    for (levels, expected, expected_codes) in [
        (MAX_NESTING, MAX_NESTING, vec![]),
        (
            MAX_NESTING + 1,
            MAX_NESTING,
            vec![DiagnosticCode::BlockDepthExceeded],
        ),
        (5000, MAX_NESTING, vec![DiagnosticCode::BlockDepthExceeded]),
    ] {
        // When
        let document = parse_document("test.rst", &line_block(levels));

        // Then — no line is lost
        let [Node::LineBlock { items, .. }] = &document.nodes[..] else {
            panic!("expected one line block, got {:?}", document.nodes);
        };
        assert_eq!(line_depth(items), expected, "{levels}");
        assert_eq!(codes(&document), expected_codes, "{levels}");
        let mut lines = 0;
        for_each_child(&document.nodes[0], &mut |_| lines += 1);
        assert_eq!(lines, levels + 1);
    }
}

#[test]
fn test_a_line_block_inside_other_blocks_has_the_levels_they_leave() {
    // Given
    let text = list_items(MAX_NESTING, "| a") + &" ".repeat(2 * MAX_NESTING) + "|  b\n";

    // When
    let document = parse_document("test.rst", &text);

    // Then
    assert_eq!(codes(&document), [DiagnosticCode::BlockDepthExceeded]);
}
