//! Whether a line opens a block by its marker alone, the way docutils decides
//! before it ever considers the line plain text — and so whether it can be a
//! section title or a definition-list term, which only text can.

use crate::headings::{column_zero_adornment, is_long_adornment};

use super::bullet_list::detect_bullet_item;
use super::doctest_block::opens_doctest_block;
use super::enumerated_list::detect_enumerator;
use super::line_block::match_line_block_marker;
use super::option_list::detect_option_marker;
use super::simple_table::is_simple_table_top;
use super::table::is_grid_table_top;

/// Whether `line` opens a construct that docutils tries before `text` in
/// `Body.initial_transitions`, and that stands on one line with a column-0
/// line directly below it: a bullet item, an option-list item with its
/// description on the same line, a line-block line, a doctest block, a grid
/// table, whose second line may hold only `|` characters, or a simple table,
/// whose second line may be a run of `-`.
///
/// Only `text` looks for a section underline, so such a line is never a
/// section title: `- Title` over `=======` is a one-item bullet list followed
/// by a transition. Enumerated items are deliberately left out: docutils
/// refuses `1. Title` as an item when an unindented line follows it, and
/// reads it as text after all, so it stays a title.
pub(crate) fn opens_marked_block(line: &str) -> bool {
    detect_bullet_item(line).is_some()
        || detect_option_marker(line).is_some_and(|(_, _, description)| description.is_some())
        || match_line_block_marker(line).is_some()
        || opens_doctest_block(line)
        || is_grid_table_top(line)
        || is_simple_table_top(line)
}

/// Whether `line`, above a line indented further, opens a block docutils
/// never reads as text — so it is no definition-list term, not even once the
/// construct it opens has been refused: a malformed target or table, or an
/// adornment that overlines no title.
///
/// A field marker belongs here too, but is left out while field lists are not
/// supported: `try_parse_definition_list` shows one as a list of its own.
pub(super) fn is_never_a_term(line: &str) -> bool {
    opens_marked_block(line)
        || detect_option_marker(line).is_some()
        || opens_explicit_markup(line)
        || is_long_adornment(line)
}

/// Whether `line` matches any marker docutils tries before `text`, which ends
/// a definition list: its `DefinitionList` state goes on at `text` only.
///
/// Wider than [`is_never_a_term`] by the markers docutils may yet read as
/// text once the list has ended, such as `...` or the ill-formed numeral
/// `iiii.`. Such a line starts a definition list of its own.
pub(super) fn ends_definition_list(line: &str) -> bool {
    is_never_a_term(line)
        || detect_enumerator(line, None).is_some()
        || column_zero_adornment(line).is_some()
}

/// Whether `line` opens explicit markup (`.. `) or an anonymous target
/// (`__ `): the marker, then a space or nothing.
pub(super) fn opens_explicit_markup(line: &str) -> bool {
    ["..", "__"].iter().any(|marker| {
        line.strip_prefix(marker)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_opens_marked_block_accepts_a_bullet_item() {
        // Given / When / Then — every bullet character, and a bare bullet
        assert!(opens_marked_block("- Title"));
        assert!(opens_marked_block("* Title"));
        assert!(opens_marked_block("+ Title"));
        assert!(opens_marked_block("• Title"));
        assert!(opens_marked_block("-"));
    }

    #[test]
    fn test_opens_marked_block_accepts_an_option_with_a_same_line_description() {
        // Given / When / Then
        assert!(opens_marked_block("-a  Description"));
        assert!(opens_marked_block("--long=value  Description"));
    }

    #[test]
    fn test_opens_marked_block_rejects_an_option_without_a_same_line_description() {
        // Given — the description would have to follow, indented, on the next
        // line, so over a column-0 line this is no item at all
        // When / Then
        assert!(!opens_marked_block("--long"));
    }

    #[test]
    fn test_opens_marked_block_accepts_a_line_block_line() {
        // Given / When / Then
        assert!(opens_marked_block("| a"));
        assert!(opens_marked_block("|"));
    }

    #[test]
    fn test_opens_marked_block_accepts_a_doctest_prompt() {
        // Given / When / Then
        assert!(opens_marked_block(">>> x = 1"));
    }

    #[test]
    fn test_opens_marked_block_accepts_a_table_top() {
        // Given / When / Then
        assert!(opens_marked_block("+---+---+"));
        assert!(opens_marked_block("===  ==="));
    }

    #[test]
    fn test_opens_marked_block_rejects_text_and_unmarked_lookalikes() {
        // Given — plain text, a bullet character with no space after it, a bar
        // followed by text, and an enumerator docutils reads as text here
        // When / Then
        assert!(!opens_marked_block("Title"));
        assert!(!opens_marked_block("-Title"));
        assert!(!opens_marked_block("|a"));
        assert!(!opens_marked_block("1. Title"));
        assert!(!opens_marked_block(">>>x"));
    }

    #[test]
    fn test_opens_explicit_markup_needs_the_marker_and_a_blank() {
        // Given / When / Then
        for line in ["..", ".. note::", "..  x", "__", "__ https://example.org"] {
            assert!(opens_explicit_markup(line), "for {line:?}");
        }
        for line in ["...", "... x", "..x", "__init__", "___", "x .. y"] {
            assert!(!opens_explicit_markup(line), "for {line:?}");
        }
    }

    #[test]
    fn test_is_never_a_term_accepts_every_marker_docutils_does_not_take_back() {
        // Given / When / Then
        for line in [
            "- x",
            "-a  x",
            "--long",
            ">>> x",
            "| x",
            "+---+---+",
            "===  ===",
            ".. x",
            "__ x",
            "====",
        ] {
            assert!(is_never_a_term(line), "for {line:?}");
            assert!(ends_definition_list(line), "for {line:?}");
        }
    }

    #[test]
    fn test_ends_definition_list_adds_the_markers_that_may_turn_out_text() {
        // Given / When / Then
        for line in ["1. x", "(a) x", "#.", "iiii. x", "...", "::"] {
            assert!(!is_never_a_term(line), "for {line:?}");
            assert!(ends_definition_list(line), "for {line:?}");
        }
    }

    #[test]
    fn test_ends_definition_list_rejects_text() {
        // Given / When / Then
        for line in [
            "Term",
            "Term::",
            "-Wall x",
            "1.5",
            ":func:`f`",
            "=== x",
            "|x|",
            "+--",
        ] {
            assert!(!ends_definition_list(line), "for {line:?}");
        }
    }
}
