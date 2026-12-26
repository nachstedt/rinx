//! What the characters before the cursor may open, and whether they do.
//!
//! [`openings`] reads the line alone, so it only says what is worth asking. Each
//! [`Opening`] has the line that finishes the markup, whatever stands behind it
//! staying there, and [`Opening::is_read_in`] tells from a parse with that line
//! whether the parser reads it as what it was taken for.

use rinx_ast::{Position, TokenKind};
use rinx_parser::PrefixParse;

use super::fences::fence_before;
use crate::completion::directive_context::{
    DirectiveContext, FenceNameContext, FenceRest, file_argument,
};

/// What the cursor may be in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// A directive's name or its argument.
    Directive(DirectiveContext),
}

/// Something the characters before the cursor may open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub opened: Opened,
    /// Where it starts on the line, as a 0-based character index.
    start: usize,
    /// The line with the markup finished.
    pub finished_line: String,
}

impl Opening {
    /// Whether `parsed`, a text ending in the finished line, which is its line
    /// `line` from 0, has there what this was taken for.
    #[must_use]
    pub fn is_read_in(&self, parsed: &PrefixParse, line: usize) -> bool {
        let number = |at: usize| u32::try_from(at + 1).unwrap_or(u32::MAX);
        let start = Position::new(number(line), number(self.start));
        let syntax = &parsed.source_map.syntax;
        let has_token = |kind| {
            syntax.tokens.iter().any(|token| {
                token.kind == kind && token.span.file.is_none() && token.span.start == start
            })
        };
        match &self.opened {
            Opened::Directive(_) => has_token(TokenKind::Directive),
        }
    }
}

