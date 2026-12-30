//! Files that start with a byte order mark, open in an editor that sends the
//! mark or takes it off, and closed.

use super::test_support::*;
use lsp_types::{Position, Range};
use serde_json::{Value, json};

/// How the client holds a file that starts with a mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Open, its text with the mark.
    Marked,
    /// Open, its text without the mark.
    Stripped,
    /// Not open.
    Closed,
}

impl Held {
    /// `text`, that of the file without its mark, as the client counts in it.
    fn text(self, text: &str) -> String {
        match self {
            Self::Marked => format!("\u{feff}{text}"),
            Self::Stripped | Self::Closed => text.to_string(),
        }
    }
}

/// A project of `files`, each starting with a mark on the disk and held as it
/// says.
fn marked_project(name: &str, files: &[(&str, &str, Held)]) -> (Workspace, ServerState) {
    let conf = "extensions = ['myst_parser']\n";
    let written = files
        .iter()
        .map(|(file, text, _)| (*file, format!("\u{feff}{text}")));
    let written: Vec<_> = written.collect();
    let mut all = vec![("conf.py", conf)];
    all.extend(written.iter().map(|(file, text)| (*file, text.as_str())));
    let (workspace, mut state) = scanned(name, &all);
    for (file, text, held) in files {
        if *held != Held::Closed {
            handle_notification(&mut state, workspace.open(file, &held.text(text)));
        }
    }
    (workspace, state)
}

/// The column `at` stands at in the first line of `text`.
fn column_of(text: &str, at: &str) -> u32 {
    let found = text.find(at).expect("the text");
    u32::try_from(text[..found].encode_utf16().count()).expect("few")
}

#[test]
fn test_rename_on_the_first_line_leaves_the_mark_alone() {
    let rst = [".. _old:\n\nA\n=\n", ":ref:`old` b\n"];
    let markdown = ["(old)=\n# A\n", "[](#old) b\n"];
    let held = [Held::Marked, Held::Stripped, Held::Closed];
    for [definition, usage] in [rst, markdown] {
        for (defined, used) in held.into_iter().flat_map(|a| held.map(|b| (a, b))) {
            // Given
            let extension = if definition.starts_with('(') {
                "md"
            } else {
                "rst"
            };
            let names = [format!("a.{extension}"), format!("b.{extension}")];
            let files = [
                (names[0].as_str(), definition, defined),
                (names[1].as_str(), usage, used),
            ];
            let (workspace, mut state) = marked_project("mark_rename", &files);
            let case = format!("{extension} {defined:?} {used:?}");

            for (file, text, held) in files.iter().filter(|(.., held)| *held != Held::Closed) {
                // When
                let column = column_of(&held.text(text), "old");
                let uri = workspace.uri(file);
                let prepared = prepare_rename_at(&mut state, uri.clone(), 0, column);
                let edit = rename_at(&mut state, uri, 0, column, "new");

                // Then
                let Ok(Some(lsp_types::PrepareRenameResponse::RangeWithPlaceholder {
                    range, ..
                })) = prepared
                else {
                    panic!("{case}: {prepared:?}");
                };
                assert_eq!(
                    (range.start.character, range.end.character),
                    (column, column + 3)
                );
                let mut changes = edit
                    .expect(&case)
                    .expect("an edit")
                    .changes
                    .expect("changes");
                for (file, text, held) in files {
                    let edits = changes.remove(&workspace.uri(file)).expect("edits");
                    assert_eq!(
                        edited(&held.text(text), edits),
                        held.text(&text.replace("old", "new")),
                        "{case}: {file}"
                    );
                }
            }
        }
    }
}

/// The result of `method` about `file`, with `more` parameters.
fn ask(
    (workspace, state): &mut (Workspace, ServerState),
    method: &str,
    file: &str,
    more: Value,
) -> Value {
    let mut params = json!({ "textDocument": { "uri": workspace.uri(file) } });
    let Value::Object(more) = more else {
        panic!("parameters by name");
    };
    params.as_object_mut().expect("an object").extend(more);
    let request = Request::new(1.into(), format!("textDocument/{method}"), params);
    handle_request(state, request)
        .response_result
        .expect("a result")
}

fn on_first_line(from: u32, to: u32) -> Value {
    json!(Range::new(Position::new(0, from), Position::new(0, to)))
}

#[test]
fn test_every_answer_about_the_first_line_counts_as_the_client_does() {
    for (held, mark) in [(Held::Marked, 1), (Held::Stripped, 0)] {
        // Given
        let files = [
            ("a.rst", ":ref:`old` :nope:`x`\n", held),
            ("b.rst", ".. _old:\n\nA\n=\n", held),
            ("c.rst", ":ref:`o\n", held),
            ("d.md", "[](#old) {nope}`x`\n", held),
        ];
        let mut server = marked_project("mark_answers", &files);
        let at = |column: u32| json!({ "position": Position::new(0, column + mark) });
        let first = |from, to| on_first_line(from + mark, to + mark);

        // When / Then
        for (file, end) in [("a.rst", 10), ("d.md", 8)] {
            let hover = ask(&mut server, "hover", file, at(end - 1));
            assert_eq!(hover["range"], first(0, end), "{file} {held:?}");
            let definition = ask(&mut server, "definition", file, at(end - 1));
            assert_eq!(definition["uri"], json!(server.0.uri("b.rst")));
            assert_eq!(definition["range"]["start"], first(0, 0)["start"]);
        }
        let completion = ask(&mut server, "completion", "c.rst", at(7));
        let items = completion["items"].as_array().expect("items");
        let item = items.iter().find(|item| item["label"] == "old");
        assert_eq!(item.expect("the label")["textEdit"]["range"], first(6, 7));

        let tokens = ask(&mut server, "semanticTokens/full", "a.rst", json!({}));
        assert_eq!(tokens["data"][1], json!(mark), "{tokens}");

        let more = json!({
            "range": on_first_line(12 + mark, 12 + mark),
            "context": { "diagnostics": [] },
        });
        let actions = ask(&mut server, "codeAction", "a.rst", more);
        let uri = server.0.uri("a.rst");
        let edit = &actions[0]["edit"]["changes"][uri.as_str()][0];
        assert_eq!(edit["range"], first(0, 0), "{actions}");
    }
}

#[test]
fn test_a_diagnostic_on_the_first_line_is_placed_behind_the_mark() {
    for (held, mark) in [(Held::Marked, 1), (Held::Stripped, 0)] {
        for (file, text) in [("a.rst", ":nope:`x`\n"), ("a.md", "{nope}`x`\n")] {
            // Given
            let (workspace, mut state) = marked_project("mark_diagnostic", &[(file, text, held)]);

            // When
            let messages = handle_notification(
                &mut state,
                workspace.change(file, 2, &held.text(&format!("b {text}"))),
            );

            // Then
            let shown = published(messages.last().expect("diagnostics"));
            let start = shown.diagnostics[0].range.start;
            assert_eq!(start, Position::new(0, 2 + mark), "{file} {held:?}");
        }
    }
}
