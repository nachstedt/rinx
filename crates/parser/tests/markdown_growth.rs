//! A Markdown document written to make its lowering look at the same text again
//! and again must take time in proportion to its length.
//!
//! `crates/markdown/tests/growth.rs` asks the same of the grammar.

use std::time::{Duration, Instant};

use rinx_ast::Domain;
use rinx_parser::{LoadedFile, ParseCtx, ParseFileLoader, load_parser_config, parse};

/// How long the shorter text is: read in a fraction of the time that a busy
/// machine gives a thread at once, so the shortest time is that of the work alone.
const SHORT: usize = 750;

/// The longer text is this many times as long as the shorter one.
const FACTOR: u32 = 64;

/// The longer text may take this many times as long as the shorter one: five
/// times what the length alone explains, since a load interrupts it, and far from
/// the square of `FACTOR`.
const LIMIT: u32 = FACTOR * 5;

/// The files the texts include, in a folder of their own.
const FILES: &[(&str, &str)] = &[
    (
        "sub/a.md",
        "---\nb: c\n---\n\n[l]: https://b.org\n\n# a\n\n![b](c.png) [d](e.md) [l]\n",
    ),
    ("sub/a.rst", "a\n=\n\n`b`\n\n.. |c| replace:: d\n"),
    (
        "sub/both.md",
        "```{include} a.md\n:relative-images:\n```\n\n```{include} a.rst\n:parser: rst\n```\n",
    ),
    (
        "sub/both.rst",
        ".. include:: both.md\n   :parser: myst\n\n.. include:: a.md\n   :parser: myst\n",
    ),
];

/// Loads each of [`FILES`] by its name, wherever it is included.
struct Files;

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let is_named = |file: &str| file.rsplit('/').next() == path.rsplit('/').next();
        let file = FILES.iter().find(|(file, _)| is_named(file));
        let (id, text) = file.ok_or_else(|| "no such file".to_string())?;
        Ok(LoadedFile {
            id: (*id).to_string(),
            text: (*text).to_string(),
        })
    }

    fn document_id(&self) -> Option<String> {
        Some("a.md".to_string())
    }
}

/// The shortest time parsing each of `texts` took in a few rounds, which take
/// the texts in turn, so that a load on the machine meets both. The first is short
/// enough to be read many times in each. While the second takes too long there are
/// more rounds: a load passes, a slow parser stays slow.
fn shortest_times(texts: &[String; 2]) -> [Duration; 2] {
    let config = "[myst]\nheading_anchors = 7\nlinks_external_new_tab = true\nfence_as_directive = [\"tip\"]\nenable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \
                  \"deflist\", \"dollarmath\", \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                  \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                  \"tasklist\"]\n\
                  [myst.url_schemes]\nhttps = {}\n\
                  wiki = { url = \"https://{{path}}#{{ x\", title = \"{{uri}}\", classes = [\"w\"] }\n\
                  [myst.substitutions]\na = \"b *c*\"\ne = \"{{ a }} {{ f }}\"\n\
                  n = \"```{note} \\n```\"\n";
    let config = load_parser_config(config).expect("valid");
    let ctx = ParseCtx::new(Domain::Py, &Files).with_parser_config(&config);
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 2 && shortest[1] < shortest[0] * LIMIT {
            break;
        }
        for ((text, times), shortest) in texts.iter().zip([20, 1]).zip(&mut shortest) {
            for _ in 0..times {
                let start = Instant::now();
                let document = parse("a.md", text, &ctx).document;
                *shortest = start.elapsed().min(*shortest);
                assert!(!document.nodes.is_empty() || !document.diagnostics.is_empty());
            }
        }
    }
    shortest
}

/// `text` written `count` times, with the number of the copy for the `#`
/// of each `a#`.
fn numbered(text: &str, count: usize) -> String {
    let copy = |number: usize| text.replace("a#", &format!("a{number}"));
    (0..count).map(copy).collect()
}

