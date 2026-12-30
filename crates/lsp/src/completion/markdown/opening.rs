//! What the characters before the cursor may open, and whether they do.
//!
//! [`openings`] reads the line alone, so it only says what is worth asking. Each
//! [`Opening`] has the line that finishes the markup, whatever stands behind it
//! staying there, as do the backticks of what is replaced: they may end code that
//! started before it. And [`Opening::is_read_in`] tells from a parse with that line
//! whether the parser reads it as what it was taken for.

use std::collections::BTreeSet;

use rinx_ast::{
    AssetUri, BlockKind, Child, Document, InlineNode, MarkdownTarget, Position, TokenKind,
    for_each_child, inline_nodes, walk_nodes,
};
use rinx_parser::PrefixParse;

use super::destination::{DestinationContext, LinkForm};
use super::fences::fence_before;
use super::small_items::SubstitutionContext;
use crate::completion::context::{RoleContext, WrittenRole, target_in};
use crate::completion::directive_context::{
    DirectiveContext, FenceNameContext, FenceRest, file_argument,
};
use crate::completion::role_name_context::RoleNameContext;
use crate::completion::targets::{self, ProbeEnd};

/// What a finished line has for the destination of a link: a file no project
/// has, by which its node is found.
const DESTINATION: &str = "rinx-probe";

/// What the cursor may be in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// A directive's name or its argument.
    Directive(DirectiveContext),
    /// The target of a role.
    Target(RoleContext),
    /// The destination of a link or an image.
    Destination(DestinationContext),
    Substitution(SubstitutionContext),
    RoleName(RoleNameContext),
    /// The language of a fence of code.
    Language(std::ops::Range<usize>),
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

/// A link or an image, as a parse with a finished line has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbedLink {
    /// A link that may name something of the project.
    Link,
    Image,
}

impl Opening {
    /// How much of the text the parse has to have: a fence is read by its line,
    /// but what stands in a paragraph may be in code or math that ends below.
    #[must_use]
    pub const fn probe_end(&self) -> ProbeEnd {
        match self.opened {
            Opened::Directive(_) | Opened::Language(_) => ProbeEnd::Line,
            Opened::Target(_)
            | Opened::Destination(_)
            | Opened::Substitution(_)
            | Opened::RoleName(_) => ProbeEnd::Paragraph,
        }
    }

    /// Whether `parsed`, a text with the finished line for its line `line`, from
    /// 0, and as much below it as [`Self::probe_end`] says, has there what this
    /// was taken for.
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
            Opened::Target(_) | Opened::RoleName(_) => has_token(TokenKind::Role),
            Opened::Substitution(_) => has_token(TokenKind::Substitution),
            Opened::Destination(_) => probed_link(&parsed.document).is_some(),
            Opened::Language(_) => syntax.blocks.iter().any(|block| {
                block.kind == BlockKind::LiteralBlock
                    && block.lines.file.is_none()
                    && block.lines.start.line == start.line
            }),
        }
    }
}

/// What the characters of `line` before `cursor` may open, what is most likely
/// first. A substitution stands between two of each of `delimiters`.
/// `is_closed` says whether a directive that `line` opens has its closing fence,
/// and `longest_run` how many backticks stand in a row at most in the text.
#[must_use]
pub fn openings(
    line: &str,
    cursor: usize,
    delimiters: (char, char),
    is_closed: bool,
    longest_run: usize,
) -> Vec<Opening> {
    let chars: Vec<char> = line.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut found: Vec<Opening> = [
        directive_name(&chars, cursor, is_closed),
        directive_argument(&chars, cursor),
        role_target(&chars, cursor),
        inline_destination(&chars, cursor),
        substitution(&chars, cursor, delimiters),
        role_name(&chars, cursor, longest_run + 1),
        autolink(&chars, cursor),
        definition(&chars, cursor),
        language(&chars, cursor),
    ]
    .into_iter()
    .flatten()
    .collect();
    // Each costs a parse, and no line people write has as many.
    found.truncate(4);
    found
}

/// The link or image in `document` that a finished line gave its destination.
#[must_use]
pub fn probed_link(document: &Document) -> Option<ProbedLink> {
    let mut found = None;
    let mut look_at = |node: &InlineNode| match node {
        InlineNode::MarkdownLink(link) => {
            if let MarkdownTarget::Path(path) | MarkdownTarget::Document(path) = &link.target
                && path.path.ends_with(DESTINATION)
            {
                found = Some(ProbedLink::Link);
            }
        }
        InlineNode::InlineImage(image) => {
            if matches!(&image.uri, AssetUri::Document(path) if path.ends_with(DESTINATION)) {
                found = Some(ProbedLink::Image);
            }
        }
        _ => {}
    };
    walk_nodes(&document.nodes, &mut |node| {
        for_each_child(node, &mut |child| {
            if let Child::Inline(inlines) = child {
                inline_nodes(inlines).for_each(&mut look_at);
            }
        });
    });
    found
}

