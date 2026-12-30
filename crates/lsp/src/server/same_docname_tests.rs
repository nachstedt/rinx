//! Files that are one document under two suffixes: which of them the project
//! takes when one goes, whatever the editor has open.

use super::completion_tests::{completion, list};
use super::preview_tests::preview;
use super::test_support::*;
use crate::preview::PreviewResult;
use lsp_types::FileChangeType;

/// How the editor holds a file.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Closed,
    /// Open, with text that is not saved.
    Open,
    /// Open, and closed before its deletion is reported, as in VS Code.
    ClosedFirst,
    /// Open, and closed after its deletion is reported.
    ClosedLater,
}

const INDEX: &str =
    ".. _home:\n\nHome\n====\n\n.. toctree::\n\n   a\n   other\n\n:ref:`here`\n:ref:`\n";

/// The text of `file`, which defines `here` and refers to `home`.
fn page(file: &str, title: &str) -> String {
    if has_suffix(file, "md") {
        format!("(here)=\n# {title}\n\n{{ref}}`home`\n")
    } else {
        format!(".. _here:\n\n{title}\n=====\n\n:ref:`home`\n")
    }
}

fn has_suffix(file: &str, suffix: &str) -> bool {
    std::path::Path::new(file).extension() == Some(suffix.as_ref())
}

/// A scanned project with the pages `files`, and `index.rst` open.
fn project_of(name: &str, files: &[&str]) -> (Workspace, ServerState) {
    let conf = "extensions = ['myst_parser']\nsource_suffix = ['.rst', '.txt', '.md']\n";
    let workspace = Workspace::new(name, &[("conf.py", conf), ("index.rst", INDEX)]);
    for file in files {
        workspace.write(file, &page(file, "Saved"));
    }
    let (mut state, _) = workspace.server(false);
    state.on_scan_event(workspace.scanned());
    handle_notification(&mut state, workspace.open("index.rst", INDEX));
    render_all(&mut state);
    (workspace, state)
}

/// Checks that `file` is the only file of its document: what the project
/// indexes, completes and leads to, and — when it is open — that it is
/// rendered as the project's and shows no error.
fn assert_is_the_document(
    workspace: &Workspace,
    state: &mut ServerState,
    file: &str,
    title: Option<&str>,
    case: &str,
) {
    let documents: Vec<_> = project(state, 0)
        .documents()
        .map(|(_, path)| path.to_path_buf())
        .collect();
    let expected = [workspace.root.join(file), workspace.root.join("index.rst")];
    assert_eq!(documents, expected, "{case}");

    let index = workspace.uri("index.rst");
    let place = definition_at(state, index.clone(), 10, 7).expect("a definition");
    assert!(
        serde_json::to_string(&place)
            .expect("JSON")
            .contains(workspace.uri(file).as_str()),
        "{case}: {place:?}"
    );
    let response = handle_request(state, completion(index, 11, 6));
    let completed = list(&response).expect("a completion").items;
    assert!(completed.iter().any(|it| it.label == "here"), "{case}");

    let Some(title) = title else { return };
    let response = handle_request(state, preview(workspace.uri(file)));
    let result = response.response_result.expect("a preview");
    let page: PreviewResult = serde_json::from_value(result).expect("a page");
    assert!(page.html.contains(title), "{case}");
    assert!(page.html.contains("index.html#home"), "{case}");
    let shown = state.graph.diagnostics_for(&workspace.uri(file));
    assert!(shown.is_empty(), "{case}: {shown:?}");
}

/// Each file of a pair that may go, with the one that stays: in two formats,
/// and in one, where only one of them was in the index.
const PAIRS: [(&str, &str); 4] = [
    ("a.md", "a.rst"),
    ("a.rst", "a.md"),
    ("a.rst", "a.txt"),
    ("a.txt", "a.rst"),
];

/// Opens, as `held` says, `file` with unsaved text titled `Typed`.
fn hold(workspace: &Workspace, state: &mut ServerState, file: &str, held: Held) {
    if held != Held::Closed {
        handle_notification(state, workspace.open(file, &page(file, "Typed")));
        render_all(state);
    }
}

