//! Text written to make a parser look at the same lines again and again must
//! take time in proportion to its length.

use std::time::{Duration, Instant};

use rinx_markdown::{BlockKind, Feature, LinkDefinitions, Options, Syntax, parse, parse_inline};

/// How long the shorter text is: read in a fraction of the time that a busy
/// machine gives a thread at once, so the shortest time is that of the work alone.
const SHORT: usize = 1000;

/// The longer text is this many times as long as the shorter one.
const FACTOR: u32 = 64;

/// The longer text may take this many times as long as the shorter one: five
/// times what the length alone explains, since a load interrupts it, and far from
/// the square of `FACTOR`.
const LIMIT: u32 = FACTOR * 5;

/// How often the shorter text is read for each time that the longer one is, which
/// takes next to no time.
const OFTEN: usize = 20;

/// The shortest time `read` took for each of `texts` in a few rounds. The
/// rounds take the texts in turn, the first one `often`, so that a load on the
/// machine meets both. While the second text takes `limit` times as long as the
/// first there are more rounds: a load passes, and a parser that is too slow stays
/// it.
fn shortest_times(
    texts: &[String; 2],
    often: usize,
    limit: u32,
    read: impl Fn(&str),
) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 2 && shortest[1] < shortest[0] * limit {
            break;
        }
        for ((text, times), shortest) in texts.iter().zip([often, 1]).zip(&mut shortest) {
            for _ in 0..times {
                let start = Instant::now();
                read(text);
                *shortest = start.elapsed().min(*shortest);
            }
        }
    }
    shortest
}

/// Reads the blocks of `text`.
fn read_blocks(text: &str) {
    let options = Options {
        syntax: Feature::ALL.into_iter().collect(),
        ..Options::myst(32)
    };
    let document = parse(text, &options);
    assert!(!document.blocks.is_empty() || !document.definitions.is_empty());
}

/// Reads the markup within the paragraph `text` is, with definitions of
/// `a` and `^\]`. Math may be anywhere, or not next to spaces and digits.
fn read_inlines(text: &str) {
    let all = Syntax::from_iter(Feature::ALL);
    read_inlines_with(text, all);
    if text.contains('$') {
        let strict = all
            .without(Feature::MathSpaces)
            .without(Feature::MathDigits);
        read_inlines_with(text, strict);
        read_inlines_with(text, all.without(Feature::DoubleInlineMath));
    }
}

/// The same with `syntax`.
fn read_inlines_with(text: &str, syntax: Syntax) {
    let options = Options {
        syntax,
        ..Options::myst(20)
    };
    let mut definitions = LinkDefinitions::default();
    for definition in parse("[a]: /u\n[^\\]]: /u", &options).definitions {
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
    let document = parse(text, &Options::myst(0));
    let BlockKind::Paragraph(paragraph) = &document.blocks[0].kind else {
        panic!("a paragraph: {document:?}");
    };
    let positions = paragraph.positions();
    for (column, (offset, _)) in text.char_indices().enumerate() {
        let found = positions.at(offset).map(|position| position.column);
        assert_eq!(found, Some(column));
    }
}

/// Asserts that the blocks of `start` and `repeated` again and again are read in
/// a time in proportion to the length of the text.
fn assert_blocks_grow_with_length(name: &str, start: &str, repeated: &str) {
    // Given
    let length = SHORT.div_ceil(repeated.len());
    let texts =
        [length, length * FACTOR as usize].map(|times| start.to_string() + &repeated.repeat(times));

    // When
    let [short, long] = shortest_times(&texts, OFTEN, LIMIT, read_blocks);

    // Then — 4,096 times as long if every line cost the lines after it
    assert!(
        long < short * LIMIT,
        "{name}: {short:?}, and {long:?} for {FACTOR} times the text"
    );
}

#[test]
fn test_time_grows_with_the_length_of_the_text() {
    // Given — what is repeated, and what stands once before it
    let deep_quote = "> ".repeat(40) + "a\n";
    let deep_list = "- ".repeat(40) + "a\n";
    let lazy_lines = "> ".repeat(32) + "a\n";
    let wide_table = "|a".repeat(100) + "\n" + &"|-".repeat(100) + "\n";
    let footnotes = "[^a]: ".repeat(20) + "b\n";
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
        ("open front matter", "---\n", "a: b\n"),
        ("tables", "", "a|b\n-|-\n"),
        ("rows of a table", "a|b\n-|-\n", "c|d\n"),
        ("a table that lacks cells", wide_table.as_str(), "|\n"),
        ("a long row", "a\n-\n", "| a "),
        ("a row of escaped |", "|a|\n|-|\n", "\\|"),
        ("a head that no row fits", "a|", "b|"),
        ("lines that look like heads", "", "|-|-\n"),
        ("comments", "", "% a\n"),
        ("comments between blank lines", "- a\n", "%\n\n"),
        ("targets and breaks", "", "(a)=\n+++ b\n"),
        ("an open target", "(", "a("),
        ("footnotes", "", "[^a]: b\n"),
        ("footnotes in footnotes", "", footnotes.as_str()),
        ("open labels of footnotes", "", "[^a\n"),
        ("indented lines of a footnote", "[^a]: b\n", "    c\n\n"),
        ("quotes that end early in footnotes", "", "[^a]: > ```\n"),
        (
            "quotes that end late in footnotes",
            "",
            "[^a]: > ```\n    b\n",
        ),
        (
            "quotes in and after footnotes",
            "",
            "[^a]: > ```\n> ```\nb\n",
        ),
        ("one quote of many footnotes", "", "> [^a]: > ```\n"),
        ("open fences of colons", "", ":::: a\n:::\n"),
        ("open fences of colons in list items", "", "- :::\n"),
        ("quotes that end early at colons", "", "> :::\nb\n"),
        ("alerts", "", "> [!NOTE]\n> a\n\n"),
        ("alerts that end early", "", "> [!NOTE]\na\n"),
        (
            "nested alerts that end early",
            "",
            "> > [!NOTE]\n> > ```\nb\n",
        ),
        ("an alert that is none", "> [!NOTE", " "),
        ("definitions", "", "a\n: b\n"),
        ("definitions of one term", "a\n", ": b\n"),
        ("loose definitions", "a\n", "\n: b\n"),
        ("definitions in one another", "a\n", ": a\n  "),
        ("one deep definition", "a\n", ": "),
        ("terms without a definition", "", "a\n\n"),
        ("quotes that end early in definitions", "", "a\n: > ```\n"),
        (
            "quotes that end early at a definition",
            "a\n: b\n",
            "\n  > ```\n: c\n",
        ),
        ("tasks", "", "- [ ] a\n"),
        ("tasks with nothing to do", "", "- [x] \n"),
        ("a task with blank lines", "- [x] \n", "  \n"),
    ];

    for (name, start, repeated) in cases {
        assert_blocks_grow_with_length(name, start, repeated);
    }
}

