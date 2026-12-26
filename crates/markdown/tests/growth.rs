//! Text written to make a parser look at the same lines again and again must
//! take time in proportion to its length.

use std::time::{Duration, Instant};

use rinx_markdown::{BlockKind, LinkDefinitions, Options, parse, parse_inline};

/// The longer text is this many times as long as the shorter one.
const FACTOR: u32 = 8;

/// The longer text may take this many times as long as the shorter one: far
/// from `FACTOR` and from its square.
const LIMIT: u32 = FACTOR * 3;

/// The shortest time `read` took for each of `texts` in a few rounds. The
/// rounds take the texts in turn, so that a load on the machine meets both.
/// While the second text takes `limit` times as long as the first there are
/// more rounds: a load passes, and a parser that is too slow stays it.
fn shortest_times(texts: &[String; 2], limit: u32, read: impl Fn(&str)) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 5 && shortest[1] < shortest[0] * limit {
            break;
        }
        for (text, shortest) in texts.iter().zip(&mut shortest) {
            let start = Instant::now();
            read(text);
            *shortest = start.elapsed().min(*shortest);
        }
    }
    shortest
}

/// Reads the blocks of `text`.
fn read_blocks(text: &str) {
    let document = parse(text, &Options { nesting_left: 32 });
    assert!(!document.blocks.is_empty() || !document.definitions.is_empty());
}

/// Reads the markup within the paragraph `text` is, with a definition of `a`.
fn read_inlines(text: &str) {
    let options = Options { nesting_left: 20 };
    let mut definitions = LinkDefinitions::default();
    for definition in parse("[a]: /u", &options).definitions {
        definitions.enter(definition);
    }
    let document = parse(text, &options);
    let [block] = &document.blocks[..] else {
        panic!("one paragraph: {document:?}");
    };
    let BlockKind::Paragraph(paragraph) = &block.kind else {
        panic!("a paragraph: {block:?}");
    };
    let inlines = parse_inline(paragraph, &definitions, &options);
    assert!(!inlines.nodes.is_empty());
}

/// Reads the paragraph `text` is, and finds where each of its characters
/// stands, as the inline nodes in it will.
fn find_all_positions(text: &str) {
    let document = parse(text, &Options { nesting_left: 0 });
    let BlockKind::Paragraph(paragraph) = &document.blocks[0].kind else {
        panic!("a paragraph: {document:?}");
    };
    let positions = paragraph.positions();
    for (column, (offset, _)) in text.char_indices().enumerate() {
        let found = positions.at(offset).map(|position| position.column);
        assert_eq!(found, Some(column));
    }
}

#[test]
fn test_time_grows_with_the_length_of_the_text() {
    // Given — what is repeated, and what stands once before it
    let deep_quote = "> ".repeat(40) + "a\n";
    let deep_list = "- ".repeat(40) + "a\n";
    let lazy_lines = "> ".repeat(32) + "a\n";
    let cases = [
        ("deep quotes", "", deep_quote.as_str()),
        ("deep lists", "", deep_list.as_str()),
        ("one deep quote", "a\n\n", ">"),
        ("one deep list", "a\n\n", "- "),
        (
            "lines without > below a deep quote",
            lazy_lines.as_str(),
            "b\n",
        ),
        ("list items", "", "- a\n"),
        ("loose list items", "", "1. a\n\n"),
        ("open fences", "", "~~~ a\n"),
        ("open fences in list items", "", "- ```\n"),
        ("open comments in list items", "", "- <!--\n\n"),
        ("quotes that end early", "", "> ```\nb\n"),
        ("nested quotes that end early", "", "> > > ```\nb\n"),
        (
            "quotes that end early in an item",
            "- a\n",
            "  > ```\n  b\n",
        ),
        ("a long line", "", "a * "),
        ("a long tag", "<a", " b"),
        ("a long heading", "#", " #"),
        ("link definitions", "", "[a]: /u 't'\n"),
        ("open link titles", "", "[a]: /u\n\"b\n=\n"),
        ("open link labels", "", "[a\n=\n"),
        ("an open link title", "[a]: /u '", "\\'"),
        ("blank lines", "- - - a", "\n"),
    ];

    for (name, start, repeated) in cases {
        let length = 2000 / repeated.len();
        let texts = [length, length * FACTOR as usize]
            .map(|times| start.to_string() + &repeated.repeat(times));

        // When
        let [short, long] = shortest_times(&texts, LIMIT, read_blocks);

        // Then — 64 times as long if every line cost the lines after it
        assert!(
            long < short * LIMIT,
            "{name}: {short:?}, and {long:?} for {FACTOR} times the text"
        );
    }
}