#[test]
fn test_time_grows_with_the_length_of_the_text() {
    // Given — what is repeated, `a#` numbered, and what stands once before it
    let cases = [
        ("links to pages on one line", "", "[a](b#c) "),
        ("links to names", "", "[](#a%20b) <project:#c>\n"),
        ("links into inventories", "", "[](inv:a:b:c*#d) "),
        ("refused roles on several lines", "", "{a}`b`\n"),
        ("roles on one line", "", "{ref}`é <a#>` "),
        ("roles on several lines", "", "{math}`b\nc`\n"),
        ("roles in cells", "|a|\n|-|\n", "|{sub}`b\\|c`|\n"),
        ("roles without an end", "", "{a}` {a}``b "),
        ("index entries", "", "{index}`a <pair: b; c>` "),
        ("the start of a target in one role", "{ref}`", "<a"),
        (
            "suppressions in one comment",
            "",
            "% noqa: link.broken-ref\n",
        ),
        ("suppressed blocks", "", "% noqa\n\na\n\n"),
        (
            "suppressed definitions",
            "",
            "% noqa\n\n[a#]: https://b.org\n\n",
        ),
        ("refused destinations", "", "[a](javascript:b) "),
        (
            "refused destinations of definitions",
            "",
            "[a]: javascript:b\n\n",
        ),
        ("links on one line", "", "[é](https://b.org) "),
        ("converted addresses", "", "[](wiki:a;b#c) <wiki:d> "),
        ("a long converted address", "<wiki:", "a;/%20"),
        (
            "references to one definition",
            "[a]: https://b.org\n\n",
            "[a] ",
        ),
        ("definitions of one label", "", "[a]: https://b.org\n"),
        ("images in a description", "![", "![a](b.png) "),
        ("escapes", "", "\\*"),
        ("quotation marks", "", "\"a\" "),
        ("open quotation marks", "", "'a \""),
        ("attributes", "", "`a`{#a# .b c=d l=e} [f *g*]{h=i}\n"),
        ("open attributes", "", "`a`{b=\"c "),
        ("spans in one another", "", "["),
        ("attributes of nothing", "", "{.a} "),
        ("dashes and periods", "", "a--b... "),
        ("addresses", "", "a.de www.b.de/( http://c "),
        ("addresses in a link", "[", "a@b.de *www.b.de["),
        ("substitutions on one line", "", "{{ a }} "),
        ("substitutions of blocks", "", "{{ e }}\n\n"),
        ("substitutions of directives in a text", "", "a {{ n }} "),
        ("refused substitutions", "", "a {{ x }} "),
        (
            "refused substitutions between directives",
            "",
            "{{ x }} {{ n }} ",
        ),
        ("substitutions within emphasis", "", "*{{ n }}* {{ a }}\n"),
        ("different expressions", "", "{{ a# }} {{ a ~ 'a#' }} "),
        ("a long expression", "{{ a ~ '", "b"),
        ("terms of one expression", "{{ a", " ~ a"),
        ("open substitutions", "", "{{ a "),
        ("braces", "", "{{{ }} "),
        ("paragraphs", "", "a\n\n"),
        ("struck text", "", "~~a~~ ~~b "),
        ("tasks", "", "- [x] a\n"),
        ("terms", "", "a\n: b\n\n"),
        ("definitions of one term", "a\n", ": b\n"),
        ("math", "", "$a$ $b\nc$ "),
        ("blocks of math", "", "$$\na\n\nb\n$$ (a#)\n"),
        (
            "environments of math",
            "",
            "\\begin{align}\na\n\nb\n\\end{align}\n",
        ),
        ("open environments of math", "", "- \\begin{align}\n"),
        ("blocks of math on many lines", "$$\n", "a\n\n"),
        ("headings", "", "# a\n\n### b\n\n"),
        ("breaks", "", "***\n\n"),
        ("front matter without an end", "---\n", "a#: b\n"),
        ("items with blank lines", "", "- a\n\n\n"),
        ("quotes with blank lines", "", "> a\n>\n>\n\n"),
        (
            "blank lines at the end of deep lists",
            "- - - - - - - - a\n",
            "\n",
        ),
        ("footnotes", "", "[^a]: b\n    c\n\n"),
        ("tables with surplus cells", "|a|\n|-|\n", "|b|c|d|\n"),
        (
            "cells with escaped bars",
            "|a|\n|-|\n",
            "|b\\|c [d\\|e](f)|\n",
        ),
    ];

    for (name, before, repeated) in cases {
        assert_linear(name, |count| {
            format!("{before}{}", numbered(repeated, count / repeated.len()))
        });
    }
}

