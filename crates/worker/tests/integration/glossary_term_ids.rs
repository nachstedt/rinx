//! The `id` of a glossary term and the spelling it is known by, end to end:
//! Sphinx's `make_glossary_term` keeps the term's case in both, and
//! `StandardDomain._resolve_term_xref` finds a term as written before it
//! ignores case.

use crate::test_support::names_of;
use rinx_analyzer as analyzer;
use rinx_ast::{Document, TermName};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_parser as parser;
use rinx_renderer as renderer;

/// The documents `sources` write, each a path and its text, and their index.
fn index(sources: &[(&str, &str)]) -> (Vec<Document>, ProjectIndex) {
    let documents: Vec<Document> = sources
        .iter()
        .map(|(path, text)| parser::parse(path, text, &parser::ParseCtx::default()).document)
        .collect();
    let index = analyzer::build_project_index(&documents, sources[0].0, &EntitySchema::empty());
    (documents, index)
}

/// The page of a site of `source` alone.
fn render(source: &str) -> renderer::RenderOutput {
    let (documents, index) = index(&[("page.rst", source)]);
    renderer::render(&documents[0], &index, "page.rst")
}

/// The id and the text of each `<dt>` of `html`, in order.
fn terms(html: &str) -> Vec<(&str, &str)> {
    html.split("<dt id=\"")
        .skip(1)
        .map(|rest| {
            let (id, rest) = rest.split_once("\">").unwrap();
            (id, rest.split_once("</dt>").unwrap().0)
        })
        .collect()
}

/// A glossary of `names`, each with a definition, and `below` it.
fn glossary(names: &[&str], below: &str) -> String {
    let entries: Vec<String> = names
        .iter()
        .map(|name| format!("   {name}\n      Def.\n\n"))
        .collect();
    format!(".. glossary::\n\n{}{below}\n", entries.concat())
}

#[test]
fn test_a_term_has_the_id_sphinx_gives_it() {
    // Given — a taken id and a name nothing is left of are numbered
    let expected = [
        ("term-0", "<code>&gt;&gt;&gt;</code>"),
        ("term-...", "<code>...</code>"),
        ("term-GIL", "GIL"),
        ("term-I-O-bound", "I/O-bound"),
        ("term-__slots__", "__slots__"),
        ("term-C", "C"),
        ("term-1", "C++"),
        ("term-Cafe", "Café"),
        ("term-2", "環境"),
    ];
    let names = [
        "``>>>``",
        "``...``",
        "GIL",
        "I/O-bound",
        r"\__slots__",
        "C",
        "C++",
        "Café",
        "環境",
    ];

    // When
    let output = render(&glossary(&names, ""));

    // Then
    assert_eq!(terms(&output.html), expected);
}

#[test]
fn test_a_term_is_found_in_another_case() {
    // Given / When
    let output = render(&glossary(
        &["GIL", "C", "C++"],
        ":term:`GIL` :term:`gil` :any:`gil` :term:`c++`",
    ));

    // Then
    assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
    assert_eq!(output.html.matches("#term-GIL\"").count(), 3);
    assert_eq!(output.html.matches("#term-0\"").count(), 1);
}

#[test]
fn test_terms_differing_in_case_are_two_terms() {
    // Given
    let source = glossary(&["Gil", "GIL"], ":term:`Gil` :term:`GIL` :any:`GIL`");

    // When
    let output = render(&source);
    let (_, index) = index(&[("page.rst", &source)]);

    // Then
    assert!(output.broken_links.is_empty(), "{:?}", output.broken_links);
    assert_eq!(output.html.matches("#term-Gil\"").count(), 1);
    assert_eq!(output.html.matches("#term-GIL\"").count(), 2);
    assert!(names_of(&index).ambiguous_definitions.is_empty());
    let anchors: Vec<_> = index
        .genindex_entries
        .iter()
        .map(|entry| (entry.primary.as_str(), entry.anchor.as_str()))
        .collect();
    assert_eq!(anchors, [("Gil", "term-Gil"), ("GIL", "term-GIL")]);
}

#[test]
fn test_a_reference_two_terms_match_only_without_case_links_to_neither() {
    // Given — Sphinx links the one it read last
    let glossary_a = glossary(&["Gil"], "");
    let glossary_b = glossary(&["GIL"], "");
    let (documents, index) = index(&[
        ("page.rst", ":term:`gil` :any:`gil`\n"),
        ("a.rst", &glossary_a),
        ("b.rst", &glossary_b),
    ]);

    // When
    let output = renderer::render(&documents[0], &index, "page.rst");

    // Then
    let messages: Vec<String> = output
        .broken_links
        .iter()
        .map(renderer::BrokenLink::message)
        .collect();
    assert_eq!(
        messages,
        [
            "broken ambiguous term 'gil' (could be 'GIL' or 'Gil')",
            "broken ambiguous any reference 'gil' (could be :std:term:`GIL` or :std:term:`Gil`)",
        ]
    );
}

#[test]
fn test_the_index_holds_the_id_the_page_writes() {
    // Given — terms whose id depends on the others of the page
    let source = glossary(&["+", "C", "C++", "Term"], "");

    // When
    let output = render(&source);
    let (_, index) = index(&[("page.rst", &source)]);

    // Then
    for (id, name) in terms(&output.html) {
        let location = &names_of(&index).glossary_terms[&TermName::new(name)];
        assert_eq!(location.anchor, id, "{name}");
    }
}