#[test]
fn test_time_hardly_grows_with_the_depth_of_a_quote() {
    // Given — lines that belong to the innermost of 2 or of 32 quotes
    for prefix in ["> ", "> - "] {
        const LIMIT: u32 = 8;
        let quotes = |depth: usize| prefix.repeat(depth / (prefix.len() / 2)) + "a\n";
        for line in ["b\n", "> b\n"] {
            let texts = [2, 32].map(|depth| quotes(depth) + &line.repeat(4000));

            // When
            let [shallow, deep] = shortest_times(&texts, LIMIT, read_blocks);

            // Then — 16 times as long if every quote looked at every line
            assert!(
                deep < shallow * LIMIT,
                "{line:?} below {prefix:?}: {shallow:?}, and {deep:?} 16 times as deep"
            );
        }
    }
}

#[test]
fn test_time_to_find_positions_grows_with_the_length_of_a_line() {
    // Given
    let texts = [2000, 2000 * FACTOR as usize].map(|times| "é".repeat(times));

    // When
    let [short, long] = shortest_times(&texts, LIMIT, find_all_positions);

    // Then — 64 times as long if each were counted from the start of the line
    assert!(long < short * LIMIT, "{short:?}, and {long:?}");
}

/// Asserts that `read` takes time in proportion to the length of the text that
/// `write` gives for a length.
fn assert_inlines_grow_with_length(name: &str, write: impl Fn(usize) -> String) {
    const LENGTH: usize = 2000;
    // Given — an `x` in front keeps the text from being another block
    let texts = [LENGTH, LENGTH * FACTOR as usize].map(|length| "x".to_string() + &write(length));

    // When
    let [short, long] = shortest_times(&texts, LIMIT, read_inlines);

    // Then
    assert!(
        long < short * LIMIT,
        "{name:?}: {short:?}, and {long:?} for {FACTOR} times the text"
    );
}

#[test]
fn test_time_to_read_repeated_markup_grows_with_its_length() {
    // Many of these take markdown-it quadratic time
    let repeated = [
        "a *b* ",
        "[",
        "![",
        "]",
        "[]",
        "[a",
        "[a][",
        "[a](",
        "[a](b \"",
        "[a](b (",
        "[a](<b",
        "[a](file:b \"",
        "<file:b>",
        "[x][y]",
        "[a](b)",
        "*a _b ",
        "*a **a ",
        "a* b_ ",
        "*_",
        "a**b",
        "*",
        "<",
        "<a ",
        "<a b='",
        "<a b='\" c=\"",
        "<!--",
        "<?",
        "<!A",
        "<![CDATA[",
        "<ab:",
        "&",
        "&amp;",
        "\\",
        "`a``b```",
        "a  \n",
        "é*",
    ];
    for piece in repeated {
        assert_inlines_grow_with_length(piece, |length| piece.repeat(length / piece.len()));
    }
}

#[test]
fn test_time_to_read_nested_markup_grows_with_its_depth() {
    let nested = [
        ("[", "]"),
        ("[", "](u)"),
        ("![", "](u)"),
        ("[a][", "]"),
        ("*a ", "b*"),
        ("*a **", "b** c*"),
        // One long run that ends them all
        ("*a ", "*"),
    ];
    for (open, close) in nested {
        assert_inlines_grow_with_length(open, |length| {
            let depth = length / (open.len() + close.len());
            open.repeat(depth) + "x" + &close.repeat(depth)
        });
    }
}

#[test]
fn test_time_to_read_backticks_grows_with_their_number() {
    // Given — runs of 1, 2, 3 ... backticks, none of which has a partner
    assert_inlines_grow_with_length("backticks", |length| {
        let runs = (1..).take_while(|run| run * (run + 1) / 2 < length);
        runs.map(|run| "`".repeat(run) + " ").collect()
    });
}