/// How many backticks stand in a row in `text` at most.
#[must_use]
pub fn longest_backtick_run(text: &str) -> usize {
    let runs = text.split(|c| c != '`').map(str::len);
    runs.max().unwrap_or_default()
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
    // An editor puts the `}` there with the `{`. A block that has its end is
    // made a directive by the name alone.
    let (rest, replaced_end) = match after.trim_end() {
        "" if !is_closed => (FenceRest::Nothing, end),
        "}" if !is_closed => (FenceRest::Nothing, end + 1),
        after if after.starts_with('}') => (FenceRest::Closed, end),
        _ => (FenceRest::Argument, end),
    };
    let behind = end + usize::from(chars.get(end) == Some(&'}'));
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
        // Backticks behind the name make it code, not a fence.
        finished_line: text(&chars[..brace]) + "{note}" + &text(&chars[behind..]),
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
        finished_line: text(chars),
    })
}

/// The target of the last role before the cursor whose text is not closed there.
/// Backticks that are no role's say nothing: they may close code of a line above.
fn role_target(chars: &[char], cursor: usize) -> Option<Opening> {
    let mut behind = BTreeSet::new();
    let mut end = cursor;
    let (brace, name_end, start, ticks) = loop {
        // An editor puts the closing ones there with the opening ones.
        let content = chars[..end].iter().rposition(|&c| c == '`')? + 1;
        let before = chars[..content].iter().rposition(|&c| c != '`');
        let at = before.map_or(0, |at| at + 1);
        let ticks = content - at;
        if behind.insert(ticks)
            && let Some(brace) = role_brace(chars, at)
        {
            break (brace, at, content, ticks);
        }
        end = at;
    };
    let role = WrittenRole::Named(text(&chars[brace + 1..name_end - 1]));
    // Other backticks than those that opened the text do not end it, and those of
    // whole code or roles behind the cursor are not its own.
    let close = closing_ticks(chars, cursor, ticks)
        .filter(|&close| !ends_in_text(chars, cursor) || ends_in_text(chars, close + ticks));
    let context = target_in(chars, start..close.unwrap_or(cursor), cursor, role)?;
    let mut finished = text(&chars[..context.replace.start]) + targets::PLACEHOLDER;
    finished.push_str(&backticks_of(&chars[context.replace.clone()]));
    let mut rest = context.replace.end;
    if context.angled {
        finished.push('>');
        rest += usize::from(chars.get(rest) == Some(&'>'));
    }
    if ticks_at(chars, rest) != ticks {
        finished.push_str(&"`".repeat(ticks));
        // Kept apart from those that follow.
        finished.push(' ');
    }
    finished.push_str(&text(&chars[rest..]));
    Some(Opening {
        opened: Opened::Target(context),
        start: brace,
        finished_line: finished,
    })
}

/// What stands for `replaced` in a finished line: nothing, or its backticks where
/// they were, as they may end code that started before it.
fn backticks_of(replaced: &[char]) -> String {
    if !replaced.contains(&'`') {
        return String::new();
    }
    let kept = replaced.iter().map(|&c| if c == '`' { c } else { 'x' });
    kept.collect()
}

/// How many backticks stand at `at`.
fn ticks_at(chars: &[char], at: usize) -> usize {
    let rest = chars.get(at..).unwrap_or_default();
    rest.iter().take_while(|&&c| c == '`').count()
}

/// Where a run of exactly `ticks` backticks starts from `from` on.
fn closing_ticks(chars: &[char], from: usize, ticks: usize) -> Option<usize> {
    let mut at = from;
    while at < chars.len() {
        match ticks_at(chars, at) {
            0 => at += 1,
            run if run == ticks => return Some(at),
            run => at += run,
        }
    }
    None
}

/// Whether all backticks from `from` on open or close something there.
fn ends_in_text(chars: &[char], from: usize) -> bool {
    let mut at = from;
    while at < chars.len() {
        let ticks = ticks_at(chars, at);
        if ticks == 0 {
            at += 1;
            continue;
        }
        match closing_ticks(chars, at + ticks, ticks) {
            Some(close) => at = close + ticks,
            None => return false,
        }
    }
    true
}

