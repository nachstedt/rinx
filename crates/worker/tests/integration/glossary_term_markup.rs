//! Inline markup in a glossary term, end to end: Sphinx reads each term as
//! inline text, shows it so, and names the term by the text without markup.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser as parser;
use rinx_renderer as renderer;

/// The page of `input`.
fn render(input: &str) -> renderer::RenderOutput {
    let ast = parser::parse("page.rst", input, &parser::ParseCtx::default()).document;
    let index = analyzer::build_project_index(
        std::slice::from_ref(&ast),
        "page.rst",
        &EntitySchema::empty(),
    );
    renderer::render(&ast, &index, &ast.path)
}

/// A glossary of `terms`, each with a definition, and `below` it.
fn glossary(terms: &[&str], below: &str) -> String {
    let entries: Vec<String> = terms
        .iter()
        .map(|term| format!("   {term}\n      Def.\n\n"))
        .collect();
    let entries = entries.concat();
    format!(".. glossary::\n\n{entries}{below}\n")
}

#[test]
fn test_a_term_shows_its_markup_and_is_named_without_it() {
    // Given — each term, its `id`, what it shows and its name, as Sphinx has
    // them (its `id` aside, which rinx makes its own way)
    for (term, id, shown, name) in [
        (
            "*big* term",
            "term-big-term",
            "<em>big</em> term",
            "big term",
        ),
        (r"\*args", "term-*args", "*args", "*args"),
        (
            "range -- of",
            "term-range----of",
            "range – of",
            "range -- of",
        ),
        (
            "|product| key",
            "term-product-key",
            "ACME key",
            "product key",
        ),
        ("plain : p", "term-plain", "plain", "plain"),
    ] {
        let input = glossary(
            &[term],
            &format!(
                "See :term:`x <{name}>` and :any:`y <{name}>`.\n\n.. |product| replace:: ACME"
            ),
        );

        // When
        let output = render(&input);

        // Then
        let html = &output.html;
        assert!(
            html.contains(&format!("<dt id=\"{id}\">{shown}</dt>")),
            "{term}: {html}"
        );
        assert_eq!(
            html.matches(&format!("href=\"#{id}\"")).count()
                + html.matches(&format!("href=\"page.html#{id}\"")).count(),
            2,
            "{term}: {html}"
        );
        assert!(output.broken_links.is_empty(), "{term}: {html}");
    }
}

#[test]
fn test_a_literal_term_is_found_by_its_text() {
    // Given — CPython's glossary
    let input = glossary(&["``>>>``", "``...``"], "See :term:`>>>` and :term:`...`.");

    // When
    let output = render(&input);

    // Then
    assert!(output.broken_links.is_empty(), "{}", output.html);
    assert!(output.html.contains("id=\"term-...\""), "{}", output.html);
}

#[test]
fn test_anonymous_references_in_a_sorted_glossary_pair_in_the_written_order() {
    // Given — sorted, the second entry comes first
    let input = "\
.. glossary::
   :sorted:

   `b`__
      Def.

   a `c`__
      Def.

__ https://b.example
__ https://c.example
";

    // When
    let html = render(input).html;

    // Then
    let c = html.find("a <a href=\"https://c.example\">c</a>");
    let b = html.find("<a href=\"https://b.example\">b</a>");
    assert!(c.is_some() && c < b, "{html}");
}

#[test]
fn test_a_sorted_glossary_orders_terms_as_shown() {
    // Given — the first term reads "zeta"
    let input = ".. glossary::\n   :sorted:\n\n   |a|\n      Def.\n\n   *beta*\n      Def.\n\n.. |a| replace:: zeta\n";

    // When
    let html = render(input).html;

    // Then
    assert!(html.find("beta") < html.find("zeta"), "{html}");
}

#[test]
fn test_a_broken_reference_in_a_term_is_reported_where_it_is_written() {
    // Given
    let input = glossary(&["See :ref:`gone`"], "");

    // When
    let output = render(&input);

    // Then
    let [broken] = &output.broken_links[..] else {
        panic!("{:?}", output.broken_links);
    };
    let start = broken.span.expect("a position").start;
    assert_eq!((start.line, start.column), (3, 8));
}

#[test]
fn test_two_terms_differing_only_in_markup_are_one_name() {
    // Given
    let input = glossary(&["*foo*", "foo"], "");
    let parsed = parser::parse("page.rst", &input, &parser::ParseCtx::default());

    // When
    let index = analyzer::build_project_index(
        std::slice::from_ref(&parsed.document),
        "page.rst",
        &EntitySchema::empty(),
    );

    // Then
    assert!(index.glossary_terms.is_empty());
    assert_eq!(index.ambiguous_definitions.glossary_terms.len(), 1);
}
