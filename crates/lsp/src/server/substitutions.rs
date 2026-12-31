//! The names in the substitutions of Markdown, `{{ name }}`: what each stands for,
//! where the page's front matter says so, and where else the page uses it.
//!
//! A value of the library's settings is shown, but leads nowhere: where the file
//! has it is not known here.

use std::ops::Range;

use lsp_types::{GotoDefinitionResponse, Hover, Location, Uri};
use rinx_ast::{Position, SyntaxTable, TokenKind};
use rinx_parser::{MystConfig, front_matter_substitutions};

use super::state::ServerState;
use crate::completion::embedded_rst;
use crate::definition::{reference_definition, site_location};
use crate::diagnostics::ParsedSource;
use crate::hover::{escape_markdown, markdown_hover};
use crate::position::{char_index_of, line_range};

/// How much of a value a hover shows, in characters.
const SHOWN_VALUE: usize = 1000;

/// How many characters stand on either side of a substitution, whatever they are.
const DELIMITER: usize = 2;

/// A name written in a page, in an expression or in its front matter.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WrittenName {
    name: String,
    /// Its line, from 0, and its characters there.
    line: u32,
    characters: Range<usize>,
}

/// The variables that `expression`, a part of a line starting at character
/// `start` of it, names: not the text in quotes, a filter behind a `|`, nor an
/// attribute behind a `.`.
fn variables(expression: &[char], start: usize) -> Vec<(String, Range<usize>)> {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut quote = None;
    let mut before = ' ';
    let mut at = 0;
    while let Some(&c) = expression.get(at) {
        let end = expression[at..]
            .iter()
            .position(|&c| !is_part(c))
            .map_or(expression.len(), |length| at + length);
        if quote.is_none() && end > at {
            if !matches!(before, '|' | '.') && !c.is_numeric() {
                found.push((
                    expression[at..end].iter().collect(),
                    start + at..start + end,
                ));
            }
            before = c;
            at = end;
            continue;
        }
        match quote {
            Some(open) if open == c => quote = None,
            None if matches!(c, '"' | '\'') => quote = Some(c),
            _ => {}
        }
        if !c.is_whitespace() {
            before = c;
        }
        at += 1;
    }
    found
}

/// Every variable in the substitutions that `syntax` has of the page of `lines`.
/// One in an `{eval-rst}` is a `|name|`, which is defined by a directive.
fn written_names(lines: &[&str], syntax: &SyntaxTable) -> Vec<WrittenName> {
    let mut names = Vec::new();
    let tokens = syntax.tokens.iter().filter(|token| {
        token.kind == TokenKind::Substitution
            && token.span.file.is_none()
            && !is_in_rst(lines, syntax, token.span.start)
    });
    for token in tokens {
        for number in token.span.start.line..=token.span.end.line {
            let Some(line) = number.checked_sub(1) else {
                continue;
            };
            let text = lines.get(line as usize).copied().unwrap_or_default();
            let chars: Vec<char> = text.chars().collect();
            let index = |at: Position, other: usize| {
                let column = (at.column as usize).saturating_sub(1).min(chars.len());
                if at.line == number { column } else { other }
            };
            // The delimiters, which a page may choose, are no part of the
            // expression: a `|` or a quote would be read as one of it.
            let mut end = index(token.span.end, chars.len());
            if token.span.end.line == number {
                end = end.saturating_sub(DELIMITER);
            }
            let mut start = index(token.span.start, 0);
            if token.span.start.line == number {
                start += DELIMITER;
            }
            let start = start.min(end);
            names.extend(variables(&chars[start..end], start).into_iter().map(
                |(name, characters)| WrittenName {
                    name,
                    line,
                    characters,
                },
            ));
        }
    }
    names
}

/// Whether `at` is in reStructuredText in the page of `lines`.
fn is_in_rst(lines: &[&str], syntax: &SyntaxTable, at: Position) -> bool {
    let line = at.line.checked_sub(1);
    line.is_some_and(|line| embedded_rst(lines, syntax, line as usize).is_some())
}