/// Where the `{` stands of a role's name whose `}` is in front of `end`.
fn role_brace(chars: &[char], end: usize) -> Option<usize> {
    let close = end.checked_sub(1).filter(|&at| chars[at] == '}')?;
    let brace = chars[..close].iter().rposition(|&c| !is_name_char(c))?;
    (chars[brace] == '{' && brace + 1 < close).then_some(brace)
}

/// A role's name. It is finished with a text between `unused` backticks, more than
/// stand anywhere: fewer could close what is open above, though they are not
/// written yet.
fn role_name(chars: &[char], cursor: usize, unused: usize) -> Option<Opening> {
    let brace = name_brace(chars, cursor)?;
    let end = name_end(chars, cursor);
    let has_brace = chars.get(end) == Some(&'}');
    let closed = has_brace && chars.get(end + 1) == Some(&'`');
    let rest = end + usize::from(has_brace);
    // Those that follow the name are the role's, and may not be closed yet.
    let written = ticks_at(chars, rest);
    let (ticks, rest) = if closed {
        (written, rest + written)
    } else {
        (unused, rest)
    };
    let ticks = "`".repeat(ticks);
    let (before, rest) = (text(&chars[..brace]), text(&chars[rest..]));
    let finished = format!("{before}{{ref}}{ticks}x{ticks} {rest}");
    Some(Opening {
        opened: Opened::RoleName(RoleNameContext {
            typed: text(&chars[brace + 1..cursor]),
            replace: brace + 1..end + usize::from(has_brace && !closed),
            closed,
        }),
        start: brace,
        finished_line: finished,
    })
}

/// `[text](destination`, an image among them.
fn inline_destination(chars: &[char], cursor: usize) -> Option<Opening> {
    let paren = chars[..cursor]
        .windows(2)
        .rposition(|pair| pair == [']', '('])?
        + 1;
    let context = destination_from(chars, paren + 1, cursor)?;
    let mut finished = finished_destination(chars, &context, "");
    let rest = &chars[(context.written.end + usize::from(context.angled)).min(chars.len())..];
    if !rest.contains(&')') {
        finished.push(')');
    }
    finished.push_str(&text(rest));
    Some(Opening {
        opened: Opened::Destination(context),
        start: paren + 1,
        finished_line: finished,
    })
}

/// The destination that starts at `start` of `chars`, as far as the cursor, or
/// `None` when it ends before it.
fn destination_from(chars: &[char], start: usize, cursor: usize) -> Option<DestinationContext> {
    let angled = start < cursor && chars.get(start) == Some(&'<');
    let start = start + usize::from(angled);
    let ends = |c: &char| {
        if angled {
            matches!(c, '<' | '>')
        } else {
            c.is_whitespace() || matches!(c, ')' | '<')
        }
    };
    if chars[start..cursor].iter().any(ends) {
        return None;
    }
    let end = chars[cursor..].iter().position(ends);
    let end = match end {
        Some(at) => cursor + at,
        // Without its `>`, only what is typed belongs to it.
        None if angled => cursor,
        None => chars.len(),
    };
    Some(DestinationContext {
        form: LinkForm::Written,
        typed: text(&chars[start..cursor]),
        written: start..end,
        angled,
    })
}

/// `chars` up to the end of the destination of `context`, with one that is found
/// again in its place, behind `scheme`.
fn finished_destination(chars: &[char], context: &DestinationContext, scheme: &str) -> String {
    let before = text(&chars[..context.written.start]);
    let kept = backticks_of(&chars[context.written.clone()]);
    let close = if context.angled { ">" } else { "" };
    format!("{before}{scheme}{kept}{DESTINATION}{close}")
}

fn autolink(chars: &[char], cursor: usize) -> Option<Opening> {
    let start = chars[..cursor].iter().rposition(|&c| c == '<')?;
    let context = destination_from(chars, start, cursor)?;
    if context.typed.contains(char::is_whitespace) {
        return None;
    }
    if start.checked_sub(2).map(|at| &chars[at..start]) == Some(&[']', '(']) {
        return None;
    }
    let mut finished = finished_destination(chars, &context, "project:");
    let rest = context.written.end + usize::from(chars.get(context.written.end) == Some(&'>'));
    finished.push_str(&text(&chars[rest..]));
    Some(Opening {
        opened: Opened::Destination(DestinationContext {
            form: LinkForm::Autolink,
            // It holds no space, unlike a destination in such brackets.
            angled: false,
            ..context
        }),
        start,
        finished_line: finished,
    })
}

