//! Whether a line opens a block by its marker alone, the way docutils decides
//! before it ever considers the line plain text.

use super::bullet_list::detect_bullet_item;
use super::doctest_block::opens_doctest_block;
use super::line_block::match_line_block_marker;
use super::option_list::detect_option_marker;

/// Whether `line` opens a construct that docutils tries before `text` in
/// `Body.initial_transitions`, and that stands on one line with a column-0
/// line directly below it: a bullet item, an option-list item with its
/// description on the same line, a line-block line, or a doctest block.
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
}
