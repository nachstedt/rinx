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

/// The names offered behind `fence`, and what `image` and `glossary` write.
fn behind(fence: &str, rest: FenceRest, format: TextFormat) -> (Vec<String>, [String; 2]) {
    let context = DirectiveContext::Fence(FenceNameContext {
        typed: String::new(),
        replace: 4..4,
        rest,
        fence: fence.to_string(),
        margin: "> ".to_string(),
    });
    let items = items(&context, format);
    let written = ["image", "glossary"].map(|name| new_text(named(&items, name)).to_string());
    (items.into_iter().map(|item| item.label).collect(), written)
}

#[test]
fn test_a_fence_is_offered_every_directive_and_embedded_rst() {
    // Given
    let mut directives = labels(&name_context(false, false));

    // When
    let (colons, _) = behind(":::", FenceRest::Nothing, TextFormat::Plain);
    let (backticks, _) = behind("```", FenceRest::Nothing, TextFormat::Plain);

    // Then
    assert_eq!(colons, directives);
    directives.push(EVAL_RST.to_string());
    assert_eq!(backticks, directives);
}

#[test]
fn test_a_name_behind_a_fence_writes_what_is_missing() {
    // Given
    let snippet = TextFormat::Snippet;
    let whole = ["image} $1\n> ````$0", "glossary}\n> $0\n> ````"];
    let cases = [
        (FenceRest::Nothing, snippet, whole),
        (
            FenceRest::Nothing,
            TextFormat::Plain,
            ["image} ", "glossary}"],
        ),
        (FenceRest::Argument, snippet, ["image}", "glossary}"]),
        (FenceRest::Closed, snippet, ["image", "glossary"]),
    ];

    for (rest, format, expected) in cases {
        // When / Then
        assert_eq!(behind("````", rest, format).1, expected);
    }
}
