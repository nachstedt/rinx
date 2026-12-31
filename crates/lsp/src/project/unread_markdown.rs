//! Saying in `conf.py` that a project's Markdown is not read.
//!
//! A project without MyST-Parser may well have a README, so this is said only
//! where the author seems to expect more: `conf.py` names the parser where rinx,
//! which does not run it, cannot tell whether the project uses it; or there is
//! nothing but Markdown.

use rinx_ast::{Diagnostic, DiagnosticCode};
use rinx_pyconf::{
    BoundValue, ModuleReading, PartialValue, TokenKind, ValueKind, read_module, tokenize,
};

use super::known_items::known_items;
use super::myst_conf::{MARKDOWN_EXTENSIONS, MYST_PARSER};
use super::sphinx_conf::{lists_all_extensions, to_span};

/// What the project of a `conf.py` came to that does not read Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Found {
    /// How many Markdown files it has and does not exclude.
    pub unread: usize,
    /// Whether it has any document.
    pub has_documents: bool,
    /// Whether `conf.py` was run, so that its `extensions` are known.
    pub is_run: bool,
}

/// The finding that the Markdown `found` by the project of the `conf.py` with
/// `text` is not read, unless nobody would expect it to be.
pub(super) fn unread_markdown(text: &str, found: Found) -> Option<Diagnostic> {
    if found.unread == 0 {
        return None;
    }
    let module = read_module(text);
    // Then the suffix is what is reported.
    if names_suffix(&module) {
        return None;
    }
    let extensions = module.binding("extensions");
    let is_known = found.is_run || lists_all_extensions(&module);
    let names_parser = || {
        let tokens = tokenize(text).tokens;
        tokens.iter().any(|token| match &token.kind {
            TokenKind::Str(text) => MARKDOWN_EXTENSIONS.contains(&text.as_str()),
            _ => false,
        })
    };
    let is_expected = if found.has_documents {
        !is_known && names_parser()
    } else {
        // Not every `conf.py` is Sphinx's.
        extensions.is_some() || names_parser()
    };
    if !is_expected {
        return None;
    }
    let files = match found.unread {
        1 => "1 `.md` file is".to_string(),
        count => format!("{count} `.md` files are"),
    };
    let (code, reason) = if is_known {
        (
            DiagnosticCode::ConfInvalidValue,
            format!("`extensions` does not list `{MYST_PARSER}`"),
        )
    } else {
        (
            DiagnosticCode::ConfUnreadSetting,
            format!(
                "rinx did not see `{MYST_PARSER}` in `extensions`, not all of which it can \
                 read"
            ),
        )
    };
    let message = format!("{files} not read, since {reason}");
    Some(match extensions {
        Some(binding) => Diagnostic::new(code, message, to_span(binding.target)),
        None => Diagnostic::without_span(code, message),
    })
}

/// Whether `source_suffix` in `module` has an entry for `.md`.
fn names_suffix(module: &ModuleReading) -> bool {
    let is_markdown = |value: &rinx_pyconf::Value| value.as_str() == Some(".md");
    let value = match module.binding("source_suffix").map(|it| &it.value) {
        Some(BoundValue::Literal(value)) => value,
        Some(BoundValue::Partial { value, .. }) => {
            return match value {
                PartialValue::Dict(dict) => dict.entries.iter().any(|(it, _)| is_markdown(it)),
                PartialValue::Sequence(_) => known_items(module, None, "source_suffix")
                    .is_some_and(|known| known.values.iter().any(is_markdown)),
            };
        }
        _ => return false,
    };
    match &value.kind {
        ValueKind::Dict(entries) => entries.iter().any(|(suffix, _)| is_markdown(suffix)),
        ValueKind::List(items) | ValueKind::Tuple(items) => items.iter().any(is_markdown),
        _ => is_markdown(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code and the line of what is said of `conf.py` with `text`.
    fn said(text: &str, has_documents: bool, is_run: bool) -> Option<(&'static str, u32)> {
        let found = Found {
            unread: 2,
            has_documents,
            is_run,
        };
        let finding = unread_markdown(text, found)?;
        let line = finding.span.map_or(0, |span| span.start.line);
        Some((finding.code.as_str(), line))
    }

    #[test]
    fn test_a_parser_that_may_be_used_is_said_not_to_be_seen() {
        // Given
        let unread = Some(("conf.unread-setting", 2));
        let cases = [
            (
                "\nextensions = []\nextensions.append('myst_parser')\n",
                unread,
            ),
            ("\nextensions = [*base, f('myst_nb')]\n", unread),
            ("\nextensions = base + f('myst_parser')\n", unread),
            (
                "\nextensions = base + ['sphinx.ext.math']  # 'myst_parser'\n",
                None,
            ),
            (
                "\nextensions = ['sphinx.ext.math']\nx = 'myst_parser'\n",
                None,
            ),
            ("project = 'P'\n", None),
        ];

        for (text, expected) in cases {
            // When / Then
            assert_eq!(said(text, true, false), expected, "{text}");
            assert_eq!(said(text, true, true), None, "{text}");
        }
    }

    #[test]
    fn test_a_project_of_markdown_alone_is_told_why_it_is_empty() {
        // Given
        let cases = [
            ("extensions = []\n", Some(("conf.invalid-value", 1))),
            ("extensions = found()\n", Some(("conf.unread-setting", 1))),
            (
                "from x import *\ny = 'myst_parser'\n",
                Some(("conf.unread-setting", 0)),
            ),
            // Reported for the suffix.
            (
                "extensions = []\nsource_suffix = {'.md': 'markdown'}\n",
                None,
            ),
            (
                "extensions = []\nsource_suffix = {'.md': 'markdown', '.x': f()}\n",
                None,
            ),
            ("extensions = []\nsource_suffix = ['.md']\n", None),
            ("extensions = []\nsource_suffix = ['.md', X]\n", None),
            ("extensions = [X]\n", Some(("conf.unread-setting", 1))),
            ("extensions = []\nsource_suffix = '.md'\n", None),
            // The settings of some program.
            ("DEBUG = True\n", None),
        ];

        for (text, expected) in cases {
            // When / Then
            assert_eq!(said(text, false, false), expected, "{text}");
        }
    }

    #[test]
    fn test_the_files_are_counted() {
        // Given
        let message = |unread| {
            let found = Found {
                unread,
                has_documents: false,
                is_run: false,
            };
            unread_markdown("extensions = []\n", found).map(|finding| finding.message)
        };

        // When / Then
        let reason = "not read, since `extensions` does not list `myst_parser`";
        assert_eq!(message(0), None);
        assert_eq!(message(1), Some(format!("1 `.md` file is {reason}")));
        assert_eq!(message(3), Some(format!("3 `.md` files are {reason}")));
    }
}
