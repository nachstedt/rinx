//! Glossary terms in the general index, end to end: Sphinx's
//! `make_glossary_term` lists each term as a `single` main entry, filed under
//! the term's index key.

use rinx_analyzer as analyzer;
use rinx_entity::EntitySchema;
use rinx_parser as parser;
use rinx_renderer as renderer;
use rinx_renderer::config::SiteConfig;

/// The body of the general index of a site of one page, `input`.
fn general_index(input: &str) -> String {
    let ast = parser::parse("page.rst", input, &parser::ParseCtx::default()).document;
    let index = analyzer::build_project_index(
        std::slice::from_ref(&ast),
        "page.rst",
        &EntitySchema::empty(),
    );
    renderer::render_genindex(&index, &SiteConfig::default(), "{{ body }}").unwrap()
}

/// The headings of `html` in order, each with the text of its section.
fn sections(html: &str) -> Vec<(&str, &str)> {
    html.split("<h2 id=\"")
        .skip(1)
        .map(|section| {
            let (id, rest) = section.split_once("\">").unwrap();
            (id, rest)
        })
        .collect()
}

#[test]
fn test_every_term_is_listed_as_a_main_entry_linking_to_it() {
    // Given — two terms of one entry, one with markup, and a nested glossary
    let input = "\
.. glossary::

   *big* term
   other
      Def.

      .. glossary::

         inner
            Def.
";

    // When
    let html = general_index(input);

    // Then
    for (term, id) in [
        ("big term", "term-big-term"),
        ("other", "term-other"),
        ("inner", "term-inner"),
    ] {
        assert!(
            html.contains(&format!(
                "<li>{term} <strong><a href=\"page.html#{id}\">page.rst</a></strong></li>"
            )),
            "{term}: {html}"
        );
    }
}

#[test]
fn test_a_term_is_filed_under_its_index_key() {
    // Given — keys that are a letter, a word, and in another script
    let input = "\
.. glossary::

   big term : k
      Def.

   Kelvin
      Def.

   zebra : Animals : ignored
      Def.

   環境 : か
      Def.
";

    // When
    let html = general_index(input);

    // Then — a key is the heading as written, as in Sphinx
    let sections = sections(&html);
    let headings: Vec<&str> = sections.iter().map(|(heading, _)| *heading).collect();
    assert_eq!(headings, ["Animals", "k", "K", "か"], "{html}");
    for ((_, section), term) in sections.iter().zip(["zebra", "big term", "Kelvin", "環境"]) {
        assert!(section.contains(&format!("<li>{term} ")), "{term}: {html}");
    }
}

#[test]
fn test_a_term_with_a_semicolon_is_an_entry_and_a_subentry() {
    // Given — Sphinx splits the term as it does any `single` entry
    let input = ".. glossary::\n\n   loop; endless\n      Def.\n";

    // When
    let html = general_index(input);

    // Then
    assert!(
        html.contains(
            "<li>loop<ul>\n<li>endless <strong><a href=\"page.html#term-loop;-endless\">"
        ),
        "{html}"
    );
}

#[test]
fn test_a_term_precedes_the_mentions_of_its_word() {
    // Given — the mention is written first
    let input = ".. index:: word\n\n.. glossary::\n\n   word\n      Def.\n";

    // When
    let html = general_index(input);

    // Then
    assert!(
        html.find("#term-word").unwrap() < html.find("#index-0").unwrap(),
        "{html}"
    );
}