#[test]
fn test_time_grows_with_the_length_of_html() {
    // Given — what is repeated, `d#` numbered, and what stands once before it
    let cases = [
        ("images in HTML", "", "<img src=a.png b=c id=d#>\n"),
        ("open tags of images", "", "<img "),
        ("an open value of a tag", "<img src=\"", "a=\"b "),
        ("open comments in HTML", "<img>", "<!-- "),
        ("open elements", "", "<div class=admonition>\n"),
        ("open raw text", "<div class=admonition>", "<script>"),
        ("ends of nothing", "<div class=admonition><b>", "</i></b>"),
        ("admonitions in HTML", "", "<div class=admonition>a</div>\n"),
        (
            "paragraphs in HTML",
            "<div class=admonition>",
            "<p>a<p class=title>",
        ),
        (
            "a title of many lines",
            "<div class=admonition><p class=title>",
            "*a*\n",
        ),
    ];

    for (name, start, repeated) in cases {
        assert_linear(name, |count| {
            format!("{start}{}", numbered(repeated, count / repeated.len()))
        });
    }
}

#[test]
fn test_time_grows_with_the_number_of_blocks_with_attributes() {
    // Given — what is repeated, `a#` numbered
    let cases = [
        ("attributes above blocks", "{#a# .b c=d}\na\n\n"),
        ("attributes above no block", "{#a# .b c=d}\n"),
        (
            "attributes that are options",
            "{#a# .b c=d}\n```tip\n```\n\n",
        ),
        ("suppressed attributes", "% noqa\n\n{.b}\n{c=d}\na\n\n"),
    ];

    for (name, repeated) in cases {
        assert_linear(name, |count| numbered(repeated, count / repeated.len()));
    }
}

#[test]
fn test_time_grows_with_the_number_of_attributes_of_one_element() {
    // Given — what has them, and what is repeated, `a#` numbered
    let cases = [
        ("a class", "`a`", ".b "),
        ("different classes", "[a]", ".a# "),
        ("ids", "[a]", "#a# "),
        ("sizes", "![a](b.png)", "w=x w=1 "),
        ("what is none", "[a](https://b.org)", "a#=c "),
    ];

    for (name, element, repeated) in cases {
        assert_linear(name, |count| {
            let attributes = numbered(repeated, count / repeated.len());
            format!("{element}{{{attributes}}}\n")
        });
        assert_linear(name, |count| {
            let attributes = numbered(repeated, count / repeated.len());
            format!("{{{attributes}}}\na\n")
        });
        assert_linear(name, |count| {
            let attributes = numbered(repeated, count / repeated.len());
            format!("{{{attributes}}}\n```tip\na\n```\n")
        });
    }
}

#[test]
fn test_time_grows_with_the_classes_and_the_parts_of_a_paragraph() {
    // Given — both make up half the text, so their product grows as its square
    let part = "a {{ n }} ";

    // When / Then
    assert_linear("classes of a split paragraph", |count| {
        let classes = numbered(".a# ", count / 2 / ".a# ".len());
        let parts = part.repeat(count / 2 / part.len());
        format!("{{{classes}}}\n{parts}\n")
    });
}

