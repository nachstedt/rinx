//! The fences around the cursor, read off the document's latest parse.

use std::ops::RangeInclusive;

use lsp_types::{Position as LspPosition, Range, TextEdit};
use rinx_ast::{BlockKind, SyntaxTable, TokenKind};

use crate::completion::directive_items::EVAL_RST;

/// A directive's fence as it is written, lines and columns counting from 0.
struct WrittenFence {
    lines: RangeInclusive<usize>,
    /// Where its first character stands on the opening line.
    column: usize,
    character: char,
    length: usize,
    /// Where the closing fence starts on the last line, if there is one.
    closing: Option<usize>,
    /// The name behind it, braces aside.
    name: String,
}

/// The fence of each directive in `syntax`, that of `lines`.
fn fences<'t>(
    lines: &'t [&'t str],
    syntax: &'t SyntaxTable,
) -> impl Iterator<Item = WrittenFence> + 't {
    let blocks = syntax
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Directive && block.lines.file.is_none());
    blocks.filter_map(|block| {
        let line = block.lines.start.line;
        let mut tokens = syntax.tokens.iter();
        let token = tokens.find(|token| {
            token.kind == TokenKind::Directive
                && token.span.file.is_none()
                && token.span.start.line == line
        })?;
        let first = line.checked_sub(1)? as usize;
        let last = (block.lines.end.line.checked_sub(1)? as usize).max(first);
        let opening: Vec<char> = lines.get(first)?.chars().collect();
        let from = token.span.start.column.checked_sub(1)? as usize;
        let to = token.span.end.column.checked_sub(1)? as usize;
        let name: String = opening.get(from..to)?.iter().collect();
        let (column, character, length) = fence_before(&opening, from)?;
        let closing = (last > first)
            .then(|| closing_fence(lines.get(last)?, character, length))
            .flatten();
        Some(WrittenFence {
            lines: first..=last,
            column,
            character,
            length,
            closing,
            name: name.trim_matches(['{', '}']).to_string(),
        })
    })
}

/// The run of at least three equal characters that ends at `end` of `chars`,
/// blanks aside: where it starts, its character and its length.
pub(super) fn fence_before(chars: &[char], end: usize) -> Option<(usize, char, usize)> {
    let last = chars[..end].iter().rposition(|c| !c.is_whitespace())?;
    let character = chars[last];
    if !matches!(character, '`' | '~' | ':') {
        return None;
    }
    let start = chars[..last]
        .iter()
        .rposition(|&c| c != character)
        .map_or(0, |at| at + 1);
    let length = last + 1 - start;
    (length >= 3).then_some((start, character, length))
}

/// Where the fence starts that `line` closes one of `length` times `character`
/// with, if it does.
fn closing_fence(line: &str, character: char, length: usize) -> Option<usize> {
    let line = line.trim_end();
    let run = line.chars().rev().take_while(|&c| c == character).count();
    let start = line.chars().count() - run;
    let mut before = line.chars().take(start);
    (run >= length && before.all(|c| c.is_whitespace() || c == '>')).then_some(start)
}

/// Whether the fence that opens on line `line` of `lines`, of a directive or one
/// whose name is not finished, has a closing fence of its own.
///
/// One typed above a finished block of code ends where that does, and leaves it
/// without an end: that fence is the block's.
#[must_use]
pub fn is_fence_closed(lines: &[&str], syntax: &SyntaxTable, line: usize) -> bool {
    let opening = |line: usize| {
        let chars: Vec<char> = lines.get(line)?.chars().collect();
        let margin = |c: &&char| c.is_whitespace() || **c == '>';
        let start = chars.iter().take_while(margin).count();
        let run = chars[start..].iter().take_while(|&&c| c == chars[start]);
        let end = start + run.count();
        let (_, character, length) = fence_before(&chars, end)?;
        let is_named = chars[end..].iter().any(|c| !c.is_whitespace());
        Some((character, length, is_named))
    };
    let found = syntax.blocks.iter().find(|block| {
        matches!(block.kind, BlockKind::Directive | BlockKind::LiteralBlock)
            && block.lines.file.is_none()
            && block.lines.start.line as usize == line + 1
    });
    let Some(last) = found.map(|block| (block.lines.end.line as usize).saturating_sub(1)) else {
        return false;
    };
    let run = lines.get(line).and_then(|text| {
        let chars: Vec<char> = text.chars().collect();
        let brace = chars.iter().position(|&c| c == '{')?;
        fence_before(&chars, brace)
    });
    let Some((_, character, length)) = run.filter(|_| last > line) else {
        return false;
    };
    let is_of_another = |line: usize| {
        opening(line)
            .is_some_and(|(other, run, is_named)| other == character && run >= length && is_named)
    };
    lines
        .get(last)
        .is_some_and(|text| closing_fence(text, character, length).is_some())
        && !(line + 1..last).any(is_of_another)
}

/// The lines of `lines` as reStructuredText when line `line` stands in an
/// `{eval-rst}`: every character stays where it is, but what the lines have
/// before the fence, and all lines outside it, are blank.
#[must_use]
pub fn embedded_rst(lines: &[&str], syntax: &SyntaxTable, line: usize) -> Option<Vec<String>> {
    let fence = fences(lines, syntax).find(|fence| {
        let last = *fence.lines.end();
        let is_inside = *fence.lines.start() < line && line <= last;
        fence.name == EVAL_RST && is_inside && (fence.closing.is_none() || line < last)
    })?;
    let first = *fence.lines.start() + 1;
    let last = *fence.lines.end();
    let content = lines.iter().enumerate().map(|(at, text)| {
        if !(first..=last).contains(&at) || (fence.closing.is_some() && at == last) {
            return String::new();
        }
        let blanks = text.chars().take(fence.column).map(|_| ' ');
        blanks.chain(text.chars().skip(fence.column)).collect()
    });
    Some(content.collect())
}