/// Lets each file of each pair go by `leave`, which returns what the editor
/// reports, and checks that the other takes over.
fn assert_takes_over(
    name: &str,
    leave: impl Fn(&Workspace, &str) -> Vec<(&'static str, FileChangeType)>,
) {
    for (gone, stays) in PAIRS {
        for held in [
            Held::Closed,
            Held::Open,
            Held::ClosedFirst,
            Held::ClosedLater,
        ] {
            for other in [Held::Closed, Held::Open] {
                // Given
                let case = format!("{gone} ({held:?}) goes, {stays} ({other:?}) stays");
                let (workspace, mut state) = project_of(name, &[gone, stays]);
                hold(&workspace, &mut state, stays, other);
                hold(&workspace, &mut state, gone, held);

                // When
                let mut changes = leave(&workspace, gone);
                changes.push((gone, FileChangeType::DELETED));
                if held == Held::ClosedFirst {
                    handle_notification(&mut state, workspace.close(gone));
                }
                handle_notification(&mut state, workspace.watched(&changes));
                if held == Held::ClosedLater {
                    handle_notification(&mut state, workspace.close(gone));
                }
                render_all(&mut state);

                // Then
                let title = (other == Held::Open).then_some("Typed");
                let left: Vec<_> = changes.iter().filter(|(file, _)| *file != gone).collect();
                for (file, _) in left {
                    let path = workspace.root.join(file);
                    let doc_path = project(&mut state, 0).doc_path_of(&path);
                    let doc_path = doc_path.expect("the new name is a document");
                    assert_eq!(project(&mut state, 0).path_of(&doc_path), path, "{case}");
                    project(&mut state, 0).forget(&doc_path);
                }
                assert_is_the_document(&workspace, &mut state, stays, title, &case);
            }
        }
    }
}

#[test]
fn test_a_file_takes_over_when_the_other_is_deleted() {
    assert_takes_over("same_docname_deleted", |workspace, gone| {
        workspace.remove(gone);
        Vec::new()
    });
}

#[test]
fn test_a_file_takes_over_when_the_other_is_renamed() {
    assert_takes_over("same_docname_renamed", |workspace, gone| {
        let new = if has_suffix(gone, "md") {
            "other.md"
        } else {
            "other.rst"
        };
        workspace.rename(gone, new);
        // Without the label, which would be defined twice.
        workspace.write(new, "Other\n=====\n");
        vec![(new, FileChangeType::CREATED)]
    });
}

#[test]
fn test_a_file_takes_over_when_the_deleted_one_is_closed_unreported() {
    for (gone, stays) in PAIRS {
        // Given — a client that watches no files
        let (workspace, mut state) = project_of("same_docname_unwatched", &[gone, stays]);
        hold(&workspace, &mut state, stays, Held::Open);
        hold(&workspace, &mut state, gone, Held::Open);

        // When
        workspace.remove(gone);
        handle_notification(&mut state, workspace.close(gone));
        render_all(&mut state);

        // Then
        assert_is_the_document(&workspace, &mut state, stays, Some("Typed"), gone);
    }
}

#[test]
fn test_the_first_by_name_is_the_document_again_when_it_comes_back() {
    // Given — `a.txt` open, and `a.rst` gone
    let (workspace, mut state) = project_of("same_docname_back", &["a.txt"]);
    hold(&workspace, &mut state, "a.txt", Held::Open);

    // When
    workspace.write("a.rst", &page("a.rst", "Saved"));
    let created = workspace.watched(&[("a.rst", FileChangeType::CREATED)]);
    handle_notification(&mut state, created);
    render_all(&mut state);

    // Then
    let shown = state.graph.diagnostics_for(&workspace.uri("a.txt"));
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_is_the_document(&workspace, &mut state, "a.rst", None, "a.rst is back");
}

#[test]
fn test_a_file_deleted_during_the_scan_is_not_brought_back() {
    for (gone, stays) in PAIRS {
        // Given
        let (workspace, _) = project_of("same_docname_scan", &[gone, stays]);
        let (mut state, _) = workspace.server(false);
        handle_notification(&mut state, workspace.open("index.rst", INDEX));
        let scanned = workspace.scanned();

        // When
        workspace.remove(gone);
        let deleted = workspace.watched(&[(gone, FileChangeType::DELETED)]);
        handle_notification(&mut state, deleted.clone());
        state.on_scan_event(scanned);
        handle_notification(&mut state, deleted);

        // Then
        assert_is_the_document(&workspace, &mut state, stays, None, gone);
    }
}

#[test]
fn test_an_unsaved_file_takes_over_when_the_saved_one_is_deleted() {
    for (gone, stays) in PAIRS {
        // Given — `stays` is only in the editor
        let (workspace, mut state) = project_of("same_docname_unsaved", &[gone]);
        hold(&workspace, &mut state, stays, Held::Open);

        // When
        workspace.remove(gone);
        let deleted = workspace.watched(&[(gone, FileChangeType::DELETED)]);
        handle_notification(&mut state, deleted);
        render_all(&mut state);

        // Then
        assert_is_the_document(&workspace, &mut state, stays, Some("Typed"), gone);
    }
}

#[test]
fn test_the_open_file_takes_over_when_both_are_deleted() {
    for (gone, stays) in PAIRS {
        // Given
        let (workspace, mut state) = project_of("same_docname_both", &[gone, stays]);
        hold(&workspace, &mut state, stays, Held::Open);

        // When
        workspace.remove(gone);
        workspace.remove(stays);
        let deleted = workspace.watched(&[
            (gone, FileChangeType::DELETED),
            (stays, FileChangeType::DELETED),
        ]);
        handle_notification(&mut state, deleted);
        render_all(&mut state);

        // Then
        assert_is_the_document(&workspace, &mut state, stays, Some("Typed"), gone);
    }
}

#[test]
fn test_editing_one_file_keeps_what_rendering_the_other_found() {
    for (edited, other) in PAIRS {
        // Given — a link in `other` that only rendering finds broken
        let (workspace, mut state) = project_of("same_docname_edited", &[edited, other]);
        let broken = page(other, "Typed").replace("`home`", "`nowhere`");
        handle_notification(&mut state, workspace.open(other, &broken));
        hold(&workspace, &mut state, edited, Held::Open);
        let before = state.graph.diagnostics_for(&workspace.uri(other));

        // When
        let change = workspace.change(edited, 2, &page(edited, "Again"));
        handle_notification(&mut state, change);

        // Then
        let after = state.graph.diagnostics_for(&workspace.uri(other));
        assert!(!before.is_empty(), "{other}");
        assert_eq!(after, before, "{other}");
    }
}

#[test]
fn test_an_unsaved_file_takes_over_when_the_other_unsaved_one_is_closed() {
    for (gone, stays) in PAIRS {
        // Given — neither file is on the disk
        let (workspace, mut state) = project_of("same_docname_neither", &[]);
        hold(&workspace, &mut state, stays, Held::Open);
        hold(&workspace, &mut state, gone, Held::Open);

        // When
        handle_notification(&mut state, workspace.close(gone));
        render_all(&mut state);

        // Then
        assert_is_the_document(&workspace, &mut state, stays, Some("Typed"), gone);
    }
}