#[test]
fn test_time_grows_with_the_length_of_directives() {
    // Given — what is repeated, `a#` numbered, and what stands once before it
    let cases = [
        ("unknown directives", "", "```{a}\nb\n```\n"),
        ("directives", "", "```{note}\nb\n```\n"),
        (
            "directives defining a link each",
            "",
            "```{note}\n[a#]: /b\n[a#]\n```\n",
        ),
        (
            "quoted directives defining a link each",
            "",
            "> ```{note}\n> [a#]: /b\n> ```\n",
        ),
        (
            "directives in one another defining a link each",
            "",
            "````{note}\n[a#]: /b\n```{note}\n[ca#]: /b\n```\n````\n",
        ),
        ("alerts", "", "> [!NOTE]\n> b\n\n"),
        ("fences of colons", "", ":::a\nb\n:::\n"),
        ("fences of colons without an end", "", ":::a\n"),
        ("directives of colons", "", ":::{note}\nb\n:::\n"),
        (
            "fences of colons defining a link each",
            "",
            "> :::\n> [a#]: /b\n> [a#]\n> :::\n",
        ),
        ("options", "```{note}\n", ":a#: b\n"),
        ("options in a block", "```{note}\n---\n", "a#: b\n"),
        ("a folded value", "```{note}\n---\na: >\n", "  b\n\n"),
        ("a value on many lines", "```{note}\n---\na: b\n", "  c\n"),
        ("a quoted value", "```{note}\n---\na: \"", "\\n\\\n "),
        ("comments among the options", "```{note}\n---\n", "# a\n"),
        ("wrapped titles", "```{table} a\n", "b *c*\n"),
        ("terms", "```{glossary}\n", "a#\n  b\n\n"),
        ("rows", "```{list-table}\n", "* - a\n  - b\n"),
        (
            "blocks of reStructuredText",
            "",
            "```{eval-rst}\n.. |a#| replace:: b\n```\n",
        ),
        ("tabs in reStructuredText", "```{eval-rst}\n", "a\t*b*\n"),
        (
            "tabs in quoted reStructuredText",
            "> ```{eval-rst}\n",
            ">\ta\t:b:`c`\n",
        ),
    ];

    for (name, before, repeated) in cases {
        assert_linear(name, |count| {
            format!("{before}{}", numbered(repeated, count / repeated.len()))
        });
    }
}

#[test]
fn test_time_grows_with_the_number_of_includes() {
    // Given — includes of files that define names and include more of both formats
    let cases = [
        ("Markdown", "```{include} sub/a.md\n```\n"),
        (
            "Markdown at other levels and paths",
            "```{include} sub/a.md\n:heading-offset: 2\n:relative-images:\n:relative-docs: .\n```\n",
        ),
        (
            "reStructuredText",
            "```{include} sub/a.rst\n:parser: rst\n```\n",
        ),
        ("both in one another", "```{include} sub/both.md\n```\n"),
        (
            "both in embedded reStructuredText",
            "```{eval-rst}\n.. include:: sub/both.rst\n```\n",
        ),
    ];

    for (name, repeated) in cases {
        assert_linear(name, |count| repeated.repeat(count / 20));
    }
}

#[test]
fn test_time_grows_with_the_number_of_examples_in_both_formats() {
    // Given — pairs that define a role each, below as many link definitions
    let example = "````{markup-example}\n```{rst-example}\n.. role:: r#(code)\n```\n\
                   ```{myst-example}\n[a#]: /b\n:::{role} r#(code)\n:::\n```\n````\n";

    // When / Then
    assert_linear("examples", |count| {
        let count = count / example.len();
        numbered("[l#]: /a\n", count) + "\n" + &numbered(example, count)
    });
}

#[test]
fn test_time_grows_with_the_number_of_names() {
    // Given — headings of one text and labels, which are told apart
    let cases = [
        ("headings in quotes", "", "> # a\n\n"),
        ("targets", "", "(a#)=\n\nb\n\n"),
        ("targets in a row", "", "(a#)=\n\n"),
        ("targets of one name", "", "(a)=\n\n"),
    ];

    for (name, before, repeated) in cases {
        assert_linear(name, |count| {
            format!("{before}{}", numbered(repeated, count / repeated.len()))
        });
    }
}

