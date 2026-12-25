//! What holds for the tree of any text.

mod slices;

use proptest::prelude::*;
use rinx_markdown::{Block, BlockKind, Options, normalize, parse};

/// Text made of the pieces the grammar reacts to.
fn markdown_like() -> impl Strategy<Value = String> {
    let markup = prop::sample::select(vec![
        "> ",
        ">",
        "- ",
        "-\t",
        "1. ",
        "2) ",
        "\t",
        "    ",
        "  ",
        "\n",
        "\n",
        "\n\n",
        "```",
        "~~~~",
        "# ",
        " ##",
        "===",
        "---",
        "***",
        "<div>",
        "<!--",
        "-->",
        "<a b='c'>",
        "[a]: ",
        "[a",
        "]:",
        "/u",
        "'t",
        "' ",
        "(",
        ")",
        "\"",
        "\\",
        "&amp;",
        "é",
        "\u{a0}",
        "\r\n",
        "\0",
    ]);
    let piece = prop_oneof![4 => markup.prop_map(str::to_string), 1 => "[a-c ]{0,3}"];
    prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

/// How many quotes and list items the deepest of `blocks` stands in.
fn depth(blocks: &[Block]) -> usize {
    let inside = |block: &Block| match &block.kind {
        BlockKind::BlockQuote(blocks) => 1 + depth(blocks),
        BlockKind::List(list) => {
            let items = list.items.iter().map(|item| depth(&item.blocks));
            1 + items.max().unwrap_or(0)
        }
        _ => 0,
    };
    blocks.iter().map(inside).max().unwrap_or(0)
}

proptest! {
    #[test]
    fn test_every_piece_stands_where_it_says(text in markdown_like()) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { nesting_left: 32 });

        // Then
        slices::assert_stands_in(&text, &document);
    }

    #[test]
    fn test_text_that_is_not_normalized_is_read_too(text in "\\PC{0,20}|[\\PC\\s\0]{0,40}") {
        // When
        let document = parse(&text, &Options { nesting_left: 32 });

        // Then
        slices::assert_stands_in(&text, &document);
    }

    #[test]
    fn test_nothing_nests_deeper_than_allowed(text in markdown_like(), nesting_left in 0..4_usize) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { nesting_left });

        // Then — what is left out of the tree is kept as text
        slices::assert_stands_in(&text, &document);
        prop_assert!(depth(&document.blocks) <= nesting_left + 1);
    }
}