#[test]
fn test_time_to_read_blocks_of_math_grows_with_the_length_of_the_text() {
    // Given — what is repeated, and what stands once before it
    let cases = [
        ("math", "", "$$\na$$\n"),
        ("math with a label", "", "$$ a $$ (b)\n"),
        ("open math", "", "$$ a\n\n"),
        ("open math in list items", "", "- $$\n"),
        ("math that ends outside of its item", "", "- $$\na$$\n"),
        ("quotes that end early in math", "", "> $$\nb\n"),
        ("environments", "", "\\begin{align}\n\\end{align}\n"),
        ("open environments", "", "\\begin{align}\n"),
        ("open environments in list items", "", "- \\begin{align}\n"),
        (
            "quotes that end early in environments",
            "",
            "> \\begin{align}\nb\n",
        ),
        ("closed environments", "\\begin{align}\n", "\\end{align*}\n"),
        ("math that is none for what follows it", "", "$$a$$ b\n"),
        ("open labels of math", "$$ a $$ (", "("),
        ("substitutions", "", "{{ a }}\n"),
        ("substitutions that are none", "", "{{ a }} }}\n"),
        ("attributes", "", "{#a .b c=\"d\"}\n"),
        ("attributes above paragraphs", "", "{.a}\nb\n\n"),
        ("attributes that are none", "", "{.a} b}\n"),
        ("a line of attributes", "{", ".a "),
        ("a line of comments", "{", "%a%"),
        ("a line of open comments", "{%", "}"),
    ];

    for (name, start, repeated) in cases {
        assert_blocks_grow_with_length(name, start, repeated);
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
            let [shallow, deep] = shortest_times(&texts, 3, LIMIT, read_blocks);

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
    let texts = [SHORT, SHORT * FACTOR as usize].map(|times| "é".repeat(times));

    // When
    let [short, long] = shortest_times(&texts, OFTEN, LIMIT, find_all_positions);

    // Then — 4,096 times as long if each were counted from the start of the line
    assert!(long < short * LIMIT, "{short:?}, and {long:?}");
}

/// Asserts that `read` takes time in proportion to the length of the text that
/// `write` gives for a length.
fn assert_inlines_grow_with_length(name: &str, write: impl Fn(usize) -> String) {
    // Given — an `x` in front keeps the text from being another block
    let texts = [SHORT, SHORT * FACTOR as usize].map(|length| "x".to_string() + &write(length));

    // When
    let [short, long] = shortest_times(&texts, OFTEN, LIMIT, read_inlines);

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
        "[^",
        "[^a",
        "[^a]",
        "[^a[",
        "[^a [",
        "[^\\]",
        "[^\\]![",
        "[^\\]][",
        "[^\\](",
        "[^a][",
        "[a][^",
        "[a][^b[^",
        "![^a",
        "![[^",
        "<!--[^",
        "`[^",
        "*[^a",
        "{",
        "{a",
        "{a}",
        "{a}`",
        "{a}``b`",
        "~~a~~ ",
        "~a~",
        "~~a ~b ",
        "~~a",
        "~",
        "a~~~",
        "*~~",
        "~~a*b",
        "$",
        "$ ",
        "$a$",
        "$$",
        "$$a",
        "$a$$",
        "$$a$ ",
        "$1",
        "\\$",
        "$\\",
        "$a\\$",
        "[$",
        "$](",
        "{{",
        "{{ ",
        "{{a}}",
        "{{}",
        "{{a} ",
        "}}",
        "*$",
        "`$",
    ];
    for piece in repeated {
        assert_inlines_grow_with_length(piece, |length| piece.repeat(length / piece.len()));
    }
}