/// The substitutions of `config` as a hover on `name` shows its value: as a page
/// does, or that it is not known.
fn value_markdown(name: &str, config: &MystConfig) -> Option<String> {
    let Some(value) = config.substitutions.get(name) else {
        let is_unread = config.unread_substitutions.names.contains(name);
        return is_unread.then(|| {
            let name = escape_markdown(name);
            format!("**{name}**\n\nThe value is computed in `conf.py`, so it is not known here.")
        });
    };
    let value = value.to_python_text()?;
    let mut shown: String = value.trim_end().chars().take(SHOWN_VALUE).collect();
    if shown.len() < value.trim_end().len() {
        shown.push('…');
    }
    // Longer than any fence in it.
    let mut longest = 0;
    let mut run = 0;
    for c in shown.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(3.max(longest + 1));
    let name = escape_markdown(name);
    Some(format!("**{name}**\n\n{fence}markdown\n{shown}\n{fence}"))
}

impl ServerState {
    /// The latest parse of the open document `uri`, if it is in Markdown.
    fn markdown_page(&self, uri: &Uri) -> Option<&ParsedSource> {
        let parsed = &self.tracked.get(uri)?.parsed;
        parsed.is_markdown().then_some(parsed)
    }

    /// The variable of a substitution at `position` of the page `uri`.
    fn variable_at(&self, uri: &Uri, position: lsp_types::Position) -> Option<WrittenName> {
        let parsed = self.markdown_page(uri)?;
        let lines: Vec<&str> = parsed.text.lines().collect();
        let line = lines.get(position.line as usize)?;
        let cursor = char_index_of(line, position.character, self.encoding);
        let number = position.line + 1;
        let syntax = &parsed.source_map.syntax;
        let mut here = syntax.tokens.iter().filter(|token| {
            token.kind == TokenKind::Substitution
                && (token.span.start.line..=token.span.end.line).contains(&number)
        });
        here.next()?;
        let names = written_names(&lines, syntax).into_iter();
        let mut names = names.filter(|written| written.line == position.line);
        names.find(|written| written.characters.contains(&cursor))
    }

    /// Where the front matter of the page `uri` names the substitution `name`.
    fn substitution_key(&self, uri: &Uri, name: &str) -> Option<WrittenName> {
        let at = *front_matter_substitutions(&self.markdown_page(uri)?.text).get(name)?;
        let start = at.column.checked_sub(1)? as usize;
        Some(WrittenName {
            name: name.to_string(),
            line: at.line.checked_sub(1)?,
            characters: start..start + name.chars().count(),
        })
    }

    /// The place of `written` in the page `uri`.
    fn place_of(&self, uri: &Uri, written: &WrittenName) -> Option<Location> {
        let number = |at: usize| u32::try_from(at + 1).ok();
        let text = &self.markdown_page(uri)?.text;
        Some(site_location(
            uri.clone(),
            Position::new(written.line + 1, number(written.characters.start)?),
            Position::new(written.line + 1, number(written.characters.end)?),
            Some(text),
            self.encoding,
        ))
    }

    /// The hover on the name of a value in a substitution: the value, which the
    /// page's own front matter or its library's settings have.
    pub(super) fn substitution_hover(
        &self,
        uri: &Uri,
        position: lsp_types::Position,
    ) -> Option<Hover> {
        let written = self.variable_at(uri, position)?;
        let tracked = self.tracked.get(uri)?;
        let doc_path = tracked.parsed.document.path.as_str();
        let model = self.projects.get(&tracked.project?)?.model();
        let settings = model.parse_settings(Some(doc_path));
        let page = tracked.parsed.page_myst.as_ref();
        let config = page.unwrap_or(&settings.config.myst);
        let line = tracked.parsed.text.lines().nth(position.line as usize)?;
        let range = line_range(line, position.line, written.characters, self.encoding);
        Some(markdown_hover(
            value_markdown(&written.name, config)?,
            range,
        ))
    }

    /// The definition of the name of a value in a substitution: its key in the
    /// front matter of the page.
    pub(super) fn substitution_definition(
        &self,
        uri: &Uri,
        position: lsp_types::Position,
    ) -> Option<GotoDefinitionResponse> {
        let written = self.variable_at(uri, position)?;
        let key = self.substitution_key(uri, &written.name)?;
        let origin = self.place_of(uri, &written)?.range;
        let place = self.place_of(uri, &key)?;
        reference_definition(vec![place], origin, self.definition_links)
    }

