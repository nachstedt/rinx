//! Reading which directive name, option or value the cursor is on from
//! the lines around it.

use super::*;

/// The context at the `|` in the last line of `marked`, which is removed
/// first.
fn at_marker(marked: &str) -> Option<DirectiveContext> {
    let lines: Vec<&str> = marked.lines().collect();
    let last = lines.len() - 1;
    let cursor = lines[last]
        .chars()
        .position(|c| c == '|')
        .expect("a marker");
    let unmarked = lines[last].replacen('|', "", 1);
    let mut lines: Vec<&str> = lines[..last].to_vec();
    lines.push(&unmarked);
    directive_at(&lines, last, cursor)
}

/// The name context `typed` over `replace`.
fn name(typed: &str, replace: Range<usize>, closed: bool) -> DirectiveContext {
    DirectiveContext::Name(NameContext {
        typed: typed.to_string(),
        replace,
        needs_space: false,
        closed,
    })
}

fn written(name: &str, argument: &str) -> WrittenDirective {
    WrittenDirective {
        name: name.to_string(),
        argument: argument.to_string(),
        in_substitution: false,
    }
}

#[test]
fn test_directive_at_completes_a_name_after_the_dots_and_space() {
    // When / Then
    assert_eq!(at_marker(".. |"), Some(name("", 3..3, false)));
    assert_eq!(at_marker("   .. no|"), Some(name("no", 6..8, false)));
}

#[test]
fn test_directive_at_replaces_the_whole_name_up_to_its_colons() {
    // When / Then
    assert_eq!(at_marker(".. no|te:: Title"), Some(name("no", 3..7, true)));
    assert_eq!(at_marker(".. py:fu|"), Some(name("py:fu", 3..8, false)));
}

#[test]
fn test_directive_at_completes_right_after_the_dots_with_a_space_to_come() {
    // When / Then
    assert_eq!(
        at_marker("  ..|"),
        Some(DirectiveContext::Name(NameContext {
            typed: String::new(),
            replace: 4..4,
            needs_space: true,
            closed: false,
        }))
    );
}

#[test]
fn test_directive_at_completes_no_target_substitution_citation_or_argument() {
    // When / Then
    assert_eq!(at_marker(".. _lab|"), None);
    assert_eq!(directive_at(&[".. |sub|"], 0, 8), None);
    assert_eq!(at_marker(".. [1|"), None);
    assert_eq!(at_marker(".. note:: ti|"), None);
    assert_eq!(at_marker("Some text .. no|"), None);
    assert_eq!(at_marker("...|"), None);
}

#[test]
fn test_directive_at_completes_an_option_name_below_the_marker() {
    // When
    let context = at_marker(".. toctree::\n   :maxdepth: 2\n   :ca|");

    // Then
    assert_eq!(
        context,
        Some(DirectiveContext::Option(OptionContext {
            directive: written("toctree", ""),
            mode: None,
            typed: "ca".to_string(),
            replace: 4..6,
            closed: false,
            written: vec!["maxdepth".to_string()],
        }))
    );
}

#[test]
fn test_directive_at_reads_the_options_below_the_line_and_the_closing_colon() {
    // When
    let lines = [".. image:: a.png", "   :wi:", "   :alt: A"];
    let context = directive_at(&lines, 1, 6);

    // Then
    let Some(DirectiveContext::Option(option)) = context else {
        panic!("an option context, not {context:?}");
    };
    assert_eq!(option.directive, written("image", "a.png"));
    assert_eq!(option.replace, 4..6);
    assert!(option.closed);
    assert_eq!(option.written, ["alt"]);
}

#[test]
fn test_directive_at_reads_an_update_s_mode_sign_and_strips_it_from_written_names() {
    // When
    let context = at_marker(".. entity-update:: REQ_1\n   :-links: X\n   :+ta|");

    // Then
    let Some(DirectiveContext::Option(option)) = context else {
        panic!("an option context, not {context:?}");
    };
    assert_eq!(option.mode, Some('+'));
    assert_eq!(option.typed, "ta");
    assert_eq!(option.replace, 5..7);
    assert_eq!(option.written, ["links"]);
}

#[test]
fn test_directive_at_finds_the_marker_of_a_nested_directive() {
    // When
    let context = at_marker(".. note::\n\n   .. code-block:: python\n      :line|");

    // Then
    let Some(DirectiveContext::Option(option)) = context else {
        panic!("an option context, not {context:?}");
    };
    assert_eq!(option.directive, written("code-block", "python"));
}

