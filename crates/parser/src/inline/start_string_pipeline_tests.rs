//! End-to-end `parse()` pipeline tests for where a role or a phrase reference
//! may start: like every inline markup, only at the start of the text or after
//! whitespace, an opener or a delimiter — docutils' `start_string_prefix`.
//!
//! What only the whole pipeline can show lives here: a role glued to the word
//! before it is no role, and its backquoted text, now preceded by a colon, is
//! read as the default role, exactly as docutils reads it.

use super::test_support::{paragraph, text, title};
use rinx_ast::InlineNode;

#[test]
fn test_parse_reads_a_role_glued_to_a_word_as_text_and_the_default_role() {
    // Given — a built-in role, a qualified one, an external one, an
    // unsupported one and an unknown one, each written right after a word
    for (input, prefix) in [
        ("Word:func:`spam` here.", "Word:func:"),
        ("x:py:func:`spam` here.", "x:py:func:"),
        ("word:external:ref:`spam` here.", "word:external:ref:"),
        ("Word:kbd:`spam` here.", "Word:kbd:"),
        ("Word:unknownrole:`spam` here.", "Word:unknownrole:"),
        ("a:cpp:func:`spam` here.", "a:cpp:func:"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(
            inlines,
            vec![text(prefix), title("spam"), text(" here.")],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_a_role_after_any_word_character_as_no_role() {
    // Given — an underscore, a digit, and non-ASCII letters before the role
    for prefix in ["_", "1", "\u{e9}", "\u{6587}"] {
        let input = format!("{prefix}:func:`spam`");

        // When
        let inlines = paragraph(&input);

        // Then
        assert_eq!(
            inlines,
            vec![text(&format!("{prefix}:func:")), title("spam")],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_an_escaped_role_as_text_and_the_default_role() {
    // Given — the escape keeps the role's colon from opening markup
    let input = r"A \:func:`spam` b.";

    // When
    let inlines = paragraph(input);

    // Then
    assert_eq!(inlines, vec![text("A :func:"), title("spam"), text(" b.")]);
}

#[test]
fn test_parse_reads_a_role_after_an_opener_or_a_delimiter() {
    // Given
    for (input, before) in [
        ("a-:func:`spam`", "a-"),
        ("(:func:`spam`", "("),
        ("/:func:`spam`", "/"),
        ("a::func:`spam`", "a:"),
        ("\u{ab}:func:`spam`", "\u{ab}"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(inlines.first(), Some(&text(before)), "{input}");
        assert!(
            matches!(
                inlines.get(1),
                Some(InlineNode::DomainObjectReference { name, .. }) if name == "spam"
            ),
            "{input}: {inlines:?}"
        );
    }
}

#[test]
fn test_parse_reads_a_phrase_reference_glued_to_a_word_as_text() {
    // Given — named and anonymous
    for input in ["word`text`_ here.", "word`text`__ here."] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(inlines, vec![text(input)], "{input}");
    }
}

#[test]
fn test_parse_reads_a_role_of_an_unknown_domain_whole_in_either_place() {
    // Given — the role before the text and after it
    for (input, written) in [
        ("See :cpp:func:`spam`.", ":cpp:func:`spam`"),
        ("See `spam`:cpp:func:.", "`spam`:cpp:func:"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then — one role, refused and shown as written, never `:cpp` and
        // a Python reference
        assert_eq!(
            inlines,
            vec![text("See "), text(written), text(".")],
            "{input}"
        );
    }
}