#[test]
fn test_time_to_read_attributes_grows_with_their_length() {
    // Given
    let repeated = [
        "{.a}",
        "`a`{",
        "`a`{.a}",
        "`a`{.a} ",
        "`a`{%",
        "`a`{%}",
        "`a`{%}%",
        "`a`{%%",
        "`a`{b=\"",
        "`a`{b=\"\\",
        "`a`{b=\"\\{",
        "[a]{.a}",
        "[a]{.a",
        "[x]{.a",
        "[x]{%",
        "[{.a}",
        "]{.a}",
        "![x]{.a}",
    ];
    for piece in repeated {
        assert_inlines_grow_with_length(piece, |length| piece.repeat(length / piece.len()));
    }
}

#[test]
fn test_time_to_read_what_text_is_replaced_by_grows_with_its_length() {
    // Given
    let repeated = [
        "'",
        "\"",
        "'a",
        "a' ",
        "\"a'",
        "'\" ",
        "*'",
        "'*",
        "'<b>",
        "'\\'",
        "-",
        "a--",
        ".",
        "?.",
        "?!",
        ",",
        "+-",
        "(c)",
        "(c",
        "http://",
        "http://a.b ",
        "https://a",
        "://",
        "//a.b/(",
        "a.b.",
        "a$a.",
        "a$.de/[",
        "\"a@",
        "a@b.de ",
        "a@",
        "mailto:a@",
        "xmpp:a@b.c@",
        "www.",
        "www.a_",
        "_www.a_b.c.",
        "~www.a.b)",
        "[www.a.b/ ",
        "[ *www.a.b[*",
        "www.a.b[*",
        "[http://a](b)",
        "[http://a][",
        "<a>a.de",
        "</a>",
        "\\a.de",
        "&amp;a.de/&a;",
        ":",
        "w",
        "@",
    ];
    for piece in repeated {
        // When / Then
        assert_inlines_grow_with_length(piece, |length| piece.repeat(length / piece.len()));
    }
}

#[test]
fn test_time_to_read_one_host_that_is_none_grows_with_its_length() {
    // Given — each `www.` starts a host with the same end, which makes it none
    let piece = "_www.a";

    // When / Then
    assert_inlines_grow_with_length(piece, |length| piece.repeat(length / piece.len()) + " x");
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
        ("[^", "]"),
        ("[^a[", "](u)"),
        ("[^a![", "](u)"),
        ("[a][^b", "]"),
    ];
    for (open, close) in nested {
        assert_inlines_grow_with_length(open, |length| {
            let depth = length / (open.len() + close.len());
            open.repeat(depth) + "x" + &close.repeat(depth)
        });
    }
}

#[test]
fn test_time_to_read_open_roles_grows_with_their_number() {
    // Given — before runs of 9, 8, 7 ... backticks, none as long behind. There
    // are few such runs in a text, so only a much longer one shows whether all
    // that follows is searched for each: 32 times the length takes 181 times
    // as long then
    const FACTOR: usize = 32;
    const LIMIT: u32 = 32 * 2;
    let write = |length: usize| {
        let runs = (1..).take_while(|run| run * run < length);
        let mut roles: Vec<_> = runs
            .map(|run| "{a}".to_string() + &"`".repeat(run))
            .collect();
        roles.reverse();
        "x".to_string() + &roles.concat() + &"`b".repeat(length)
    };
    let texts = [4000, 4000 * FACTOR].map(write);

    // When
    let [short, long] = shortest_times(&texts, 3, LIMIT, read_inlines);

    // Then
    assert!(
        long < short * LIMIT,
        "{short:?}, and {long:?} for {FACTOR} times the text"
    );
}

#[test]
fn test_time_to_read_backticks_grows_with_their_number() {
    // Given — runs of 1, 2, 3 ... backticks, none of which has a partner
    for before in ["", "{a}", "[^"] {
        let runs = |length| (1..).take_while(move |run| run * (run + 1) / 2 < length);
        let write = |run| before.to_string() + &"`".repeat(run) + " ";
        assert_inlines_grow_with_length(before, |length| runs(length).map(write).collect());
        assert_inlines_grow_with_length(before, |length| {
            let mut texts: Vec<_> = runs(length).map(write).collect();
            texts.reverse();
            texts.concat()
        });
    }
}