/// `[label]: destination`, which a link on the lines below is to show.
fn definition(chars: &[char], cursor: usize) -> Option<Opening> {
    let is_margin = |c: &&char| c.is_whitespace() || **c == '>';
    let bracket = chars.iter().take_while(is_margin).count();
    if chars.get(bracket) != Some(&'[') || chars.get(bracket + 1) == Some(&'^') {
        return None;
    }
    let close = bracket
        + chars[bracket..]
            .windows(2)
            .position(|it| it == [']', ':'])?;
    let blanks = chars[close + 2..].iter().take_while(|c| c.is_whitespace());
    let start = (close + 2 + blanks.count()).min(cursor);
    if cursor < close + 2 {
        return None;
    }
    let context = destination_from(chars, start, cursor)?;
    let before = text(&chars[..bracket]);
    Some(Opening {
        opened: Opened::Destination(context),
        start,
        finished_line: format!("{before}[{DESTINATION}]: {DESTINATION}\n\n[{DESTINATION}]"),
    })
}

fn substitution(chars: &[char], cursor: usize, (open, close): (char, char)) -> Option<Opening> {
    let start = chars[..cursor]
        .windows(2)
        .rposition(|pair| pair == [open, open])?;
    let blanks = chars[start + 2..cursor]
        .iter()
        .take_while(|c| c.is_whitespace())
        .count();
    let name = start + 2 + blanks;
    let is_part = |c: &char| c.is_alphanumeric() || *c == '_';
    if !chars[name..cursor].iter().all(is_part) {
        return None;
    }
    let end = cursor + chars[cursor..].iter().take_while(|c| is_part(c)).count();
    let after = chars[end..].iter().position(|c| !c.is_whitespace());
    let after = after.map_or(chars.len(), |at| end + at);
    let closers = chars[after..].iter().take(2).take_while(|&&c| c == close);
    let closers = closers.count();
    let goes_on = matches!(chars.get(after), Some('|' | '.' | '[' | '(' | '+'));
    // One that is also the delimiter closes, unless a name follows, as a filter does.
    let mut behind = chars
        .iter()
        .skip(after + 1)
        .skip_while(|c| c.is_whitespace());
    let expression = goes_on && (closers == 0 || behind.next().is_some_and(is_part));
    let ends = [close; 2].iter().collect::<String>();
    let (replace, closing) = if closers == 2 || expression {
        (name..end, String::new())
    } else if closers == 1 {
        (name..after + 1, ends.clone())
    } else {
        (name..end, ends.clone())
    };
    let rest = if closers == 2 { after + 2 } else { replace.end };
    let before = text(&chars[..name]);
    Some(Opening {
        opened: Opened::Substitution(SubstitutionContext {
            typed: text(&chars[name..cursor]),
            replace,
            is_spaced: blanks > 0,
            closing,
        }),
        start,
        finished_line: format!("{before}x{ends}{}", text(&chars[rest..])),
    })
}

