//! The option of a directive being typed: `:name: value`, or `name: value`
//! between dashes.

use rinx_ast::{Position, SyntaxTable, SyntaxToken, TokenKind};

use crate::completion::directive_context::{
    DirectiveContext, Field, ValueContext, WrittenDirective, field_from, option_line_context,
};

/// A line that may be an option, and what is typed of it.
pub struct OptionLine {
    field: Field,
    /// Where the option starts, as a 0-based character index.
    start: usize,
    /// Whether it stands in a block of YAML.
    is_yaml: bool,
    /// The line with the option finished.
    pub finished_line: String,
}

/// The option that line `line` of `lines` may be with the cursor at character
/// index `cursor`. Whether it is one is for a parse with the finished line to
/// say.
#[must_use]
pub fn option_line(lines: &[&str], line: usize, cursor: usize) -> Option<OptionLine> {
    let chars: Vec<char> = lines.get(line)?.chars().collect();
    let cursor = cursor.min(chars.len());
    let start = margin(&chars);
    let is_yaml = chars.get(start) != Some(&':');
    if is_yaml && !is_below_dashes(lines, line) {
        return None;
    }
    let name = start + usize::from(!is_yaml);
    let field = field_from(&chars, name, cursor)?;
    let before: String = chars[..name].iter().collect();
    let finished_line = match &field {
        Field::Name { mode, .. } => {
            let mode = mode.map(String::from).unwrap_or_default();
            format!("{before}{mode}rinx-probe: x")
        }
        Field::Value { value, .. } => {
            let written: String = chars[..cursor].iter().collect();
            // A quoted value is not a list of words any more.
            if value.starts_with(['"', '\'', '|', '>']) {
                return None;
            }
            format!("{written}x")
        }
    };
    Some(OptionLine {
        field,
        start,
        is_yaml,
        finished_line,
    })
}

/// How many characters of a line stand before its text: blanks and the `>` of
/// quotes.
fn margin(chars: &[char]) -> usize {
    let is_margin = |c: &&char| c.is_whitespace() || **c == '>';
    chars.iter().take_while(is_margin).count()
}

/// Whether the lines above line `line` of `lines` lead up to dashes that stand
/// below a fence.
fn is_below_dashes(lines: &[&str], line: usize) -> bool {
    let is_margin = |c: char| c.is_whitespace() || c == '>';
    let mut above = lines[..line]
        .iter()
        .rev()
        .map(|text| text.trim_matches(is_margin));
    let is_fence = |text: &str| ["```", "~~~", ":::"].iter().any(|it| text.contains(it));
    let found = above.find(|text| text.starts_with("---") || is_fence(text));
    found.is_some_and(|text| text.starts_with("---")) && above.next().is_some_and(is_fence)
}

impl OptionLine {
    /// What it is in the directive whose option it is by `syntax`, which the parse
    /// of a text recorded that has the option, or the finished line, as line
    /// `line` of `lines` — or `None` when it is none.
    #[must_use]
    pub fn context(
        self,
        syntax: &SyntaxTable,
        lines: &[&str],
        line: usize,
    ) -> Option<DirectiveContext> {
        let number = |at: usize| u32::try_from(at + 1).unwrap_or(u32::MAX);
        let here = Position::new(number(line), number(self.start));
        own_tokens(syntax, TokenKind::Option).find(|token| token.span.start == here)?;
        let marker = marker_above(syntax, here)?;
        let opening = marker.span.start.line;
        let above = own_tokens(syntax, TokenKind::Option)
            .filter(|token| (opening + 1..here.line).contains(&token.span.start.line))
            .filter_map(|token| lines.get(token.span.start.line.checked_sub(1)? as usize));
        let below = lines[line + 1..]
            .iter()
            .take_while(|text| option_of(text, self.is_yaml).is_some());
        let others: Vec<(String, String)> = above
            .chain(below)
            .filter_map(|text| option_of(text, self.is_yaml))
            .collect();
        let id = others
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("id"));
        let id = id.map(|(_, value)| value.clone());
        let written: Vec<String> = others.into_iter().map(|(name, _)| name).collect();
        let directive = directive_at(marker, lines)?;
        Some(option_line_context(self.field, directive, &written, id))
    }
}