/// The edits by which the directives around line `line` of `lines` can hold a
/// fence of `length` times `character`: one of the same character has to be
/// longer than all it holds.
#[must_use]
pub fn longer_fences_around(
    lines: &[&str],
    syntax: &SyntaxTable,
    line: usize,
    character: char,
    length: usize,
) -> Vec<TextEdit> {
    let mut around: Vec<WrittenFence> = fences(lines, syntax)
        .filter(|fence| {
            fence.character == character
                && *fence.lines.start() < line
                && line <= *fence.lines.end()
        })
        .collect();
    // The innermost first.
    around.sort_by_key(|fence| std::cmp::Reverse(*fence.lines.start()));
    let mut held = length;
    let mut edits = Vec::new();
    for fence in around {
        if fence.length <= held {
            let added = character.to_string().repeat(held + 1 - fence.length);
            let mut lengthen = |line: usize, column: usize| {
                // What is before a fence is as many UTF-16 units as characters.
                let number = |it: usize| u32::try_from(it).unwrap_or(u32::MAX);
                let at = LspPosition::new(number(line), number(column));
                edits.push(TextEdit::new(Range::new(at, at), added.clone()));
            };
            lengthen(*fence.lines.start(), fence.column);
            if let Some(closing) = fence.closing {
                lengthen(*fence.lines.end(), closing);
            }
        }
        held = fence.length.max(held + 1);
    }
    edits
}

#[cfg(test)]
mod tests {
    use rinx_parser::ParseCtx;

    use super::*;

    fn syntax(text: &str) -> SyntaxTable {
        rinx_parser::parse("a.md", text, &ParseCtx::default())
            .source_map
            .syntax
    }

    /// `text` once the fences around its line `line` can hold ```` ``` ````.
    fn lengthened(text: &str, line: usize) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut written: Vec<String> = lines.iter().map(ToString::to_string).collect();
        for edit in longer_fences_around(&lines, &syntax(text), line, '`', 3) {
            let at = edit.range.start;
            written[at.line as usize].insert_str(at.character as usize, &edit.new_text);
        }
        written.join("\n")
    }

    #[test]
    fn test_fences_around_a_new_one_become_longer_than_it() {
        // Given
        let cases = [
            ("```{note}\n\n```", "````{note}\n\n````"),
            ("> ```{note}\n>\n> ```", "> ````{note}\n>\n> ````"),
            (
                "````{note}\n```{tip}\nx\n```\n````",
                "`````{note}\n````{tip}\nx\n````\n`````",
            ),
            ("````{note}\nx\n````", "````{note}\nx\n````"),
            ("~~~{note}\nx\n~~~", "~~~{note}\nx\n~~~"),
            ("```{note}\nx", "````{note}\nx"),
        ];

        for (text, expected) in cases {
            // When
            let line = if text.contains("tip") { 2 } else { 1 };

            // Then
            assert_eq!(lengthened(text, line), expected);
        }
    }

    #[test]
    fn test_embedded_rst_keeps_every_column() {
        // Given
        let text = "# A\n\n> ```{eval-rst}\n> .. note::\n> ```\n";
        let lines: Vec<&str> = text.lines().collect();

        // When
        let inside = embedded_rst(&lines, &syntax(text), 3);

        // Then
        let expected = ["", "", "", "  .. note::", ""];
        assert_eq!(inside.as_deref(), Some(&expected.map(String::from)[..]));
        for outside in [0, 2, 4] {
            assert_eq!(embedded_rst(&lines, &syntax(text), outside), None);
        }
    }

    #[test]
    fn test_a_fence_is_closed_by_its_last_line() {
        // Given
        let closed = |text: &str| {
            let lines: Vec<&str> = text.lines().collect();
            is_fence_closed(&lines, &syntax(text), 0)
        };

        // When / Then
        assert!(closed("```{note}\nx\n```\n"));
        assert!(closed("> ```{note}\n> ````\n"));
        assert!(!closed("```{note}\nx\n"));
        assert!(!closed("````{note}\nx\n```\n"));
        assert!(!closed("```python\n```\n"));
        // One whose name is still to come, a block of code to the parser.
        assert!(closed("```{}\nx\n```\n"));
        assert!(closed("```{no\nx\n```\n"));
        assert!(closed("````{\n```a\n```\n````\n"));
        // The end of the block below it.
        assert!(!closed("```{\n\n```a\nx\n```\n"));
        assert!(!closed("> ```{}\n> ```a\n> x\n> ```\n"));
    }

    #[test]
    fn test_fence_before_finds_the_run_in_front_of_a_name() {
        // Given
        let found = |text: &str| {
            let chars: Vec<char> = text.chars().collect();
            fence_before(&chars, chars.len())
        };

        // When / Then
        assert_eq!(found("- ``` "), Some((2, '`', 3)));
        assert_eq!(found("::::"), Some((0, ':', 4)));
        assert_eq!(found("``"), None);
        assert_eq!(found("---"), None);
        assert_eq!(found(""), None);
    }

    #[test]
    fn test_closing_fence_needs_the_length_and_nothing_else_on_the_line() {
        // When / Then
        assert_eq!(closing_fence("> ```` ", '`', 3), Some(2));
        assert_eq!(closing_fence("```", '`', 4), None);
        assert_eq!(closing_fence("x ```", '`', 3), None);
    }
}
