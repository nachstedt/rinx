//! Completing an option's value.

use super::super::directive_context::ArgumentContext;
use super::test_support::*;
use super::*;

#[test]
fn test_value_items_offer_a_choice_s_words_over_the_whole_value() {
    // When
    let items = items(
        &value_context("figure", "align", "ce", 2),
        TextFormat::Plain,
    );

    // Then
    let center = named(&items, "center");
    let Some(CompletionTextEdit::Edit(edit)) = &center.text_edit else {
        panic!("no edit");
    };
    assert_eq!(edit.range.start.character, 10);
    assert_eq!(edit.range.end.character, 12);
}

#[test]
fn test_value_items_of_a_block_picture_s_align_are_the_horizontal_three() {
    for directive in ["image", "figure"] {
        // When
        let labels = labels(&value_context(directive, "align", "", 0));

        // Then — docutils refuses the vertical three outside a substitution
        assert_eq!(labels, ["left", "center", "right"], "{directive}");
    }
}

#[test]
fn test_value_items_of_a_substitution_image_s_align_are_the_vertical_three() {
    // Given
    let DirectiveContext::Value(mut context) = value_context("image", "align", "", 0) else {
        panic!("a value context");
    };
    context.directive.in_substitution = true;

    // When
    let labels = labels(&DirectiveContext::Value(context));

    // Then
    assert_eq!(labels, ["top", "middle", "bottom"]);
}

#[test]
fn test_value_items_offer_a_declared_choice_of_an_update_s_field() {
    // When
    let labels = labels(&value_context("entity-update", "status", "", 0));

    // Then — `req`'s values, which `REQ_1` is
    assert_eq!(labels, ["open", "closed"]);
}

#[test]
fn test_value_items_of_a_list_leave_out_the_items_written() {
    // When
    let items = items(
        &value_context("req", "tags", "ui, co", 6),
        TextFormat::Plain,
    );

    // Then
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["core", "docs"]);
    let Some(CompletionTextEdit::Edit(edit)) = &items[0].text_edit else {
        panic!("no edit");
    };
    assert_eq!(edit.range.start.character, 14);
    assert_eq!(edit.range.end.character, 16);
}

#[test]
fn test_value_items_of_free_text_are_none() {
    // When / Then
    assert!(labels(&value_context("figure", "alt", "", 0)).is_empty());
    assert!(labels(&value_context("figure", "nope", "", 0)).is_empty());
}

#[test]
fn test_value_items_of_a_relation_taking_one_target_offer_nothing_after_a_comma() {
    // When — `:links: REQ_1, |` on a `req`, whose `links` takes one target
    let after_comma = labels(&value_context("req", "links", "REQ_1, ", 7));
    let typing = labels(&value_context("req", "links", "RE", 2));

    // Then
    assert!(after_comma.is_empty());
    assert_eq!(typing, ["REQ_1"]);
}

#[test]
fn test_a_path_completes_the_files_beside_the_document() {
    // Given
    let argument = DirectiveContext::Argument(ArgumentContext {
        typed: String::new(),
        replace: 4..4,
    });

    // When / Then
    assert_eq!(
        labels(&value_context("literalinclude", "diff", "a", 1)),
        ["a.png"]
    );
    assert_eq!(labels(&argument), ["a.png"]);
}
