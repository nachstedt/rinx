//! A Markdown document written to make its lowering look at the same text again
//! and again must take time in proportion to its length.
//!
//! `crates/markdown/tests/growth.rs` asks the same of the grammar.

use std::time::{Duration, Instant};

use rinx_parser::{ParseCtx, parse};

/// The longer text is this many times as long as the shorter one.
const FACTOR: u32 = 8;

/// The longer text may take this many times as long as the shorter one: far
/// from `FACTOR` and from its square.
const LIMIT: u32 = FACTOR * 3;

/// The shortest time parsing each of `texts` took in a few rounds, which take
/// the texts in turn, so that a load on the machine meets both. While the second
/// takes too long there are more: a load passes, a slow parser stays slow.
fn shortest_times(texts: &[String; 2]) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 5 && shortest[1] < shortest[0] * LIMIT {
            break;
        }
        for (text, shortest) in texts.iter().zip(&mut shortest) {
            let start = Instant::now();
            let document = parse("a.md", text, &ParseCtx::default()).document;
            *shortest = start.elapsed().min(*shortest);
            assert!(!document.nodes.is_empty() || !document.diagnostics.is_empty());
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
        ("refused links on one line", "", "[a](b) "),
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
        (
            "references to one definition",
            "[a]: https://b.org\n\n",
            "[a] ",
        ),
        ("definitions of one label", "", "[a]: https://b.org\n"),
        ("images in a description", "![", "![a](b.png) "),
        ("escapes", "", "\\*"),
        ("quotation marks", "", "\"a\" "),
        ("paragraphs", "", "a\n\n"),
        ("headings", "", "# a\n\n### b\n\n"),
        ("breaks", "", "***\n\n"),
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
        let length = 1500 / repeated.len();
        let texts = [length, length * FACTOR as usize]
            .map(|count| format!("{before}{}", numbered(repeated, count)));

        // When
        let [short, long] = shortest_times(&texts);

        // Then
        assert!(long < short * LIMIT, "{name}: {short:?} and {long:?}");
    }
}