#[test]
fn test_time_grows_with_the_length_of_front_matter() {
    // Given — what is repeated, and what stands once before and behind it
    let cases = [
        ("fields", "", "a#: b\n", ""),
        ("refused fields", "", "a#: &a# [*a#]\n", ""),
        ("refused fields on one line", "{", "a#: &a# [*a#], ", "}"),
        ("a list", "a: [", "b, ", "]"),
        ("mappings in a list", "a:\n", "- b: c\n", ""),
        ("lists without an end", "a: ", "[", ""),
        ("mappings without an end", "", "{a: ", ""),
        ("mappings without a value", "a: ", "? ", ""),
        ("lists in one line", "", "- ", ""),
        ("a long text", "abstract: |\n", "  b *c*\n", ""),
        ("a folded text", "abstract: >\n", "  b *c*\n", ""),
        ("a long line", "abstract: ", "b {c}`d` ", ""),
        ("a quoted text", "a: \"", "\\n\\\n ", "\""),
        ("a quoted text without an end", "a: '", "''\n ", ""),
        ("a plain text on many lines", "a:\n", "  b\n", ""),
        ("comments", "", "# a\n", "a: b\n"),
        ("blank lines", "a: b\n", "\n", "c: d\n"),
        ("anchors", "a: b\n", "a#: &b [*b]\n", ""),
        ("aliases", "a: &a {b: c}\n", "a#: *a\n", ""),
        ("merged mappings", "a: &a {b: c}\n", "a#: {<<: *a}\n", ""),
        ("equal names", "", "a: b\n", ""),
        ("tags", "a:\n", "- !!str b\n", ""),
        (
            "substitutions",
            "myst:\n  substitutions:\n",
            "    a#: b\n",
            "",
        ),
        (
            "substitutions beside the settings",
            "substitutions:\n",
            "  a#: [b]\n",
            "",
        ),
        ("digits", "a: ", "9", ""),
        ("documents", "", "a: b\n--- \n", ""),
    ];

    // A long name, and how it is used again.
    let long_names = [
        ("aliases of a long name", "{&a ", ": 1, ", "*a : 2, ", "}"),
        (
            "merging a long name",
            "m: &m {",
            ": 1}\ny: {<<: [",
            "*m, ",
            "]}",
        ),
    ];

    // What holds a list, all of whose uses stand for more than fits a field.
    let holders = [
        ("a field of aliases", "b: "),
        (
            "a title of aliases",
            "myst: {title_to_header: true}\ntitle: ",
        ),
        ("settings of aliases", "myst: "),
        (
            "a substitution of aliases",
            "myst:\n  substitutions:\n    b: ",
        ),
        ("languages of aliases", "myst:\n  number_code_blocks: "),
        ("a slug function of aliases", "myst:\n  heading_slug_func: "),
    ];
    for (name, holder) in holders {
        assert_linear(name, |count| {
            let list = "b, ".repeat(count / 6);
            let aliases = "*a, ".repeat(count / 8);
            format!("---\na: &a [{list}]\n{holder}[{aliases}]\n---\n\nx\n")
        });
    }

    for (name, before, behind_name, repeated, behind) in long_names {
        assert_linear(name, |count| {
            let long = "K".repeat(count / 2);
            let repeated = repeated.repeat(count / 2 / repeated.len());
            format!("---\n{before}{long}{behind_name}{repeated}{behind}\n---\n\nx\n")
        });
    }
    for (name, before, repeated, behind) in cases {
        assert_linear(name, |count| {
            let repeated = numbered(repeated, count / repeated.len());
            format!("---\n{before}{repeated}{behind}\n...\n\nx\n")
        });
    }
}

/// Checks that the time of a text of a length, which `text` makes, grows with
/// it.
fn assert_linear(name: &str, text: impl Fn(usize) -> String) {
    // Given
    let texts = [SHORT, SHORT * FACTOR as usize].map(text);

    // When
    let [short, long] = shortest_times(&texts);

    // Then
    assert!(long < short * LIMIT, "{name}: {short:?} and {long:?}");
}
