//! The order of a `:sorted:` glossary, end to end: Sphinx's `GlossarySorter`
//! runs after substitutions and before smart typography, so a dash the author
//! typed and one made of hyphens have different places.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser::{self as parser, ParseCtx, ParserConfig};
use rinx_renderer as renderer;

/// Substitutions defined below their uses, each sorted elsewhere by its name.
const DEFINITIONS: &str = "\
.. |z| replace:: *b* – c
.. |nested| replace:: a |z|
.. |dash| unicode:: 0x2013
   :trim:
.. |logo| image:: a.png
";

/// The place in the source of each entry of a sorted glossary of `terms`, in
/// the order the page shows them, with `smartquotes` on or off.
fn order(terms: &[&str], smartquotes: bool) -> Vec<usize> {
    let entries: Vec<String> = terms
        .iter()
        .enumerate()
        .map(|(i, term)| format!("   {term}\n      At {i}.\n\n"))
        .collect();
    let source = format!(
        ".. glossary::\n   :sorted:\n\n{}{DEFINITIONS}",
        entries.concat()
    );
    let config = ParserConfig {
        smartquotes,
        ..ParserConfig::default()
    };
    let ctx = ParseCtx::default().with_parser_config(&config);
    let document = parser::parse("page.rst", &source, &ctx).document;
    assert_eq!(document.diagnostics, [], "{source}");
    let index = analyzer::build_project_index(
        std::slice::from_ref(&document),
        "page.rst",
        &EntitySchema::empty(),
    );
    let html = renderer::render(&document, &index, "page.rst").html;
    html.split("At ")
        .skip(1)
        .map(|rest| rest.split_once('.').unwrap().0.parse().unwrap())
        .collect()
}

#[test]
fn test_a_sorted_glossary_has_the_order_of_sphinx() {
    // Given — the orders Sphinx 9.0.4 shows, the same with and without smart
    // typography
    for (terms, expected) in [
        // Typed dashes, ellipses and quotes follow every letter.
        (vec!["a – b", "a b", "a -- b"], [2, 1, 0]),
        (vec!["a…", "ab", "a..."], [2, 1, 0]),
        (vec!["“a”", "a", "\"a\""], [2, 1, 0]),
        (vec!["it’s", "its", "it's"], [2, 1, 0]),
        // Markup does not count, nor does a further term or an index key.
        (vec!["*a – b*", "a b", "*a* -- b"], [2, 1, 0]),
        (vec!["b\n   0", "a\n   z", "c\n   1"], [1, 0, 2]),
        (vec!["b : 0", "a : z", "c : 1"], [1, 0, 2]),
        // A substitution counts as what it shows, an image by its name.
        (vec!["|z|", "c", "b -- c"], [2, 0, 1]),
        (vec!["|nested|", "b", "a -- c"], [2, 0, 1]),
        (vec!["a |dash| b", "a -- b", "ab"], [1, 2, 0]),
        (vec!["|logo|", "m", "b"], [2, 0, 1]),
        // Blanks count as they are written.
        (vec!["a b", "a\u{a0}b", "a  b"], [2, 0, 1]),
        // Case does not count, and an accent only between equal letters.
        (vec!["É", "f", "E"], [2, 0, 1]),
    ] {
        for smartquotes in [true, false] {
            // When / Then
            assert_eq!(
                order(&terms, smartquotes),
                expected,
                "{terms:?}, smartquotes = {smartquotes}"
            );
        }
    }
}
