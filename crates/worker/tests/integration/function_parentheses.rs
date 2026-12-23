//! The `()` after the name in a `:func:` or `:meth:` reference, end to end: as
//! Sphinx adds it while reading the role, it counts for every name made of the
//! text a reader sees.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser::{self as parser, ParseCtx, ParserConfig};
use rinx_renderer as renderer;
use rinx_renderer::EntityTemplates;
use rinx_renderer::config::SiteConfig;

const PAGE: &str = "\
See :func:`x` here
==================

.. glossary::

   :func:`print`
      A term. :c:func:`q` ends it.

.. py:function:: x(a)

:term:`print()`, `See x() here`_ and :func:`x`.
";

/// The HTML of the document `input`, parsed under `config`, and how many of
/// its references are broken.
fn render(input: &str, config: &ParserConfig) -> (String, usize) {
    let schema = EntitySchema::empty();
    let ctx = ParseCtx::default().with_parser_config(config);
    let ast = parser::parse("page.rst", input, &ctx).document;
    let index = analyzer::build_project_index(std::slice::from_ref(&ast), "page.rst", &schema);
    let output = renderer::render_with_assets(
        &ast,
        &index,
        &ast.path,
        &SiteConfig::default(),
        &renderer::EmbeddedAssets::new(),
        &schema,
        &EntityTemplates::new(),
    );
    (output.html, output.broken_links.len())
}

#[test]
fn test_function_parentheses_are_part_of_headings_and_terms() {
    // Given / When
    let (html, broken) = render(PAGE, &ParserConfig::default());

    // Then — the ids are those Sphinx 9.0.4 writes; `print` and `q` are not defined
    for expected in [
        "id=\"see-x-here\"",
        "x()</code>",
        "print()</code>",
        "q()</code>",
        "id=\"term-print\"",
        "href=\"page.html#term-print\"",
        "href=\"#see-x-here\"",
    ] {
        assert!(
            html.contains(expected),
            "{expected:?} missing from:\n{html}"
        );
    }
    assert_eq!(broken, 2, "{html}");
}

#[test]
fn test_function_parentheses_are_turned_off_by_the_parse_configuration() {
    // Given
    let config = parser::load_parser_config("add_function_parentheses = false\n").expect("valid");
    let page = PAGE.replace("()", "");

    // When
    let (html, broken) = render(&page, &config);

    // Then
    assert!(!html.contains("()</code>"), "{html}");
    assert!(html.contains("href=\"page.html#term-print\""), "{html}");
    assert_eq!(broken, 2, "{html}");
}
