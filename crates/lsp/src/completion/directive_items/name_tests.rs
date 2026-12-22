//! Completing a directive's name.

use super::test_support::*;
use super::*;

#[test]
fn test_name_items_offer_every_directive_by_each_spelling() {
    // When
    let labels = labels(&name_context(false, false));

    // Then — the table, the default domain's bare names and every
    // qualified one, and the schema's types
    for expected in [
        "note",
        "needtable",
        "function",
        "py:function",
        "c:function",
        "option",
        "std:option",
        "glossary",
        "std:glossary",
        "currentmodule",
        "c:namespace",
        "req",
        "spec",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "no `{expected}`"
        );
    }
    for once in ["function", "option", "glossary"] {
        assert_eq!(labels.iter().filter(|label| *label == once).count(), 1);
    }
    assert!(!labels.iter().any(|label| label == "namespace"));
    assert!(!labels.iter().any(|label| label == "std:toctree"));
}

#[test]
fn test_name_items_describe_a_directive_by_its_spec() {
    // When
    let items = items(&name_context(false, false), TextFormat::Plain);

    // Then
    assert_eq!(
        named(&items, "toctree").detail.as_deref(),
        Some("A table of contents linking other documents into the navigation.")
    );
    assert_eq!(named(&items, "req").detail.as_deref(), Some("Requirement"));
}

#[test]
fn test_name_insertion_writes_the_colons_and_an_argument_s_space() {
    // When
    let items = items(&name_context(false, false), TextFormat::Plain);

    // Then
    assert_eq!(new_text(named(&items, "image")), "image:: ");
    assert_eq!(new_text(named(&items, "toctree")), "toctree::");
    assert_eq!(
        named(&items, "image").insert_text_format,
        Some(InsertTextFormat::PLAIN_TEXT)
    );
}

#[test]
fn test_name_insertion_writes_only_the_name_when_the_colons_follow() {
    // When
    let items = items(&name_context(true, false), TextFormat::Snippet);

    // Then
    assert_eq!(new_text(named(&items, "image")), "image");
}

#[test]
fn test_name_insertion_writes_the_space_after_the_dots() {
    // When
    let items = items(&name_context(false, true), TextFormat::Plain);

    // Then
    assert_eq!(new_text(named(&items, "note")), " note::");
}

#[test]
fn test_name_insertion_as_a_snippet_stops_at_the_argument_and_the_content() {
    // When
    let items = items(&name_context(false, false), TextFormat::Snippet);

    // Then
    assert_eq!(new_text(named(&items, "figure")), "figure:: $1\n\n   $0");
    assert_eq!(new_text(named(&items, "image")), "image:: $1$0");
    assert_eq!(new_text(named(&items, "note")), "note::\n\n   $0");
    assert_eq!(
        named(&items, "note").insert_text_format,
        Some(InsertTextFormat::SNIPPET)
    );
}