fn language(chars: &[char], cursor: usize) -> Option<Opening> {
    let is_part = |c: char| c.is_alphanumeric() || "+#-_.".contains(c);
    let start = chars[..cursor].iter().rposition(|&c| !is_part(c))? + 1;
    let (fence, character, _) = fence_before(chars, start)?;
    if character == ':' {
        return None;
    }
    let end = cursor + chars[cursor..].iter().take_while(|&&c| is_part(c)).count();
    Some(Opening {
        opened: Opened::Language(start..end),
        start: fence,
        finished_line: text(&chars[..start]) + "python" + &text(&chars[end..]),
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
        let longest_run = longest_backtick_run(marked);
        let cursor = last.chars().position(|c| c == '¦').expect("a cursor");
        let line = last.replacen('¦', "", 1);
        let extensions = r#"["colon_fence", "dollarmath", "substitution"]"#;
        let config = format!("[myst]\nenable_extensions = {extensions}\n");
        let config = load_parser_config(&config).expect("a valid configuration");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let number = marked.matches('\n').count();
        let found = openings(&line, cursor, ('{', '}'), false, longest_run)
            .into_iter()
            .find(|opening| {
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
            Opened::Target(it) => ("target", it.typed, it.replace),
            Opened::Destination(it) => ("link", it.typed, it.written),
            Opened::Substitution(it) => ("substitution", it.typed, it.replace),
            Opened::RoleName(it) => ("role", it.typed, it.replace),
            Opened::Language(replace) => ("language", String::new(), replace),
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
            ("a {re¦", ("role", "re", "re")),
            ("a {re¦}", ("role", "re", "re}")),
            ("a {re¦f}`x`", ("role", "re", "ref")),
            ("- {¦} b", ("role", "", "}")),
            ("a {ref}`na¦", ("target", "na", "na")),
            ("é {ref}`na¦me` b", ("target", "na", "name")),
            ("> {ref}`T <na¦", ("target", "na", "na")),
            ("{ref}``na¦", ("target", "na", "na")),
            ("```{note}\n{ref}`na¦", ("target", "na", "na")),
            ("[a](pa¦", ("link", "pa", "pa")),
            ("[a](pa¦ge.md) b", ("link", "pa", "page.md")),
            ("[](<a b¦", ("link", "a b", "a b")),
            ("![](im¦", ("link", "im", "im")),
            ("a <proj¦", ("link", "proj", "proj")),
            ("a <project:x¦y> b", ("link", "project:x", "project:xy")),
            ("[a]: pa¦", ("link", "pa", "pa")),
            ("a {{ na¦", ("substitution", "na", "na")),
            ("{{¦}}", ("substitution", "", "")),
            ("```py¦", ("language", "", "py")),
            ("- ~~~ ¦", ("language", "", "")),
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
        let mut found = openings(&line, cursor, ('{', '}'), is_closed, 3).into_iter();
        found.next().expect("an opening").opened
    }

    /// How long the openings at the end of `line` take at best, `often` times.
    fn shortest(line: &str, often: usize) -> std::time::Duration {
        let cursor = line.chars().count();
        let times = (0..often).map(|_| {
            let start = std::time::Instant::now();
            let _ = openings(line, cursor, ('{', '}'), false, 3);
            start.elapsed()
        });
        times.min().unwrap_or_default()
    }

    #[test]
    fn test_a_long_line_takes_time_linear_in_its_length() {
        // Given
        for part in ["{a}`b", "{a}``b` ", "[a](", "`", "{", "{{ a", "<", "```{a"] {
            let short = part.repeat(2_000);
            let long = part.repeat(16_000);
            let mut times = [std::time::Duration::MAX; 2];

            // When — more rounds while a load may be to blame
            for round in 0..50 {
                if round >= 2 && times[1] < times[0] * 24 {
                    break;
                }
                times[0] = times[0].min(shortest(&short, 8));
                times[1] = times[1].min(shortest(&long, 1));
            }

            // Then
            assert!(times[1] < times[0] * 24, "{part}: {times:?}");
        }
    }

    #[test]
    fn test_the_longest_run_of_backticks_is_found_wherever_it_stands() {
        // When / Then
        assert_eq!(longest_backtick_run("a"), 0);
        assert_eq!(longest_backtick_run("`a` é``\n`"), 2);
        assert_eq!(longest_backtick_run("a\n```"), 3);
    }

    #[test]
    fn test_a_finished_line_keeps_the_backticks_of_what_is_replaced() {
        // Given
        let cases = [
            ("`a {re¦` b", "`a {ref}````x```` ` b"),
            ("a {re¦}``b` c", "a {ref}``x`` b` c"),
            ("``a {ref}`i¦n`` b` c", "``a {ref}`xxx``xx` c"),
            ("``a {ref}`i¦`` b", "``a {ref}`x` `` b"),
            ("`[a](b¦c` d", "`[a](xx`rinx-probe) d"),
            ("`{{ a¦ | b }}` c", "`{{ x}} | b }}` c"),
            ("```{no¦}```", "```{note}```"),
            ("```py¦``` a", "```python``` a"),
        ];

        for (marked, finished) in cases {
            // When
            let cursor = marked.chars().position(|c| c == '¦').expect("a cursor");
            let line = marked.replacen('¦', "", 1);
            let found = openings(&line, cursor, ('{', '}'), false, 3);

            // Then
            assert_eq!(found[0].finished_line, finished, "{marked}");
        }
    }

    #[test]
    fn test_a_directive_name_says_what_is_still_to_be_written() {
        // Given
        let cases = [
            ("```{no¦", false, FenceRest::Nothing, ""),
            ("```{¦}", false, FenceRest::Nothing, ""),
            ("```{no¦", true, FenceRest::Argument, ""),
            ("```{¦}", true, FenceRest::Closed, ""),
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

    #[test]
    fn test_a_substitution_says_how_it_is_to_be_closed() {
        // Given
        let cases = [
            ("{{¦", "}}", false),
            ("{{ a¦", "}}", true),
            ("{{ a¦ }}", "", true),
            ("{{ a¦ | upper }}", "", true),
        ];

        for (marked, closing, is_spaced) in cases {
            // When
            let opened = first(marked, false);

            // Then
            let Opened::Substitution(context) = opened else {
                panic!("{marked}: {opened:?}");
            };
            assert_eq!(context.closing, closing, "{marked}");
            assert_eq!(context.is_spaced, is_spaced, "{marked}");
        }
    }
}