/// What the characters of `line` before `cursor` may open, what is most likely
/// first. `is_closed` says whether a directive that `line` opens has its closing fence.
#[must_use]
pub fn openings(line: &str, cursor: usize, is_closed: bool) -> Vec<Opening> {
    let chars: Vec<char> = line.chars().collect();
    let cursor = cursor.min(chars.len());
    [
        directive_name(&chars, cursor, is_closed),
        directive_argument(&chars, cursor),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn text(chars: &[char]) -> String {
    chars.iter().collect()
}

/// Whether `c` may stand in the name of a role or directive (MyST-Parser's
/// `[a-zA-Z0-9_\-+:]+`).
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_-+:.".contains(c)
}

/// The end of the name that `cursor` is in.
fn name_end(chars: &[char], cursor: usize) -> usize {
    let rest = chars[cursor..].iter();
    cursor + rest.take_while(|&&c| is_name_char(c)).count()
}

/// The `{` that opens the name the cursor is typing, or none if there is
/// anything but a name behind it.
fn name_brace(chars: &[char], cursor: usize) -> Option<usize> {
    let brace = chars[..cursor].iter().rposition(|&c| !is_name_char(c))?;
    (chars[brace] == '{').then_some(brace)
}

fn directive_name(chars: &[char], cursor: usize, is_closed: bool) -> Option<Opening> {
    let brace = name_brace(chars, cursor)?;
    let (fence, character, length) = fence_before(chars, brace)?;
    let end = name_end(chars, cursor);
    let after = text(&chars[end..]);
    // An editor puts the `}` there with the `{`.
    let only_brace = after.trim_end() == "}";
    let (rest, replaced_end) = if after.trim().is_empty() {
        (FenceRest::Nothing, end)
    } else if only_brace && (!is_closed || end == brace + 1) {
        (FenceRest::Nothing, end + 1)
    } else if after.starts_with('}') {
        (FenceRest::Closed, end)
    } else {
        (FenceRest::Argument, end)
    };
    let before = &chars[..fence];
    let margin = before.iter().skip_while(|c| c.is_whitespace());
    let margin = margin.map(|&c| if c == '>' { '>' } else { ' ' });
    Some(Opening {
        opened: Opened::Directive(DirectiveContext::Fence(FenceNameContext {
            typed: text(&chars[brace + 1..cursor]),
            replace: brace + 1..replaced_end,
            rest,
            fence: character.to_string().repeat(length),
            margin: margin.collect(),
        })),
        start: brace,
        finished_line: text(&chars[..brace]) + "{note}",
    })
}

fn directive_argument(chars: &[char], cursor: usize) -> Option<Opening> {
    let brace = chars[..cursor].iter().position(|&c| c == '{')?;
    fence_before(chars, brace)?;
    let close = brace + chars[brace..].iter().position(|&c| c == '}')?;
    if cursor <= close {
        return None;
    }
    let name = text(&chars[brace + 1..close]);
    let argument = file_argument(&name, chars, close + 1, cursor)?;
    Some(Opening {
        opened: Opened::Directive(DirectiveContext::Argument(argument)),
        start: brace,
        finished_line: text(&chars[..cursor]),
    })
}

#[cfg(test)]
mod tests {
    use rinx_parser::{ParseCtx, load_parser_config, parse_prefix};

    use super::*;

    /// What is read at the `|` in the last line of `marked`, by name, what is
    /// typed of it, and what a completion replaces.
    fn read(marked: &str) -> Option<(&'static str, String, String)> {
        let (before, last) = marked.rsplit_once('\n').unwrap_or(("", marked));
        let cursor = last.chars().position(|c| c == '¦').expect("a cursor");
        let line = last.replacen('¦', "", 1);
        let extensions = r#"["colon_fence", "dollarmath", "substitution"]"#;
        let config = format!("[myst]\nenable_extensions = {extensions}\n");
        let config = load_parser_config(&config).expect("a valid configuration");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let number = marked.matches('\n').count();
        let found = openings(&line, cursor, false).into_iter().find(|opening| {
            let text = if number == 0 {
                opening.finished_line.clone()
            } else {
                format!("{before}\n{}", opening.finished_line)
            };
            opening.is_read_in(&parse_prefix("a.md", &text, &ctx), number)
        })?;
        let (name, typed, replace) = match found.opened {
            Opened::Directive(DirectiveContext::Fence(it)) => ("directive", it.typed, it.replace),
            Opened::Directive(DirectiveContext::Argument(it)) => ("file", it.typed, it.replace),
            Opened::Directive(other) => panic!("no context of a fence: {other:?}"),
        };
        let replaced = line.chars().skip(replace.start).take(replace.len());
        Some((name, typed, replaced.collect()))
    }

    #[test]
    fn test_openings_are_read_where_markdown_reads_them() {
        // Given
        let cases = [
            ("```{no¦", ("directive", "no", "no")),
            ("```{¦}", ("directive", "", "}")),
            ("> - :::{no¦te} x", ("directive", "no", "note")),
            ("````{note}\n```{¦", ("directive", "", "")),
            ("```{image} im¦g.png", ("file", "im", "img.png")),
        ];

        for (marked, (name, typed, replaced)) in cases {
            // When / Then
            let expected = (name, typed.to_string(), replaced.to_string());
            assert_eq!(read(marked), Some(expected), "{marked:?}");
        }
    }

    #[test]
    fn test_nothing_is_read_in_code_math_comments_or_prose() {
        // Given
        let cases = [
            "```python\n{ref}`na¦",
            "```python\n[a](¦",
            "```python\n```{¦",
            "`a {re¦` b",
            "`` {ref}`na¦ ``",
            "`[a](b¦)`",
            "    {ref}`na¦",
            "$a {re¦$",
            "% {ref}`na¦",
            "% [a](¦",
            "a \\{re¦",
            "a {ref}`b` c¦",
            "a [b](c) d¦",
            "a {ref} `b¦",
            "a < b¦",
            "[a](https://e.org) (¦",
            "(label¦)=",
            "```\nx\n```¦",
            "::: py¦",
            "text {#na¦",
            "text {.na me¦",
            "[^a]: b¦",
            ":ref:`na¦",
            ".. no¦",
        ];

        for marked in cases {
            // When / Then
            assert_eq!(read(marked), None, "{marked:?}");
        }
    }

    /// The first opening of `line` with the cursor at its `¦`.
    fn first(marked: &str, is_closed: bool) -> Opened {
        let cursor = marked.chars().position(|c| c == '¦').expect("a cursor");
        let line = marked.replacen('¦', "", 1);
        let mut found = openings(&line, cursor, is_closed).into_iter();
        found.next().expect("an opening").opened
    }

    #[test]
    fn test_a_directive_name_says_what_is_still_to_be_written() {
        // Given
        let cases = [
            ("```{no¦", true, FenceRest::Nothing, ""),
            ("```{¦}", true, FenceRest::Nothing, ""),
            ("  > ```{no¦}", false, FenceRest::Nothing, "> "),
            ("```{no¦}", true, FenceRest::Closed, ""),
            ("1. ```{no¦} a", false, FenceRest::Closed, "   "),
            ("```{no¦ a", false, FenceRest::Argument, ""),
        ];

        for (marked, is_closed, rest, margin) in cases {
            // When
            let opened = first(marked, is_closed);

            // Then
            let Opened::Directive(DirectiveContext::Fence(name)) = opened else {
                panic!("{marked}: {opened:?}");
            };
            assert_eq!(
                (name.rest, name.margin.as_str()),
                (rest, margin),
                "{marked}"
            );
        }
    }
}
