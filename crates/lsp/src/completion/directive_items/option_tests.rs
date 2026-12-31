//! Completing an option's name.

use super::test_support::*;
use super::*;

#[test]
fn test_option_items_list_a_directive_s_options_and_its_groups() {
    // When
    let labels = labels(&option_context("figure", "a.png", None));

    // Then — its own `:figwidth:` and the picture group's `:alt:`
    assert!(labels.iter().any(|label| label == "figwidth"));
    assert!(labels.iter().any(|label| label == "alt"));
}

#[test]
fn test_option_items_offer_a_name_for_a_block_picture_but_not_for_a_substitution_s() {
    // Given
    let block = option_context("image", "a.png", None);
    let mut in_substitution = option_context("image", "a.png", None);
    if let DirectiveContext::Option(option) = &mut in_substitution {
        option.directive.in_substitution = true;
    }

    // When
    let block = labels(&block);
    let in_substitution = labels(&in_substitution);

    // Then — a substitution may be used more than once, a name may not
    assert!(block.iter().any(|label| label == "name"), "{block:?}");
    assert!(in_substitution.iter().any(|label| label == "alt"));
    assert!(
        !in_substitution.iter().any(|label| label == "name"),
        "{in_substitution:?}"
    );
}

#[test]
fn test_option_items_leave_out_the_options_of_markdown() {
    // When
    let labels = labels(&option_context("include", "a.rst", None));

    // Then
    assert!(labels.iter().any(|label| label == "parser"));
    assert!(!labels.iter().any(|label| label == "heading-offset"));
}

#[test]
fn test_option_items_leave_out_an_option_already_written_by_any_spelling() {
    // Given
    let mut context = option_context("py:function", "f()", None);
    if let DirectiveContext::Option(option) = &mut context {
        option.written = vec!["noindex".to_string()];
    }

    // When
    let labels = labels(&context);

    // Then
    assert!(!labels.iter().any(|label| label == "no-index"));
    assert!(labels.iter().any(|label| label == "async"));
}

#[test]
fn test_option_items_resolve_a_bare_object_name_against_the_default_domain() {
    // When — `function` is `py:function` under the `py` default domain
    let labels = labels(&option_context("function", "f()", None));

    // Then
    assert!(labels.iter().any(|label| label == "async"));
}

#[test]
fn test_option_item_writes_the_colon_and_a_value_s_space() {
    // When
    let items = items(&option_context("toctree", "", None), TextFormat::Plain);

    // Then
    assert_eq!(new_text(named(&items, "maxdepth")), "maxdepth: ");
    assert_eq!(new_text(named(&items, "hidden")), "hidden:");
}

#[test]
fn test_option_items_reopen_completion_where_a_value_completes() {
    // Given
    let style = ItemStyle {
        format: TextFormat::Plain,
        reopens: true,
    };

    // When
    let items = items_styled(&option_context("req", "", None), style);

    // Then — a choice and a relation reopen; free text has nothing to offer
    let command_of = |label: &str| {
        named(&items, label)
            .command
            .as_ref()
            .map(|command| command.command.as_str())
    };
    assert_eq!(command_of("status"), Some(REOPEN_COMPLETION));
    assert_eq!(command_of("links"), Some(REOPEN_COMPLETION));
    assert_eq!(command_of("id"), None);
}

#[test]
fn test_option_items_reopen_nothing_once_the_closing_colon_is_written() {
    // Given
    let style = ItemStyle {
        format: TextFormat::Plain,
        reopens: true,
    };
    let DirectiveContext::Option(mut option) = option_context("req", "", None) else {
        unreachable!("an option context");
    };
    option.closed = true;

    // When
    let items = items_styled(&DirectiveContext::Option(option), style);

    // Then — the cursor ends before the colon, where no value completes
    assert!(items.iter().all(|item| item.command.is_none()));
}

#[test]
fn test_completes_values_holds_for_choices_and_relations() {
    // When / Then
    assert!(completes_values(OptionValue::Declared(&[])));
    assert!(completes_values(OptionValue::EntityIds(RelationTargets {
        to: None,
        multiple: false
    })));
    assert!(!completes_values(OptionValue::Text));
    assert!(!completes_values(OptionValue::Flag));
}

#[test]
fn test_option_item_marks_an_unsupported_option_and_ranks_it_last() {
    // When
    let items = items(
        &option_context("py:function", "f()", None),
        TextFormat::Plain,
    );

    // Then
    let canonical = named(&items, "canonical");
    assert_eq!(canonical.tags, Some(vec![CompletionItemTag::DEPRECATED]));
    assert!(canonical.sort_text.as_deref().unwrap().starts_with('2'));
    let supported = named(&items, "async");
    assert_eq!(supported.tags, None);
    assert!(supported.sort_text.as_deref().unwrap().starts_with('0'));
}

#[test]
fn test_option_item_filters_by_every_spelling() {
    // When
    let items = items(
        &option_context("py:function", "f()", None),
        TextFormat::Plain,
    );

    // Then
    assert_eq!(
        named(&items, "no-index").filter_text.as_deref(),
        Some("no-index noindex")
    );
    assert_eq!(named(&items, "async").filter_text, None);
}

#[test]
fn test_option_items_of_an_entity_type_are_its_id_attributes_and_relations() {
    // When
    let labels = labels(&option_context("req", "A title", None));

    // Then
    assert_eq!(labels, ["id", "status", "tags", "links"]);
}

#[test]
fn test_option_items_of_an_update_are_the_matched_type_s_fields() {
    // When
    let labels = labels(&option_context("entity-update", "REQ_1", None));

    // Then — `:strict:`, then `req`'s fields, never its id
    assert_eq!(labels, ["strict", "status", "tags", "links"]);
}

#[test]
fn test_option_items_of_an_unresolved_update_are_every_type_s_fields() {
    // When
    let items = items(
        &option_context("needextend", "NOPE", None),
        TextFormat::Plain,
    );

    // Then — `status`, which both types declare, ranks above the rest
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["strict", "status", "tags", "links"]);
    assert!(
        named(&items, "status")
            .sort_text
            .as_deref()
            .unwrap()
            .starts_with('0')
    );
    assert!(
        named(&items, "tags")
            .sort_text
            .as_deref()
            .unwrap()
            .starts_with('1')
    );
}

#[test]
fn test_option_items_after_a_mode_sign_are_an_update_s_list_fields_and_relations() {
    // When / Then
    assert_eq!(
        labels(&option_context("entity-update", "REQ_1", Some('+'))),
        ["tags", "links"]
    );
    assert!(labels(&option_context("toctree", "", Some('+'))).is_empty());
}

#[test]
fn test_takes_mode_sign_holds_for_lists_and_every_relation() {
    // Given
    let one = RelationTargets {
        to: None,
        multiple: false,
    };

    // When / Then
    assert!(takes_mode_sign(OptionValue::TextList));
    assert!(takes_mode_sign(OptionValue::EntityIds(one)));
    assert!(!takes_mode_sign(OptionValue::Text));
    assert!(!takes_mode_sign(OptionValue::Declared(&[])));
}

#[test]
fn test_option_items_of_an_unknown_directive_are_none() {
    // When / Then
    assert!(labels(&option_context("frobnicate", "", None)).is_empty());
}

#[test]
fn test_option_items_of_sourcecode_are_those_of_code_block() {
    // When
    let alias = labels(&option_context("sourcecode", "python", None));
    let sphinx = labels(&option_context("code-block", "python", None));

    // Then
    assert!(alias.iter().any(|label| label == "linenos"), "{alias:?}");
    assert_eq!(alias, sphinx);
}
