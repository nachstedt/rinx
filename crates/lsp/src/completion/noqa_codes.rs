//! Completing the code a `.. noqa:` names, `% noqa:` in Markdown.

use std::ops::Range;

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Documentation, MarkupContent,
    MarkupKind, TextEdit,
};
use rinx_ast::{DiagnosticCode, SourceFormat};

/// A code being typed in the list of a `noqa:` comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoqaContext {
    /// The characters a completion replaces, as 0-based character indices on
    /// the line: the whole code written.
    pub replace: Range<usize>,
    /// The other codes of the list.
    pub listed: Vec<String>,
}

/// The code the cursor at character index `cursor` on `line` is typing, when
/// `line` is a `noqa:` comment as `format` writes one. In Markdown it may stand in
/// a quote, but whether it is a comment there is for a parse to say.
#[must_use]
pub fn noqa_code_at(line: &str, cursor: usize, format: SourceFormat) -> Option<NoqaContext> {
    let (margin, marker): (&[char], _) = match format {
        SourceFormat::Rst => (&[' ', '\t'], ".."),
        SourceFormat::Markdown => (&[' ', '\t', '>'], "%"),
    };
    let text = line.trim_start_matches(margin).strip_prefix(marker)?;
    if format == SourceFormat::Rst && !text.starts_with([' ', '\t']) {
        return None;
    }
    let codes = text.trim_start().strip_prefix("noqa:")?;
    let chars: Vec<char> = line.chars().collect();
    let first = chars.len() - codes.chars().count();
    if !(first..=chars.len()).contains(&cursor) {
        return None;
    }
    let is_separator = |c: &char| matches!(c, ',' | ' ' | '\t');
    let start = chars[first..cursor]
        .iter()
        .rposition(is_separator)
        .map_or(first, |at| first + at + 1);
    let end = chars[cursor..]
        .iter()
        .position(is_separator)
        .map_or(chars.len(), |at| cursor + at);
    let others = [&chars[first..start], &chars[end..]];
    let listed = others
        .iter()
        .flat_map(|part| part.split(is_separator))
        .filter(|code| !code.is_empty())
        .map(|code| code.iter().collect())
        .collect();
    Some(NoqaContext {
        replace: start..end,
        listed,
    })
}

/// The items completing the code `context` with every one its list does not
/// hold yet, each written over `range`.
#[must_use]
pub fn noqa_code_items(context: &NoqaContext, range: lsp_types::Range) -> Vec<CompletionItem> {
    DiagnosticCode::ALL
        .iter()
        .filter(|code| context.listed.iter().all(|listed| listed != code.as_str()))
        .map(|code| CompletionItem {
            label: code.as_str().to_string(),
            kind: Some(CompletionItemKind::CONSTANT),
            documentation: Some(Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value: code.description().trim().to_string(),
            })),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: code.as_str().to_string(),
            })),
            ..CompletionItem::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_noqa_code_at_finds_the_code_under_the_cursor_in_either_format() {
        // Given
        let context = |replace, listed: &[&str]| {
            Some(NoqaContext {
                replace,
                listed: listed.iter().map(ToString::to_string).collect(),
            })
        };
        let rst = SourceFormat::Rst;
        let markdown = SourceFormat::Markdown;
        let cases = [
            (".. noqa: ", 9, rst, context(9..9, &[])),
            (".. noqa: a.b, c", 12, rst, context(9..12, &["c"])),
            ("% noqa: a.b, c", 13, markdown, context(13..14, &["a.b"])),
            ("> %noqa:", 8, markdown, context(8..8, &[])),
            ("% noqa: ", 8, rst, None),
            (".. noqa: ", 9, markdown, None),
            (".. noqa: ", 4, rst, None),
            (".. note: ", 9, rst, None),
        ];

        for (line, cursor, format, expected) in cases {
            // When / Then
            assert_eq!(noqa_code_at(line, cursor, format), expected, "{line:?}");
        }
    }

    #[test]
    fn test_noqa_code_items_leave_out_the_codes_listed() {
        // Given
        let listed = DiagnosticCode::ALL[0].as_str();
        let context = NoqaContext {
            replace: 0..0,
            listed: vec![listed.to_string()],
        };

        // When
        let items = noqa_code_items(&context, lsp_types::Range::default());

        // Then
        assert_eq!(items.len(), DiagnosticCode::ALL.len() - 1);
        assert!(items.iter().all(|item| item.label != listed));
    }
}
