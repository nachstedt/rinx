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

#[test]
fn test_time_grows_with_the_length_of_the_text() {
    // Given — what is repeated, and what stands once before it
    let cases = [
        ("refused links on one line", "", "[a](b) "),
        ("refused roles on several lines", "", "{a}`b`\n"),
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
        ("directives", "", "```{a}\nb\n```\n"),
    ];

    for (name, before, repeated) in cases {
        let length = 1500 / repeated.len();
        let texts = [length, length * FACTOR as usize]
            .map(|count| format!("{before}{}", repeated.repeat(count)));

        // When
        let [short, long] = shortest_times(&texts);

        // Then
        assert!(long < short * LIMIT, "{name}: {short:?} and {long:?}");
    }
}
