//! What holds for the tree of any text.

mod plain_text;
mod slices;

use proptest::prelude::*;
use rinx_markdown::{
    Block, BlockKind, Feature, Inline, InlineKind, LinkDefinitions, Options, Syntax, Text,
    normalize, parse, parse_inline,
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
        "| ",
        "a|b\n-|-\n",
        "|:-:|\n",
        "\\|",
        "% c",
        "+++",
        "(a)=",
        "[^a]: ",
        "[^b]",
        "{r}`",
        ":::",
        "> [!NOTE]\n",
        "\n: ",
        "~ ",
        "[ ] ",
        "[x]\t",
        "$",
        "$$",
        "$$ (a)",
        "\\begin{align}",
        "\\end{align}",
        "{{",
        "}}",
        "{{ a }}\n",
        "{.a}",
        "{#a b=\"",
        "{%",
    ]);
    let piece = prop_oneof![4 => markup.prop_map(str::to_string), 1 => "[a-c ]{0,3}"];
    let pieces = prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat());
    let front_matter = prop::sample::select(vec!["", "", "", "---\n", "---\na: b\n---\n"]);
    (front_matter, pieces).prop_map(|(before, pieces)| before.to_string() + &pieces)
}

/// A line of the pieces that the rules for markup within a text react to, with
/// definitions of `a`, `b` and `^\]` below.
fn inline_like() -> impl Strategy<Value = String> {
    let markup = prop::sample::select(vec![
        "*",
        "**",
        "_",
        "`",
        "``",
        "[",
        "![",
        "]",
        "](/u)",
        "](<",
        " \"t\")",
        "[a]",
        "[b][]",
        "(",
        ")",
        "<b c='",
        "'>",
        "<!--",
        "-->",
        "<ab:c>",
        "&amp;",
        "&#0;",
        "\\",
        "\\\n",
        "  \n",
        " \n\t",
        "é",
        "\u{a0}",
        ".",
        " ",
        "[^",
        "[^a]",
        "[^\\]",
        "{r}`",
        "{a:b}``",
        "~",
        "~~",
        "$",
        "$$",
        "1",
        "\"",
        "'",
        "\"",
        "--",
        "(c)",
        "...",
        "+-",
        "http://",
        "https://a.de/",
        "www.a.b",
        "a@b.de",
        "a.de",
        "//",
        "mailto:",
        "xmpp:",
        "@",
        ":",
        "/",
        "<a>",
        "</a>",
        "\\a",
        "{.a}",
        "{#a}",
        "{b=\"",
        "\"}",
        "{%",
    ]);
    let piece = prop_oneof![4 => markup.prop_map(str::to_string), 1 => "[a-c]{1,3}"];
    prop::collection::vec(piece, 0..40)
        .prop_map(|pieces| pieces.concat() + "\n\n[a]: /a\n[b]: <> 'b'\n[^\\]]: /c\n")
}

/// `CommonMark` alone, that of `MyST`, or any part of all there is.
fn any_syntax() -> impl Strategy<Value = Syntax> {
    let any = prop::sample::subsequence(Feature::ALL.to_vec(), 0..=Feature::ALL.len());
    prop_oneof![
        Just(Syntax::COMMONMARK),
        Just(Syntax::MYST),
        any.prop_map(Syntax::from_iter),
    ]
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
        InlineKind::Emphasis(content)
        | InlineKind::Strong(content)
        | InlineKind::Strikethrough(content) => 1 + inline_depth(content),
        InlineKind::Span(span) => 1 + inline_depth(&span.content),
        InlineKind::Link(link) | InlineKind::Image(link) => 1 + inline_depth(&link.content),
        _ => 0,
    };
    inlines.iter().map(inside).max().unwrap_or(0)
}

/// How many quotes, list items, definitions and footnotes the deepest of `blocks` stands in.
fn depth(blocks: &[Block]) -> usize {
    let inside = |block: &Block| match &block.kind {
        BlockKind::BlockQuote(blocks) => 1 + depth(blocks),
        BlockKind::Alert(alert) => 1 + depth(&alert.blocks),
        BlockKind::Footnote(footnote) => 1 + depth(&footnote.blocks),
        BlockKind::List(list) => {
            let items = list.items.iter().map(|item| depth(&item.blocks));
            1 + items.max().unwrap_or(0)
        }
        BlockKind::DefinitionList(list) => {
            let definitions = list.items.iter().flat_map(|item| &item.definitions);
            let depths = definitions.map(|definition| depth(&definition.blocks));
            1 + depths.max().unwrap_or(0)
        }
        _ => 0,
    };
    blocks.iter().map(inside).max().unwrap_or(0)
}

#[test]
fn test_math_may_start_with_an_escaped_pipe_of_a_table() {
    // Given — the table takes the backslash
    for text in ["$\\|$a|b\n-|-\n", "> $\\|$a|b\n> -|-\n"] {
        let syntax = Syntax::MYST.with(Feature::InlineMath);
        let options = Options {
            syntax,
            ..Options::myst(32)
        };

        // When
        let document = parse(text, &options);

        // Then
        slices::assert_stands_in(text, &document, syntax);
    }
}

proptest! {
    #[test]
    fn test_every_piece_stands_where_it_says(
        text in markdown_like(),
        syntax in any_syntax(),
    ) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { syntax, ..Options::myst(32) });

        // Then
        slices::assert_stands_in(&text, &document, syntax);
    }

    #[test]
    fn test_text_that_is_not_normalized_is_read_too(
        text in "\\PC{0,20}|[\\PC\\s\0]{0,40}",
        syntax in any_syntax(),
    ) {
        // When
        let document = parse(&text, &Options { syntax, ..Options::myst(32) });

        // Then
        slices::assert_stands_in(&text, &document, syntax);
    }

    #[test]
    fn test_nothing_nests_deeper_than_allowed(
        text in markdown_like(),
        syntax in any_syntax(),
        nesting_left in 0..4_usize,
    ) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { syntax, ..Options::myst(nesting_left) });

        // Then — what is left out of the tree is kept as text
        slices::assert_stands_in(&text, &document, syntax);
        prop_assert!(depth(&document.blocks) <= nesting_left + 1);
    }

    #[test]
    fn test_every_piece_of_markup_stands_where_it_says(
        text in inline_like(),
        syntax in any_syntax(),
    ) {
        // Given
        let text = normalize(&text);

        // When
        let document = parse(&text, &Options { syntax, ..Options::myst(32) });

        // Then
        slices::assert_stands_in(&text, &document, syntax);
    }

    #[test]
    fn test_markup_that_nests_too_deeply_keeps_its_text(
        text in inline_like(),
        syntax in any_syntax(),
        nesting_left in 0..4_usize,
    ) {
        // Given — without what looks at the markup around it: a quote may pair
        // with one that is in no container then, and an address is linked
        let syntax = [
            Feature::SmartQuotes,
            Feature::Linkify,
            Feature::GfmWww,
            Feature::GfmProtocol,
            Feature::GfmEmail,
        ]
        .into_iter()
        .fold(syntax, Syntax::without);
        let document = parse(&text, &Options { syntax, ..Options::myst(32) });
        let mut definitions = LinkDefinitions::default();
        for definition in document.definitions {
            definitions.enter(definition);
        }
        let paragraph = first_paragraph(&document.blocks).cloned().unwrap_or_default();
        let read = |nesting_left| {
            parse_inline(&paragraph, &definitions, &Options { syntax, ..Options::myst(nesting_left) })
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
