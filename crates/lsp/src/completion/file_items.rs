//! The items completing the path of a file, as a directive's argument, an
//! option or a link of Markdown names one: what is in the directory typed so
//! far.

use lsp_types::{CompletionItem, CompletionItemKind, CompletionTextEdit, Range, TextEdit};

/// The items completing the path `typed`, each written over `range`: every file
/// and directory in its directory, which `files` lists by what of `typed` names
/// it, a directory with a `/` behind its name.
#[must_use]
pub fn file_items(
    typed: &str,
    range: Range,
    files: &dyn Fn(&str) -> Vec<String>,
) -> Vec<CompletionItem> {
    let directory = typed.rfind('/').map_or("", |at| &typed[..=at]);
    files(directory)
        .into_iter()
        .map(|name| {
            let path = format!("{directory}{name}");
            CompletionItem {
                label: path.clone(),
                kind: Some(if name.ends_with('/') {
                    CompletionItemKind::FOLDER
                } else {
                    CompletionItemKind::FILE
                }),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range,
                    new_text: path,
                })),
                ..CompletionItem::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_items_list_the_directory_typed_so_far() {
        // Given
        let files = |directory: &str| match directory {
            "img/" => vec!["a.png".to_string(), "old/".to_string()],
            _ => vec!["img/".to_string()],
        };
        let paths = |typed: &str| -> Vec<(String, Option<CompletionItemKind>)> {
            file_items(typed, Range::default(), &files)
                .into_iter()
                .map(|item| (item.label, item.kind))
                .collect()
        };
        let folder = Some(CompletionItemKind::FOLDER);

        // When / Then
        assert_eq!(paths("im"), [("img/".to_string(), folder)]);
        assert_eq!(
            paths("img/a"),
            [
                ("img/a.png".to_string(), Some(CompletionItemKind::FILE)),
                ("img/old/".to_string(), folder)
            ]
        );
    }
}