    /// Every use of the value that `position` of the page `uri` names, in a
    /// substitution or in the front matter that defines it, and the key itself if
    /// `include_declaration` is set. A value of the library's settings has uses in
    /// other pages, so none are listed.
    pub(super) fn substitution_references(
        &self,
        uri: &Uri,
        position: lsp_types::Position,
        include_declaration: bool,
    ) -> Option<Vec<Location>> {
        let parsed = self.markdown_page(uri)?;
        let lines: Vec<&str> = parsed.text.lines().collect();
        let name = self.variable_at(uri, position).map(|written| written.name);
        let name = name.or_else(|| {
            let line = lines.get(position.line as usize)?;
            let cursor = char_index_of(line, position.character, self.encoding);
            let is_here = |name: &String| {
                self.substitution_key(uri, name).is_some_and(|key| {
                    key.line == position.line && key.characters.contains(&cursor)
                })
            };
            front_matter_substitutions(&parsed.text)
                .into_keys()
                .find(is_here)
        })?;
        let key = self.substitution_key(uri, &name)?;
        let uses = written_names(&lines, &parsed.source_map.syntax);
        let uses = uses.into_iter().filter(|written| written.name == name);
        let all = include_declaration.then_some(key).into_iter().chain(uses);
        Some(
            all.filter_map(|written| self.place_of(uri, &written))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::test_support::*;

    const PAGE: &str = "---\nmyst:\n  enable_extensions: [substitution]\n  substitutions:\n    \
        who: '**\u{1f600}**'\n    n: [1, 2]\n---\n\n\u{1f600} {{ who }} and {{ n.x | join(who) }}.\n\n\
        {{ who }}\n\n```{eval-rst}\n|who|\n\n.. |who| replace:: me\n```\n";

    fn server(name: &str) -> (Workspace, ServerState) {
        let conf = "extensions = ['myst_parser']\nmyst_enable_extensions = ['substitution']\n\
                    myst_substitutions = {'site': 'S'}\n";
        let other = "{{ site }}\n";
        let files = [("conf.py", conf), ("a.md", PAGE), ("b.md", other)];
        let (workspace, mut state) = scanned(name, &files);
        handle_notification(&mut state, workspace.open("a.md", PAGE));
        handle_notification(&mut state, workspace.open("b.md", other));
        (workspace, state)
    }

    #[test]
    fn test_variables_are_neither_filters_attributes_nor_text() {
        // Given
        let expression: Vec<char> = "{{ a.b | c(d, 'e f') ~ g1 + 2 }}".chars().collect();

        // When
        let found = variables(&expression, 10);

        // Then
        let found: Vec<_> = found
            .iter()
            .map(|(name, range)| (name.as_str(), range.start))
            .collect();
        assert_eq!(found, [("a", 13), ("d", 21), ("g1", 33)]);
    }

    #[test]
    fn test_hover_on_a_substitution_shows_its_value() {
        // Given
        let (workspace, mut state) = server("substitution_hover");
        let mut hover =
            |file, line, column| hover_markdown(&mut state, workspace.uri(file), line, column);

        // When / Then
        let who = "**who**\n\n```markdown\n**\u{1f600}**\n```";
        assert_eq!(hover("a.md", 8, 6).as_deref(), Some(who));
        assert_eq!(hover("a.md", 10, 3).as_deref(), Some(who));
        assert_eq!(
            hover("a.md", 8, 20).as_deref(),
            Some("**n**\n\n```markdown\n[1, 2]\n```")
        );
        assert_eq!(
            hover("b.md", 0, 4).as_deref(),
            Some("**site**\n\n```markdown\nS\n```")
        );
        // A filter, the braces, and a substitution of reStructuredText
        for (line, column) in [(8, 26), (10, 0), (13, 2)] {
            assert_eq!(hover("a.md", line, column), None, "{line}:{column}");
        }
    }

    #[test]
    fn test_a_value_that_conf_py_computes_is_neither_undefined_nor_guessed() {
        // Given
        let conf = "extensions = ['myst_parser']\nmyst_enable_extensions = ['substitution']\n\
                    myst_substitutions = {'version': f(), 'name': 'Acme', \
                    'in': {'a': (1,), 'b': f()}}\n";
        let page = "# T\n\n{{ version }} {{ name }} {{ in.a }} {{ in.b }}\n\n{{ nope }}\n";
        let files = [("conf.py", conf), ("index.md", page)];
        let (workspace, mut state) = scanned("substitution_computed", &files);
        let messages = handle_notification(&mut state, workspace.open("index.md", page));

        // When
        let shown = serde_json::to_string(
            &messages
                .iter()
                .map(|it| format!("{it:?}"))
                .collect::<Vec<_>>(),
        )
        .expect("texts");
        let mut hover = |column| hover_markdown(&mut state, workspace.uri("index.md"), 2, column);

        // Then
        assert!(shown.contains("'nope' is undefined"), "{shown}");
        assert_eq!(shown.matches("is undefined").count(), 1, "{shown}");
        assert_eq!(
            hover(4).as_deref(),
            Some("**version**\n\nThe value is computed in `conf.py`, so it is not known here.")
        );
        assert_eq!(
            hover(29).as_deref(),
            Some("**in**\n\n```markdown\n{'a': (1,), 'b': …}\n```")
        );
    }

    #[test]
    fn test_a_long_value_is_cut_and_fenced_apart_from_its_own_fences() {
        // Given
        let mut config = MystConfig::default();
        let read = |text: String| rinx_template::TemplateValue::from(text.as_str());
        let long = "x".repeat(SHOWN_VALUE + 1);
        config.substitutions.insert("long".to_string(), read(long));
        let code = "````\na\n````".to_string();
        config.substitutions.insert("code".to_string(), read(code));

        // When / Then
        let long = value_markdown("long", &config).expect("a value");
        assert!(long.contains("x…\n```"), "{long}");
        let code = value_markdown("code", &config).expect("a value");
        assert!(
            code.starts_with("**code**\n\n`````markdown\n````\n"),
            "{code}"
        );
        assert_eq!(value_markdown("none", &config), None);
        config.unread_substitutions.names = ["code", "v"].map(str::to_string).into();
        assert_eq!(value_markdown("code", &config), Some(code));
        assert_eq!(
            value_markdown("v", &config).as_deref(),
            Some("**v**\n\nThe value is computed in `conf.py`, so it is not known here.")
        );
    }

    #[test]
    fn test_a_substitution_leads_to_its_key_and_the_key_to_its_uses() {
        // Given
        let (workspace, mut state) = server("substitution_places");
        let (page, other) = (workspace.uri("a.md"), workspace.uri("b.md"));

        // When
        let definition = definition_at(&mut state, page.clone(), 8, 7);
        let of_use = references_at(&mut state, page.clone(), 10, 4, false);
        let of_key = references_at(&mut state, page, 4, 5, true);

        // Then
        let Some(GotoDefinitionResponse::Scalar(place)) = definition else {
            panic!("a place: {definition:?}");
        };
        assert_eq!(
            (place.range.start.line, place.range.start.character),
            (4, 4)
        );
        assert_eq!(place.range.end.character, 7);
        let starts = |found: Option<Vec<Location>>| -> Vec<(u32, u32)> {
            let found = found.expect("places").into_iter();
            found
                .map(|place| (place.range.start.line, place.range.start.character))
                .collect()
        };
        assert_eq!(starts(of_use), [(8, 6), (8, 31), (10, 3)]);
        assert_eq!(starts(of_key), [(4, 4), (8, 6), (8, 31), (10, 3)]);
        // Where the settings of the library are written is not known.
        assert!(definition_at(&mut state, other.clone(), 0, 4).is_none());
        assert_eq!(references_at(&mut state, other, 0, 4, true), None);
    }

    #[test]
    fn test_names_between_the_delimiters_of_the_page_are_followed() {
        // Given
        for (at, (open, close)) in [("[", "]"), ("|", "|"), ("_", "_"), ("'", "'")]
            .into_iter()
            .enumerate()
        {
            let quoted = |c: &str| format!("\"{c}\"");
            let page = format!(
                "---\nmyst:\n  enable_extensions: [substitution]\n  sub_delimiters: [{}, {}]\n  \
                 substitutions:\n    who: me\n---\n\n\
                 {open}{open}who{close}{close} {{{{ who }}}}\n",
                quoted(open),
                quoted(close)
            );
            let files = [
                ("conf.py", "extensions = ['myst_parser']\n"),
                ("a.md", &page),
            ];
            let (workspace, mut state) = scanned(&format!("page_delimiters_{at}"), &files);
            handle_notification(&mut state, workspace.open("a.md", &page));
            let uri = workspace.uri("a.md");

            // When
            let hover = hover_markdown(&mut state, uri.clone(), 8, 3);
            let default = hover_markdown(&mut state, uri.clone(), 8, 12);
            let definition = definition_at(&mut state, uri.clone(), 8, 3);
            let uses = references_at(&mut state, uri, 5, 5, true);

            // Then
            assert_eq!(
                hover.as_deref(),
                Some("**who**\n\n```markdown\nme\n```"),
                "{open}"
            );
            assert_eq!(default, None, "{open}");
            assert!(definition.is_some(), "{open}");
            assert_eq!(uses.map(|it| it.len()), Some(2), "{open}");
        }
    }
}