#[test]
fn test_directive_at_reads_a_substitution_definition_s_inner_directive() {
    // When
    let context = at_marker(".. |logo| image:: logo.png\n   :wid|");

    // Then
    let Some(DirectiveContext::Option(option)) = context else {
        panic!("an option context, not {context:?}");
    };
    assert_eq!(
        option.directive,
        WrittenDirective {
            in_substitution: true,
            ..written("image", "logo.png")
        }
    );
}

#[test]
fn test_directive_at_completes_no_option_in_the_content() {
    // When / Then — the blank line ends the option block
    assert_eq!(at_marker(".. note::\n\n   :ref|"), None);
    // and a field list is no directive's
    assert_eq!(at_marker("Text\n   :fie|"), None);
    assert_eq!(at_marker(":fie|"), None);
}

#[test]
fn test_directive_at_completes_an_option_value_after_its_name() {
    // When
    let context = at_marker(".. figure:: a.png\n   :align: ce|nter");

    // Then
    assert_eq!(
        context,
        Some(DirectiveContext::Value(ValueContext {
            directive: written("figure", "a.png"),
            option: "align".to_string(),
            value: "center".to_string(),
            value_start: 11,
            cursor: 2,
            id: None,
        }))
    );
}

#[test]
fn test_directive_at_reads_the_id_another_line_of_the_block_writes() {
    // When
    let context = at_marker(".. req:: Brakes\n   :id: R_1\n   :links: S|");

    // Then
    let Some(DirectiveContext::Value(value)) = context else {
        panic!("a value context, not {context:?}");
    };
    assert_eq!(value.id.as_deref(), Some("R_1"));
}

#[test]
fn test_directive_at_completes_an_empty_value_and_strips_the_mode_sign() {
    // When
    let context = at_marker(".. entity-update:: X\n   :+tags: |");

    // Then
    let Some(DirectiveContext::Value(value)) = context else {
        panic!("a value context, not {context:?}");
    };
    assert_eq!(value.option, "tags");
    assert_eq!(value.value, "");
    assert_eq!(value.value_start, 11);
    assert_eq!(value.cursor, 0);
}

#[test]
fn test_directive_at_completes_nothing_in_the_indentation_or_an_unclosed_name() {
    // When / Then
    assert_eq!(at_marker(".. note::\n | :class: x"), None);
    assert_eq!(at_marker(".. note::\n   :class x|"), None);
}

#[test]
fn test_directive_at_completes_no_value_before_the_space_after_the_marker() {
    // When / Then
    assert_eq!(at_marker(".. figure:: a.png\n   :align:|"), None);
}

#[test]
fn test_marker_reads_the_name_and_argument() {
    // When / Then
    assert_eq!(
        marker("  .. py:function:: f(x)"),
        Some(written("py:function", "f(x)"))
    );
    assert_eq!(
        marker(".. |a| replace:: b"),
        Some(WrittenDirective {
            in_substitution: true,
            ..written("replace", "b")
        })
    );
    assert_eq!(marker(".. _label:"), None);
    assert_eq!(marker("Text"), None);
}

#[test]
fn test_option_name_reads_a_field_marker_at_the_indent() {
    // When / Then
    assert_eq!(option_name("   :alt: A", 3), Some("alt".to_string()));
    assert_eq!(option_name("   :+tags: a", 3), Some("+tags".to_string()));
    assert_eq!(option_name("      continued", 3), None);
    assert_eq!(option_name("   :not a field", 3), None);
}

#[test]
fn test_is_blank_is_a_space_or_a_tab() {
    // When / Then
    assert!(is_blank(' '));
    assert!(is_blank('\t'));
    assert!(!is_blank('a'));
}

#[test]
fn test_directive_at_completes_a_name_after_the_dots_and_a_tab() {
    // When / Then
    assert_eq!(at_marker("..\tno|"), Some(name("no", 3..5, false)));
}

