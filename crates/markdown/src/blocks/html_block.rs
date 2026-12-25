//! Blocks of raw HTML.

use std::sync::LazyLock;

use regex::Regex;

use super::state::State;
use crate::tree::BlockKind;

/// What makes a line start a block of HTML, and what ends the block.
struct HtmlSequence {
    /// Matches the content of the first line.
    open: Regex,
    /// Matches the content of the last line. `None` if a blank line ends the
    /// block.
    close: Option<Regex>,
    /// Whether such a block ends a paragraph.
    ends_paragraph: bool,
}

/// The tags that start a block wherever they stand (markdown-it's
/// `block_names`).
const BLOCK_NAMES: &str = "\
address|article|aside|base|basefont|blockquote|body|caption|\
center|col|colgroup|dd|details|dialog|dir|div|dl|dt|\
fieldset|figcaption|figure|footer|form|frame|frameset|h1|h2|\
h3|h4|h5|h6|head|header|hr|html|iframe|legend|li|link|\
main|menu|menuitem|nav|noframes|ol|optgroup|option|p|param|\
search|section|summary|table|tbody|td|tfoot|th|thead|title|\
tr|track|ul";

/// An opening or closing tag (markdown-it's `html_re.py`).
const TAG: &str = r#"<[A-Za-z][A-Za-z0-9-]*(?:[ \t\n\r]+[a-zA-Z_:][a-zA-Z0-9:._-]*(?:[ \t\n\r]*=[ \t\n\r]*(?:[^"'=<>`\x00-\x20]+|'[^']*'|"[^"]*"))?)*[ \t\n\r]*/?>|</[A-Za-z][A-Za-z0-9-]*[ \t\n\r]*>"#;

/// Whitespace as Python's `\s` has it.
const SPACE: &str = r"[\s\x1c-\x1f]";

/// The seven kinds of HTML blocks, in the specification's order.
static SEQUENCES: LazyLock<[HtmlSequence; 7]> = LazyLock::new(|| {
    let sequence = |open: &str, close: Option<&str>, ends_paragraph| HtmlSequence {
        open: compile(open),
        close: close.map(compile),
        ends_paragraph,
    };
    [
        sequence(
            &format!("^<(?i-u:script|pre|style|textarea)(?:{SPACE}|>|$)"),
            Some("</(?i-u:script|pre|style|textarea)>"),
            true,
        ),
        sequence("^<!--", Some("-->"), true),
        sequence(r"^<\?", Some(r"\?>"), true),
        sequence("^<![A-Za-z]", Some(">"), true),
        sequence(r"^<!\[CDATA\[", Some(r"\]\]>"), true),
        sequence(
            &format!("^</?(?i-u:{BLOCK_NAMES})(?:{SPACE}|/?>|$)"),
            None,
            true,
        ),
        sequence(&format!("^(?:{TAG}){SPACE}*$"), None, false),
    ]
});

/// The regular expression `pattern`, one of the constants above.
fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern is valid")
}

/// Whether a block of HTML starts on `line` that ends a paragraph above it.
pub(super) fn ends_paragraph(state: &State, line: usize) -> bool {
    sequence_on(state, line).is_some_and(|sequence| sequence.ends_paragraph)
}

/// Reads the block of HTML at line `start`.
pub(super) fn read<'a>(state: &mut State<'a>, start: usize, end: usize) -> Option<BlockKind<'a>> {
    let sequence = sequence_on(state, start)?;
    state.line = match &sequence.close {
        Some(close) => closing_line(state, start, end, close),
        None => (start + 1..end)
            .find(|&line| state.is_blank(line) || state.is_outdented(line))
            .unwrap_or(end),
    };
    Some(BlockKind::Html(state.text(start, state.line)))
}

/// The line after the one that `close` matches, or else the first line outside
/// the block around the HTML. Blank lines are content.
fn closing_line(state: &State, start: usize, end: usize, close: &Regex) -> usize {
    for line in start..end {
        if !state.is_blank(line) && state.is_outdented(line) {
            return line;
        }
        if close.is_match(state.content(line)) {
            return line + 1;
        }
    }
    end
}

/// The kind of HTML block that starts on `line`.
fn sequence_on(state: &State, line: usize) -> Option<&'static HtmlSequence> {
    if state.first_byte(line) != Some(b'<') || state.is_code(line) {
        return None;
    }
    let content = state.content(line);
    SEQUENCES
        .iter()
        .find(|sequence| sequence.open.is_match(content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::test_support::{outline, state};

    /// The number, from 1, of the kind of HTML block `line` starts.
    fn kind(line: &str) -> Option<usize> {
        SEQUENCES
            .iter()
            .position(|sequence| sequence.open.is_match(line))
            .map(|index| index + 1)
    }

    #[test]
    fn test_sequences_know_the_seven_kinds() {
        // Given
        let lines = [
            ("<PRE>", Some(1)),
            ("<script", Some(1)),
            ("<prefix>", Some(7)),
            ("<!-- a", Some(2)),
            ("<?php", Some(3)),
            ("<!DOCTYPE html>", Some(4)),
            ("<![CDATA[", Some(5)),
            ("</Div", Some(6)),
            ("<hr/>", Some(6)),
            ("<div\u{1c}", Some(6)),
            (r#"<a b='1' c="2" d=3 e/>  "#, Some(7)),
            ("</a >", Some(7)),
            ("<a> b", None),
            ("<a b=>", None),
            ("<1>", None),
        ];

        for (line, expected) in lines {
            // When
            let found = kind(line);

            // Then
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn test_ends_paragraph_leaves_out_ordinary_tags() {
        // Given
        let state = state("<div>\n<a>\n    <div>\ntext");

        // When
        let ends = [0, 1, 2, 3].map(|line| ends_paragraph(&state, line));

        // Then
        assert_eq!(ends, [true, false, false, false]);
    }

    #[test]
    fn test_read_ends_at_a_blank_line() {
        // Given
        let text = "<div>\n*a*\n\nb";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(outline, ["html 0-2 \"<div>\\n*a*\"", "paragraph 3-4 \"b\""]);
    }

    #[test]
    fn test_read_takes_blank_lines_until_the_closing_sequence() {
        // Given
        let text = "<!-- a\n\n  b --> c\nd\n\n<!-- e --> f\ng";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "html 0-3 \"<!-- a\\n\\n  b --> c\"",
                "paragraph 3-4 \"d\"",
                "html 5-6 \"<!-- e --> f\"",
                "paragraph 6-7 \"g\"",
            ]
        );
    }

    #[test]
    fn test_closing_line_stops_outside_the_list_item() {
        // Given
        let text = "- <!-- a\n\n  b\nc";

        // When
        let outline = outline(text);

        // Then
        assert_eq!(
            outline,
            [
                "list - tight 0-3",
                " item 0-3",
                "  html 0-3 \"<!-- a\\n\\nb\"",
                "paragraph 3-4 \"c\"",
            ]
        );
    }

    #[test]
    fn test_sequence_on_a_line_of_code_is_none() {
        // Given
        let state = state("    <div>\n<div>");

        // When / Then
        assert!(sequence_on(&state, 0).is_none());
        assert!(sequence_on(&state, 1).is_some());
    }

    #[test]
    fn test_compile_gives_the_expression_of_a_pattern() {
        // Given / When
        let pattern = compile("^a$");

        // Then
        assert!(pattern.is_match("a"));
    }
}