/// The tokens of `kind` that stand in the document itself.
fn own_tokens(syntax: &SyntaxTable, kind: TokenKind) -> impl Iterator<Item = &SyntaxToken> {
    let tokens = syntax.tokens.iter();
    tokens.filter(move |token| token.kind == kind && token.span.file.is_none())
}

/// The name of the directive whose option stands at `here`.
fn marker_above(syntax: &SyntaxTable, here: Position) -> Option<&SyntaxToken> {
    own_tokens(syntax, TokenKind::Directive)
        .filter(|token| token.span.start < here)
        .max_by_key(|token| token.span.start)
}

/// The value written on line `line` of `lines`, the text that `syntax` was
/// recorded in, with the cursor at character index `cursor`, when an option
/// stands there.
#[must_use]
pub fn written_value(
    lines: &[&str],
    syntax: &SyntaxTable,
    line: usize,
    cursor: usize,
) -> Option<ValueContext> {
    match option_line(lines, line, cursor)?.context(syntax, lines, line)? {
        DirectiveContext::Value(value) => Some(value),
        _ => None,
    }
}

/// The line with the name of the directive whose identity line `line` of `lines`
/// states: that line itself, or the `id` among the options of one.
#[must_use]
pub fn identity_line(lines: &[&str], syntax: &SyntaxTable, line: usize) -> Option<usize> {
    let number = u32::try_from(line + 1).ok()?;
    let is_here = |token: &&SyntaxToken| token.span.start.line == number;
    if own_tokens(syntax, TokenKind::Directive).any(|token| is_here(&token)) {
        return Some(line);
    }
    let option = own_tokens(syntax, TokenKind::Option).find(is_here)?;
    let text = lines.get(line)?;
    let states_id = [false, true]
        .into_iter()
        .filter_map(|is_yaml| option_of(text, is_yaml))
        .any(|(name, _)| name.eq_ignore_ascii_case("id"));
    let marker = marker_above(syntax, option.span.start).filter(|_| states_id)?;
    Some(marker.span.start.line.checked_sub(1)? as usize)
}

/// The directive whose name is `marker`, with its argument.
fn directive_at(marker: &SyntaxToken, lines: &[&str]) -> Option<WrittenDirective> {
    let opening = marker.span.start.line.checked_sub(1)? as usize;
    let chars: Vec<char> = lines.get(opening)?.chars().collect();
    let from = marker.span.start.column.checked_sub(1)? as usize;
    let to = marker.span.end.column.checked_sub(1)? as usize;
    let name: String = chars.get(from..to)?.iter().collect();
    let argument: String = chars.get(to..)?.iter().collect();
    Some(WrittenDirective {
        name: name.trim_matches(['{', '}']).to_string(),
        argument: argument.trim().to_string(),
        in_substitution: false,
    })
}

