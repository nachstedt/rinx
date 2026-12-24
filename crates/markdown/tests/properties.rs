//! What holds for the tree of any text.

mod plain_text;
mod slices;

use proptest::prelude::*;
use rinx_markdown::{
    Block, BlockKind, Inline, InlineKind, LinkDefinitions, Options, Text, normalize, parse,
    parse_inline,
};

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

/// A line of the pieces that the rules for markup within a text react to, with
/// definitions of `a` and `b` below.
fn inline_like() -> impl Strategy<Value = String> {
    let markup = prop::sample::select(vec![
        "*", "**", "_", "`", "``", "[", "![", "]", "](/u)", "](<", " \"t\")", "[a]", "[b][]", "(",
        ")", "<b c='", "'>", "<!--", "-->", "<ab:c>", "&amp;", "&#0;", "\\", "\\\n", "  \n",
        " \n\t", "é", "\u{a0}", ".", " ",
    ]);
    let piece = prop_oneof![4 => markup.prop_map(str::to_string), 1 => "[a-c]{1,3}"];
    prop::collection::vec(piece, 0..40)
        .prop_map(|pieces| pieces.concat() + "\n\n[a]: /a\n[b]: <> 'b'\n")
}

/// The text of the first paragraph in `blocks`.
fn first_paragraph<'b, 'a>(blocks: &'b [Block<'a>]) -> Option<&'b Text<'a>> {
    blocks.iter().find_map(|block| match &block.kind {
        BlockKind::Paragraph(text) => Some(text),
        _ => None,
    })
}

/// How many nodes the deepest of `inlines` stands in.
fn inline_depth(inlines: &[Inline]) -> usize {
    let inside = |inline: &Inline| match &inline.kind {
        InlineKind::Emphasis(content) | InlineKind::Strong(content) => 1 + inline_depth(content),
        InlineKind::Link(link) | InlineKind::Image(link) => 1 + inline_depth(&link.content),
        _ => 0,
    };
    inlines.iter().map(inside).max().unwrap_or(0)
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

    #[test]
    fn test_every_piece_of_markup_stands_where_it_says(text in inline_like()) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { nesting_left: 32 });

        // Then
        slices::assert_stands_in(&text, &document);
    }

    #[test]
    fn test_markup_that_nests_too_deeply_keeps_its_text(
        text in inline_like(),
        nesting_left in 0..4_usize,
    ) {
        // Given
        let document = parse(&text, &Options { nesting_left: 32 });
        let mut definitions = LinkDefinitions::default();
        for definition in document.definitions {
            definitions.enter(definition);
        }
        let paragraph = first_paragraph(&document.blocks).cloned().unwrap_or_default();
        let read = |nesting_left| {
            parse_inline(&paragraph, &definitions, &Options { nesting_left })
        };

        // When
        let limited = read(nesting_left);

        // Then — an image at the limit stays
        let whole = read(1000);
        prop_assert!(inline_depth(&limited.nodes) <= nesting_left + 1);
        prop_assert_eq!(plain_text::of(&limited.nodes), plain_text::of(&whole.nodes));
        prop_assert!(whole.too_deep.is_none());
    }
}
