//! The items that only Markdown has: substitutions, languages, the schemes of a
//! link, and how a role is written.

use std::ops::Range;

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, InsertTextFormat, TextEdit,
};
use rinx_parser::MystConfig;

use super::destination::SCHEMES;
use crate::completion::directive_items::TextFormat;

/// How many characters of a substitution's value its item shows.
const SHOWN_VALUE: usize = 80;

/// The name of a substitution being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubstitutionContext {
    /// What is typed of the name.
    pub typed: String,
    /// The characters a completion replaces.
    pub replace: Range<usize>,
    /// Whether a blank stands before the name.
    pub is_spaced: bool,
    /// What is to follow the name, if it is not there.
    pub closing: String,
}

impl SubstitutionContext {
    /// What completing `name` writes.
    fn insertion(&self, name: &str) -> String {
        let is_bare = !self.is_spaced && self.typed.is_empty() && !self.closing.is_empty();
        let before = if is_bare { " " } else { "" };
        let after = if self.is_spaced || is_bare { " " } else { "" };
        if self.closing.is_empty() {
            name.to_string()
        } else {
            format!("{before}{name}{after}{}", self.closing)
        }
    }
}

/// The item labelled `label` that writes `new_text` over `range`.
fn plain_item(
    label: &str,
    kind: CompletionItemKind,
    detail: Option<String>,
    range: lsp_types::Range,
    new_text: String,
) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(kind),
        detail,
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range, new_text })),
        ..CompletionItem::default()
    }
}

/// What stands for the value of a substitution that is not known.
const UNREAD_VALUE: &str = "computed in conf.py";

/// The items completing `context` with the names `config` has, each with its
/// value, as a page shows it, if that is known.
#[must_use]
pub fn substitution_items(
    context: &SubstitutionContext,
    config: &MystConfig,
    range: lsp_types::Range,
) -> Vec<CompletionItem> {
    let known = config.substitutions.iter().map(|(name, value)| {
        let value = value.to_python_text();
        (name, value.map(|value| shortened(&value)))
    });
    let unread = config.unread_substitutions.names.iter();
    let unread = unread
        .filter(|name| !config.substitutions.contains_key(*name))
        .map(|name| (name, Some(UNREAD_VALUE.to_string())));
    known
        .chain(unread)
        .map(|(name, value)| {
            let insertion = context.insertion(name);
            plain_item(name, CompletionItemKind::VARIABLE, value, range, insertion)
        })
        .collect()
}

/// `value` on one line of at most [`SHOWN_VALUE`] characters.
fn shortened(value: &str) -> String {
    let mut words = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = words.char_indices().nth(SHOWN_VALUE) {
        words.truncate(end);
        words.push('…');
    }
    words
}

/// The items completing the language behind a fence.
#[must_use]
pub fn language_items(range: lsp_types::Range) -> Vec<CompletionItem> {
    rinx_renderer::highlighted_languages()
        .into_iter()
        .map(|name| plain_item(&name, CompletionItemKind::VALUE, None, range, name.clone()))
        .collect()
}

/// The items completing the scheme of a link in angle brackets of which `typed`
/// is written. Any other word there may be the start of HTML.
#[must_use]
pub fn scheme_items(typed: &str, range: lsp_types::Range) -> Vec<CompletionItem> {
    SCHEMES
        .iter()
        .filter(|(scheme, _)| scheme.starts_with(typed))
        .map(|(scheme, doc)| {
            let detail = Some((*doc).to_string());
            let kind = CompletionItemKind::KEYWORD;
            plain_item(scheme, kind, detail, range, (*scheme).to_string())
        })
        .collect()
}

/// What completing the role name `name` writes in Markdown: the name, then,
/// unless they are written already, the `}` and the opening backtick, and as a
/// snippet the closing one behind a tab stop.
#[must_use]
pub fn markdown_role_insertion(
    name: &str,
    closed: bool,
    format: TextFormat,
) -> (String, InsertTextFormat) {
    match (closed, format) {
        (true, _) => (name.to_string(), InsertTextFormat::PLAIN_TEXT),
        (false, TextFormat::Plain) => (format!("{name}}}`"), InsertTextFormat::PLAIN_TEXT),
        (false, TextFormat::Snippet) => (format!("{name}}}`$1`$0"), InsertTextFormat::SNIPPET),
    }
}

#[cfg(test)]
mod tests {
    use rinx_parser::load_parser_config;

    use super::*;

    #[test]
    fn test_a_substitution_is_closed_and_spaced_as_it_was_opened() {
        // Given
        let cases = [
            ("", false, "}}", " a }}"),
            ("a", false, "}}", "a}}"),
            ("", true, "}}", "a }}"),
            ("", true, "", "a"),
        ];

        for (typed, is_spaced, closing, expected) in cases {
            // When
            let context = SubstitutionContext {
                typed: typed.to_string(),
                replace: 0..0,
                is_spaced,
                closing: closing.to_string(),
            };

            // Then
            assert_eq!(context.insertion("a"), expected);
        }
    }

    #[test]
    fn test_substitution_items_show_their_values() {
        // Given
        let long = "x".repeat(100);
        let table = format!("[myst.substitutions]\na = \"b\\nc\"\nn = [1, true]\nz = \"{long}\"\n");
        let mut config = load_parser_config(&table).expect("a valid configuration");
        let unread = ["a", "v"].map(str::to_string);
        config.myst.unread_substitutions.names = unread.into();
        let context = SubstitutionContext {
            typed: String::new(),
            replace: 0..0,
            is_spaced: true,
            closing: String::new(),
        };

        // When
        let items = substitution_items(&context, &config.myst, lsp_types::Range::default());

        // Then
        let shown: Vec<_> = items.iter().map(|it| it.detail.as_deref()).collect();
        let cut = "x".repeat(SHOWN_VALUE) + "…";
        assert_eq!(
            shown,
            [
                Some("b c"),
                Some("[1, True]"),
                Some(cut.as_str()),
                Some("computed in conf.py")
            ]
        );
    }

    #[test]
    fn test_language_items_hold_what_the_highlighter_knows() {
        // When
        let items = language_items(lsp_types::Range::default());

        // Then
        for name in ["python", "py3", "rust", "c++"] {
            assert!(items.iter().any(|item| item.label == name), "{name}");
        }
    }

    #[test]
    fn test_scheme_items_are_those_that_lead_into_the_project() {
        // Given
        let labels = |typed: &str| -> Vec<String> {
            let items = scheme_items(typed, lsp_types::Range::default());
            items.into_iter().map(|item| item.label).collect()
        };

        // When / Then
        assert_eq!(labels(""), ["project:", "path:", "inv:"]);
        assert_eq!(labels("p"), ["project:", "path:"]);
        assert!(labels("div").is_empty());
    }

    #[test]
    fn test_a_role_is_written_with_what_it_still_needs() {
        // When / Then
        let written = |closed, format| markdown_role_insertion("ref", closed, format).0;
        assert_eq!(written(true, TextFormat::Snippet), "ref");
        assert_eq!(written(false, TextFormat::Plain), "ref}`");
        assert_eq!(written(false, TextFormat::Snippet), "ref}`$1`$0");
    }
}
