//! Where the source map and the syntax recorder say blocks stand, and that
//! nothing else of a document depends on it.

use std::path::{Path, PathBuf};

use rinx_ast::{BlockKind, Node, Span, SuppressionSite, TokenKind};

use crate::{ParseCtx, load_parser_config, parse, parse_placed};

fn lines(span: Span) -> (u32, u32, u32, u32) {
    (
        span.start.line,
        span.start.column,
        span.end.line,
        span.end.column,
    )
}

#[test]
fn test_each_block_is_placed_without_what_stands_around_it() {
    // Given
    let source = "é\n\n> - a\n>   b\n>\n>   c\n>\n\n<p>\nd\n\n|e|\n|-|\n|f|\n";

    // When
    let (document, map) = parse_placed("a.md", source);

    // Then
    let place = |node: &Node| {
        lines(
            map.block_lines(node.block().expect("placed"))
                .expect("known"),
        )
    };
    let nodes = &document.nodes;
    let places: Vec<_> = nodes.iter().map(place).collect();
    assert_eq!(
        places,
        [(1, 1, 1, 2), (3, 1, 6, 6), (9, 1, 10, 2), (12, 1, 14, 4)]
    );
    let Node::BlockQuote { content, .. } = &nodes[1] else {
        panic!("a quote: {nodes:?}");
    };
    let Node::BulletList { items, .. } = &content[0] else {
        panic!("a list: {content:?}");
    };
    let item = map.block_lines(items[0].block.expect("placed"));
    assert_eq!(item.map(lines), Some((3, 3, 6, 6)));
    let inside: Vec<_> = items[0].nodes.iter().map(place).collect();
    assert_eq!(inside, [(3, 5, 4, 6), (6, 5, 6, 6)]);
}

#[test]
fn test_blocks_an_editor_folds_are_recorded() {
    // Given
    let source = "# a\n\n```\nb\n```\n\n    c\n    d\n\n```{note}\n```\n\n% e\n% f\n\n|g|\n|-|\n";

    // When
    let (_, map) = parse_placed("a.md", source);

    // Then
    let blocks: Vec<_> = map
        .syntax
        .blocks
        .iter()
        .map(|block| (block.kind, block.lines.start.line, block.lines.end.line))
        .collect();
    assert_eq!(
        blocks,
        [
            (BlockKind::Heading { level: 1 }, 1, 1),
            (BlockKind::LiteralBlock, 3, 5),
            (BlockKind::LiteralBlock, 7, 8),
            (BlockKind::Directive, 10, 11),
            (BlockKind::Comment, 13, 14),
            (BlockKind::Table, 16, 17),
        ]
    );
}

#[test]
fn test_the_destinations_of_links_are_recorded() {
    // Given
    let source =
        "[a](https://b.org \"c\") ![d](e.png) [f][g] [G] [h](i.md)\n\n[g]: https://j.org\n";

    // When
    let (_, map) = parse_placed("a.md", source);

    // Then
    let mut tokens: Vec<_> = map
        .syntax
        .tokens
        .iter()
        .map(|token| (token.kind, lines(token.span)))
        .collect();
    tokens.sort_unstable();
    let reference = |place| (TokenKind::Reference, place);
    assert_eq!(
        tokens,
        [
            reference((1, 5, 1, 18)),
            reference((1, 29, 1, 34)),
            reference((1, 40, 1, 41)),
            reference((1, 44, 1, 45)),
            reference((1, 51, 1, 55)),
            reference((3, 2, 3, 3)),
        ]
    );
}

#[test]
fn test_a_comment_can_be_written_before_the_first_character_of_each_block() {
    // Given
    let source = "a\n\n- b\n\n  c\n\n> d\n\n```{note}\ne\n```\n\n{.x}\nf\n";
    let config =
        load_parser_config("[myst]\nenable_extensions = [\"attrs_block\"]\n").expect("a config");
    let ctx = ParseCtx::default().with_parser_config(&config);

    // When
    let map = crate::parse("a.md", source, &ctx).source_map;

    // Then — nothing of a block that has attributes but their own line
    let mut sites: Vec<_> = map
        .suppression_sites()
        .iter()
        .map(|site: &SuppressionSite| (site.block.start.line, site.block.start.column))
        .collect();
    sites.sort_unstable();
    assert_eq!(
        sites,
        [
            (1, 1),
            (3, 1),
            (3, 3),
            (5, 3),
            (7, 1),
            (7, 3),
            (9, 1),
            (10, 1),
            (13, 1)
        ]
    );
}

/// Every Markdown file of the repository.
fn repository_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    let mut directories = ["docs", "crates", "rules", "examples", ".agents"]
        .map(|name| root.join(name))
        .to_vec();
    files.extend(markdown_files(&root).1);
    while let Some(directory) = directories.pop() {
        let (below, found) = markdown_files(&directory);
        directories.extend(below);
        files.extend(found);
    }
    files
}

/// The directories and the Markdown files directly in `directory`.
fn markdown_files(directory: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory).expect("a directory of the repository");
    let paths = entries.map(|entry| entry.expect("an entry").path());
    let (directories, files): (Vec<_>, Vec<_>) = paths.partition(|path| path.is_dir());
    let is_markdown = |path: &PathBuf| path.extension().is_some_and(|suffix| suffix == "md");
    (directories, files.into_iter().filter(is_markdown).collect())
}

/// The document of `source` as it is serialized, every place in it `lines`
/// further up.
fn moved_up(source: &str, lines: u64) -> serde_json::Value {
    fn move_up(value: &mut serde_json::Value, lines: u64) {
        match value {
            serde_json::Value::Object(fields) => {
                for (key, value) in fields {
                    let is_line = matches!(key.as_str(), "line" | "start_line" | "end_line");
                    match value.as_u64() {
                        Some(line) if is_line => *value = (line - lines).into(),
                        _ if key == "message" => move_named_line_up(value, lines),
                        _ => move_up(value, lines),
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    move_up(item, lines);
                }
            }
            _ => {}
        }
    }
    // A name defined twice is reported with the line it is defined on first.
    fn move_named_line_up(message: &mut serde_json::Value, lines: u64) {
        let text = message.as_str().expect("a message is a text");
        if let Some((before, after)) = text.split_once(" is already defined on line ") {
            let (line, rest) = after.split_once(',').expect("a comma follows the line");
            let line = line.parse::<u64>().expect("a number") - lines;
            *message = format!("{before} is already defined on line {line},{rest}").into();
        }
    }
    let document = parse("a.md", source, &ParseCtx::default()).document;
    let mut value = serde_json::to_value(document).expect("a document serializes");
    move_up(&mut value, lines);
    value
}

#[test]
fn test_lines_above_a_document_move_its_places_and_nothing_else() {
    // Given
    let files = repository_files();
    assert!(files.len() > 60, "{}", files.len());

    for file in files {
        let source = std::fs::read_to_string(&file).expect("a readable file");
        // At the start of a file `---` opens its metadata.
        let source = format!("\n{source}");

        // When
        let moved = moved_up(&format!("\n\n\n{source}"), 3);

        // Then
        assert_eq!(moved, moved_up(&source, 0), "{}", file.display());
    }
}