/// The name and the value of the option that `line` is.
fn option_of(line: &str, is_yaml: bool) -> Option<(String, String)> {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || c == '>');
    let line = if is_yaml {
        line
    } else {
        line.strip_prefix(':')?
    };
    let (name, value) = line.split_once(':')?;
    let is_name = !name.is_empty() && !name.contains(char::is_whitespace);
    is_name.then(|| (name.to_string(), value.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use rinx_parser::{ParseCtx, parse_prefix};

    use super::*;

    /// What is completed at the `¦` of `marked`.
    fn at(marked: &str) -> Option<DirectiveContext> {
        let line = marked[..marked.find('¦').expect("a cursor")]
            .matches('\n')
            .count();
        let text = marked.replacen('¦', "", 1);
        let cursor = marked.lines().nth(line)?.chars().position(|c| c == '¦')?;
        let lines: Vec<&str> = text.lines().collect();
        let option = option_line(&lines, line, cursor)?;
        let mut above: Vec<&str> = lines[..line].to_vec();
        above.push(&option.finished_line);
        let parsed = parse_prefix("a.md", &above.join("\n"), &ParseCtx::default());
        option.context(&parsed.source_map.syntax, &lines, line)
    }

    #[test]
    fn test_an_option_name_is_read_in_either_block() {
        // Given
        let cases = [
            ("```{image} a.png\n:alt: b\n:wi¦\n:align: left\n```", "wi"),
            ("```{image} a.png\n:alt: b\n:¦\n:align: left", ""),
            (
                "```{image} a.png\n---\nalt: b\nwi¦\nalign: left\n---\n```",
                "wi",
            ),
            (
                "> ```{image} a.png\n> :alt: b\n> :wi¦:\n> :align: left",
                "wi",
            ),
            (
                "- a\n  ```{image} a.png\n  :alt: b\n  :wi¦\n  :align: left",
                "wi",
            ),
        ];

        for (marked, typed) in cases {
            // When
            let context = at(marked);

            // Then
            let Some(DirectiveContext::Option(option)) = context else {
                panic!("{marked}: {context:?}");
            };
            assert_eq!(option.typed, typed, "{marked}");
            assert_eq!(option.written, ["alt", "align"], "{marked}");
            assert_eq!(option.directive.name, "image", "{marked}");
            assert_eq!(option.directive.argument, "a.png", "{marked}");
        }
    }

    #[test]
    fn test_an_option_value_is_read_in_either_block() {
        // Given
        let cases = [
            "```{image} a.png\n:id: X\n:align: ce¦\n```",
            "```{image} a.png\n---\nid: X\nalign: ce¦\n---\n```",
        ];

        for marked in cases {
            // When
            let context = at(marked);

            // Then
            let Some(DirectiveContext::Value(value)) = context else {
                panic!("{marked}: {context:?}");
            };
            assert_eq!(
                (value.option.as_str(), value.value.as_str()),
                ("align", "ce")
            );
            assert_eq!(value.id.as_deref(), Some("X"));
        }
    }

    #[test]
    fn test_no_option_is_read_elsewhere() {
        // Given
        let cases = [
            ":al¦",
            "```{image} a.png\n\ntext\n:al¦",
            "```python\n:al¦",
            "---\nal¦\n---",
            "```{note}\ntext\n---\nal¦",
            "```{image} a.png\n---\nalt: |\n  al¦",
            "```{image} a.png\n:align¦: left:",
        ];

        for marked in &cases[..6] {
            // When / Then
            assert_eq!(at(marked), None, "{marked}");
        }
        assert!(at(cases[6]).is_some());
    }

    #[test]
    fn test_a_written_value_and_the_line_with_the_identity_are_found_in_either_block() {
        // Given
        let colons = "> ```{note} T\n> :id: R_1\n> :name: x\n>\n> a\n> ```\n";
        let yaml = "- ```{note} T\n  ---\n  id: R_1\n  name: x\n  ---\n  a\n  ```\n";

        for (text, id_line) in [(colons, 1), (yaml, 2)] {
            let lines: Vec<&str> = text.lines().collect();
            let parsed = parse_prefix("a.md", text, &ParseCtx::default());
            let syntax = &parsed.source_map.syntax;

            // When
            let end = lines[id_line].chars().count();
            let value = written_value(&lines, syntax, id_line, end);

            // Then
            let value = value.map(|value| (value.option, value.value));
            assert_eq!(value, Some(("id".to_string(), "R_1".to_string())), "{text}");
            assert_eq!(identity_line(&lines, syntax, 0), Some(0));
            assert_eq!(identity_line(&lines, syntax, id_line), Some(0));
            assert_eq!(identity_line(&lines, syntax, id_line + 1), None);
            assert_eq!(identity_line(&lines, syntax, lines.len() - 2), None);
        }
    }
}
