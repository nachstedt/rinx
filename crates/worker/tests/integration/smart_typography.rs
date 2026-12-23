//! Smart typography end to end: it changes what a page shows, and nothing a
//! name, an id or a link is made of — Sphinx sets it after docutils took them.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser::{self as parser, ParseCtx, ParserConfig};
use rinx_renderer as renderer;
use rinx_renderer::EntityTemplates;
use rinx_renderer::config::SiteConfig;

/// The HTML of the document `input`, parsed under `config`.
fn render(input: &str, config: &ParserConfig) -> String {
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
    assert_eq!(output.broken_links, [], "{}", output.html);
    output.html
}

const PAGE: &str = "\
Page
====

.. contents:: What's in--side

.. |new| replace:: brand-new

.. _spot:

What's |new| in a--b
--------------------

See :ref:`spot`, `it's here <https://example.com/a--b>`_, `it's here`_ and
:term:`dog's life`.

It's Named
----------

Back to `It's Named`_, \"``it's``\" and \\\"so\\\".

.. glossary::

   dog's life
      Easy.
";

#[test]
fn test_smart_typography_changes_what_is_shown_and_no_name() {
    // Given / When
    let html = render(PAGE, &ParserConfig::default());

    // Then — the ids are those Sphinx 9.0.4 writes
    for expected in [
        "id=\"what-s-in-side\"",
        ">What’s in–side<",
        "id=\"what-s-new-in-a-b\"",
        "What’s brand-new in a–b",
        "href=\"https://example.com/a--b\">it’s here</a>",
        "href=\"#it-s-named\">It’s Named</a>",
        "id=\"term-dog's-life\"",
        ">dog’s life",
        "it's</code>” and \"so\"",
    ] {
        assert!(
            html.contains(expected),
            "{expected:?} missing from:\n{html}"
        );
    }
    assert_eq!(
        html.matches("href=\"https://example.com/a--b\"").count(),
        2,
        "{html}"
    );
}

#[test]
fn test_smart_typography_is_turned_off_by_the_parse_configuration() {
    // Given
    let config = parser::load_parser_config("smartquotes = false\n").expect("valid");

    // When
    let html = render(PAGE, &config);

    // Then
    assert!(html.contains("What's brand-new in a--b"), "{html}");
    assert!(!html.contains(['’', '“', '”', '–']), "{html}");
}