#[test]
fn test_directive_at_reads_an_option_block_indented_by_tabs_and_spaces() {
    // When — a tab and eight spaces indent alike
    let context = at_marker("..\ttoctree::\n        :maxdepth: 2\n\t:ca|");

    // Then
    let Some(DirectiveContext::Option(option)) = context else {
        panic!("an option context, not {context:?}");
    };
    assert_eq!(option.directive, written("toctree", ""));
    assert_eq!(option.replace, 2..4);
    assert_eq!(option.written, ["maxdepth"]);
}

#[test]
fn test_directive_at_finds_the_marker_a_tab_reaches_past() {
    // When — one tab reaches further than the marker's three spaces
    let context = at_marker("   .. toctree::\n\t:ca|");

    // Then
    assert!(matches!(context, Some(DirectiveContext::Option(_))));
}

#[test]
fn test_on_option_marker_counts_characters_behind_a_tab() {
    // Given
    let lines = [".. image:: a.png", "\t:alt: A"];

    // When / Then
    assert!(on_option_marker(&lines, 1, 6));
    assert!(!on_option_marker(&lines, 1, 7));
}

#[test]
fn test_closes_at_finds_the_double_colon() {
    // Given
    let chars: Vec<char> = "a::b".chars().collect();

    // When / Then
    assert!(closes_at(&chars, 1));
    assert!(!closes_at(&chars, 2));
}

#[test]
fn test_on_option_marker_holds_up_to_an_option_s_closing_colon() {
    // Given
    let lines = [".. image:: a.png", "   :align: center", "   :+tags:"];

    // When / Then
    assert!(on_option_marker(&lines, 1, 5));
    assert!(on_option_marker(&lines, 1, 10));
    assert!(!on_option_marker(&lines, 1, 11));
    assert!(on_option_marker(&lines, 2, 10));
    assert!(!on_option_marker(&lines, 1, 3));
}

#[test]
fn test_on_option_marker_needs_a_directive_s_option_block() {
    // Given — a field list in prose, and an option line past a blank one
    let lines = [":Author: me", "", ".. note::", "", "   :align:"];

    // When / Then
    assert!(!on_option_marker(&lines, 0, 8));
    assert!(!on_option_marker(&lines, 4, 10));
    assert!(!on_option_marker(&lines, 9, 0));
}

#[test]
fn test_identity_marker_line_is_the_marker_or_the_id_line_below_it() {
    // Given
    let lines = [
        ".. req:: Brakes",
        "   :status: open",
        "   :id: R_1",
        "",
        "Text.",
    ];

    // When / Then
    assert_eq!(identity_marker_line(&lines, 0), Some(0));
    assert_eq!(identity_marker_line(&lines, 2), Some(0));
    assert_eq!(identity_marker_line(&lines, 1), None);
    assert_eq!(identity_marker_line(&lines, 4), None);
    assert_eq!(identity_marker_line(&lines, 9), None);
}

#[test]
fn test_identity_marker_line_needs_the_id_line_in_the_option_block() {
    // Given — a blank line ends the block
    let lines = [".. req:: Brakes", "", "   :id: R_1"];

    // When / Then
    assert_eq!(identity_marker_line(&lines, 2), None);
}

proptest::proptest! {
    #[test]
    fn test_directive_at_answers_any_text_at_any_cursor_without_panicking(
        lines in proptest::collection::vec("[ .:|_a-z+,-]{0,12}", 1..5),
        line in 0usize..6,
        cursor in 0usize..16,
    ) {
        // Given
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

        // When / Then — a cursor past the line or the text is no context
        let context = directive_at(&lines, line, cursor);
        proptest::prop_assert!(line < lines.len() || context.is_none());
    }
}

#[test]
fn test_directive_at_completes_an_argument_that_names_a_file() {
    // Given
    let argument = |typed: &str, replace| {
        Some(DirectiveContext::Argument(ArgumentContext {
            typed: typed.to_string(),
            replace,
        }))
    };

    // When / Then
    assert_eq!(at_marker(".. image:: im|g.png"), argument("im", 11..18));
    assert_eq!(at_marker(".. include:: |"), argument("", 13..13));
    assert_eq!(at_marker(".. uml:: a|.puml"), argument("a", 9..15));
    assert_eq!(at_marker(".. plantuml:: a|"), argument("a", 14..15));
    assert_eq!(at_marker(".. needuml:: a|"), None);
    assert_eq!(at_marker(".. image::|"), None);
    assert_eq!(at_marker(".. image:: a b|"), None);
    assert_eq!(at_marker(".. note:: a|"), None);
}
