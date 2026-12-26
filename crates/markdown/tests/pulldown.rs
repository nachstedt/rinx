//! Compares the markup within a text with what `pulldown-cmark` reads.
//!
//! It is another reading of the specification, not the one ported here, so this
//! finds mistakes that a comparison with markdown-it-py cannot. Where the two
//! are known to differ, [`KNOWN_DIFFERENCES`] shows how, and the property test
//! leaves such texts out.

mod outline_of_inlines;

use std::sync::LazyLock;

use outline_of_inlines::{of_pulldown, of_rinx};
use proptest::prelude::*;
use regex::Regex;

/// Defines what the texts refer to.
const DEFINITIONS: &str = "\n\n[a]: /a\n[b]: /b 'b'\n";

/// Texts that are read differently, with what rinx and `pulldown-cmark` make
/// of each. In all but the last, rinx does as markdown-it does, and
/// `pulldown-cmark` as the specification says.
const KNOWN_DIFFERENCES: [(&str, &str, &str); 9] = [
    // An image with something other than a destination in its parentheses is
    // not taken for a reference, but the link behind the `!` is.
    (
        "![a](x y)",
        r#"!{link "/a" "" a}(x y)"#,
        r#"{image "/a" "" a}(x y)"#,
    ),
    // Neither is a link, when the text ends after the parenthesis.
    ("[a](", "[a](", r#"{link "/a" "" a}("#),
    // A backslash takes a line ending into the destination.
    ("[x](\\\ny)", r#"{link "\\\ny" "" x}"#, "[x]({hard}y)"),
    // Any second pair of brackets counts as a label, even when it cannot be one
    // for the brackets in it ...
    ("[a][x[y]]", "[a][x[y]]", r#"{link "/a" "" a}[x[y]]"#),
    // ... and where it ends is decided by the markup in it.
    ("[a][`]`", r#"{link "/a" "" a}[{code ]}"#, "[a][{code ]}"),
    // The end of a link counts as a space, not as `]`, so that the last `*`
    // can only close.
    (
        "[**x!*](/u)",
        r#"{link "/u" "" *{em x!}}"#,
        r#"{link "/u" "" **x!*}"#,
    ),
    // The start of an image counts as a space, not as `[`.
    (
        "![*!x**](/u)",
        r#"{image "/u" "" {em !x}*}"#,
        r#"{image "/u" "" *!x**}"#,
    ),
    // A link in the description of an image does not keep a link around the
    // image from being one.
    (
        "[![[a]](/u)](/v)",
        r#"{link "/v" "" {image "/u" "" {link "/a" "" a}}}"#,
        r#"[{image "/u" "" {link "/a" "" a}}](/v)"#,
    ),
    // `pulldown-cmark` overlooks the backslash.
    (r"[a]\[b]", r#"{link "/a" "" a}[b]"#, r#"{link "/b" "b" a}"#),
];

#[test]
fn test_known_differences_are_as_described() {
    for (text, rinx, pulldown) in KNOWN_DIFFERENCES {
        // Given
        let text = text.to_string() + DEFINITIONS;

        // When / Then
        assert_eq!(of_rinx(&text), rinx, "{text}");
        assert_eq!(of_pulldown(&text), pulldown, "{text}");
    }
}

/// Whether `text` may hold one of [`KNOWN_DIFFERENCES`].
fn may_differ(text: &str) -> bool {
    /// Punctuation before the delimiters at the end of a link, or behind those
    /// at the start of an image.
    static FLANKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[[:punct:]][*_]+\]|!\[[*_]+[[:punct:]]").expect("a valid pattern")
    });
    /// A link in an image in a link.
    static LINK_IN_IMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)\[.*!\[.*\[.*\].*\].*\]\(").expect("a valid pattern"));
    let is_followed = |by: &str, expected: &[&str]| {
        text.match_indices(by).all(|(at, _)| {
            let rest = &text[at + by.len()..];
            expected.iter().any(|expected| rest.starts_with(expected))
        })
    };
    !is_followed("](", &["/u)", "</v w> 't')"])
        || !is_followed("][", &["]", "a]", "b]"])
        || text.contains(r"]\[")
        || FLANKS.is_match(text)
        || LINK_IN_IMAGE.is_match(text)
}

/// A paragraph of the pieces that the rules for markup react to. No line of it
/// starts another block.
fn paragraph() -> impl Strategy<Value = String> {
    let markup = prop::sample::select(vec![
        "*",
        "**",
        "_",
        "__",
        "`",
        "``",
        "[",
        "![",
        "]",
        "](/u)",
        "](</v w> 't')",
        "[a]",
        "[b][]",
        "[x][a]",
        "<b c='",
        "'>",
        "<b>",
        "<!--",
        "-->",
        "<ab:c>",
        "&amp;",
        "\\",
        "\\\nx",
        "  \nx",
        "\nx",
        "é",
        ".",
        " ",
        "(",
        ")",
        "\"",
        "!",
    ]);
    let piece = prop_oneof![4 => markup.prop_map(str::to_string), 1 => "[a-c]{1,3}"];
    prop::collection::vec(piece, 0..16).prop_map(|pieces| format!("x{}x", pieces.concat()))
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2000,
        max_global_rejects: 20_000,
        ..ProptestConfig::default()
    })]
    #[test]
    fn test_markup_is_read_as_pulldown_cmark_reads_it(paragraph in paragraph()) {
        // Given
        prop_assume!(!may_differ(&paragraph));
        let text = paragraph + DEFINITIONS;

        // When / Then
        prop_assert_eq!(of_rinx(&text), of_pulldown(&text));
    }
}
