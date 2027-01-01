//! Markdown in projects without a manifest: which files are documents, how
//! they are read, and that nothing is said about the others.

use super::test_support::*;
use crate::project::is_conf;
use lsp_types::{DiagnosticSeverity, FileChangeType, FileEvent};
use std::path::Path;

/// A `conf.py` with MyST-Parser and the settings `text`.
fn conf(text: &str) -> String {
    format!("extensions = ['myst_parser']\n{text}")
}

/// A page with a mistake that is one whatever the project says.
const WRONG: &str = "# Title\n\n{nosuch}`x`\n";

/// The codes last published for the open file `file` of `workspace`.
fn shown(workspace: &Workspace, state: &mut ServerState, file: &str) -> Vec<String> {
    let text = std::fs::read_to_string(workspace.root.join(file)).expect("a file");
    let mut messages = handle_notification(state, workspace.open(file, &text));
    messages.extend(render_all(state));
    workspace.codes_for(&messages, file).unwrap_or_default()
}

#[test]
fn test_markdown_is_read_by_what_conf_py_says() {
    // Given
    let page = "# Title\n\n## Part one\n\nTerm\n: Text\n\n[a](#part-one) [b](other.txt) \
        [c](page.md) [d](none.txt)\n";
    let settings = conf("myst_heading_anchors = 2\nmyst_enable_extensions = {'deflist'}\n");
    let toctree = "# Home\n\n```{toctree}\npage\nindex\n```\n";
    let files = [
        ("conf.py", &*settings),
        ("index.md", toctree),
        ("page.md", page),
        ("other.txt", "text"),
    ];
    let (workspace, mut state) = scanned("markdown_conf", &files);

    // When — `other.txt` is on the disk, which is all it takes
    let found = shown(&workspace, &mut state, "page.md");

    // Then
    assert_eq!(found, ["link.broken-markdown"]);
}

#[test]
fn test_markdown_outside_every_project_shows_nothing() {
    // Given
    let myst = conf("exclude_patterns = ['drafts']\n");
    let files = [
        ("README.md", WRONG),
        ("node_modules/a/README.md", WRONG),
        (".venv/CHANGELOG.md", WRONG),
        ("rst/conf.py", ""),
        ("rst/README.md", WRONG),
        ("docs/conf.py", &*myst),
        ("docs/index.md", WRONG),
        ("docs/drafts/a.md", WRONG),
        ("notes.rst", ":nosuch:`x`\n"),
    ];
    let (workspace, mut state) = scanned("markdown_outside", &files);

    for (file, _) in files
        .into_iter()
        .filter(|(name, _)| !is_conf(Path::new(name)))
    {
        // When
        let found = shown(&workspace, &mut state, file);

        // Then
        let is_checked = matches!(file, "docs/index.md" | "notes.rst");
        assert_eq!(!found.is_empty(), is_checked, "{file}: {found:?}");
    }
}

#[test]
fn test_a_markdown_file_opened_by_itself_shows_nothing() {
    // Given — no folder, and a name that only the client knows for Markdown
    let workspace = Workspace::new("markdown_alone", &[("a.md", WRONG)]);
    let mut state = ServerState::new(PositionEncoding::Utf16);
    let open = |name: &str, language: &str| {
        let mut notification = workspace.open(name, "Title\n==\n\n:nosuch:`x`\n");
        notification.params["textDocument"]["languageId"] = language.into();
        notification
    };

    // When
    let named = shown(&workspace, &mut state, "a.md");
    let by_language = handle_notification(&mut state, open("a.markdown", "markdown"));
    let rst = handle_notification(&mut state, open("a.txt", "restructuredtext"));

    // Then
    assert_eq!(named, Vec::<String>::new());
    assert_eq!(
        workspace
            .codes_for(&by_language, "a.markdown")
            .unwrap_or_default(),
        Vec::<String>::new()
    );
    assert!(
        !workspace
            .codes_for(&rst, "a.txt")
            .expect("codes")
            .is_empty()
    );
}

#[test]
fn test_a_markdown_file_that_a_document_includes_shows_what_that_finds() {
    // Given
    let index = "# Home\n\n```{include} ../README.md\n```\n";
    let settings = conf("");
    let files = [
        ("MODULE.bazel", ""),
        ("README.md", WRONG),
        ("docs/conf.py", &*settings),
        ("docs/index.md", index),
    ];
    let (workspace, mut state) = scanned("markdown_included", &files);
    shown(&workspace, &mut state, "docs/index.md");

    // When
    let found = shown(&workspace, &mut state, "README.md");

    // Then
    assert_eq!(found, ["interpreted.unknown-role"]);
}

#[test]
fn test_two_files_of_one_document_are_an_error_on_both() {
    // Given — one pair in two formats, one in one
    let settings = conf("source_suffix = ['.rst', '.txt', '.md']\n");
    let page = ":orphan:\n\nTitle\n=====\n";
    let files = [
        ("conf.py", &*settings),
        ("a.rst", page),
        ("a.txt", page),
        ("b.txt", page),
        ("b.md", "---\norphan: true\n---\n# Title\n"),
        ("c.txt", page),
    ];
    let (workspace, mut state) = scanned("markdown_pairs", &files);

    for (file, other) in [
        ("a.rst", "a.txt"),
        ("a.txt", "a.rst"),
        ("b.txt", "b.md"),
        ("b.md", "b.txt"),
    ] {
        // When
        let text = std::fs::read_to_string(workspace.root.join(file)).expect("a file");
        let mut messages = handle_notification(&mut state, workspace.open(file, &text));
        messages.extend(render_all(&mut state));

        // Then
        let last = messages.iter().rev().map(published);
        let last = last
            .into_iter()
            .find(|params| params.uri == workspace.uri(file))
            .expect("diagnostics");
        let [failure] = &last.diagnostics[..] else {
            panic!("one failure on {file}: {:?}", last.diagnostics);
        };
        assert_eq!(failure.severity, Some(DiagnosticSeverity::ERROR));
        assert!(
            failure
                .message
                .starts_with(&format!("Documents '{file}' and '{other}' would")),
            "{}",
            failure.message
        );
    }
    assert_eq!(shown(&workspace, &mut state, "c.txt"), Vec::<String>::new());
}

#[test]
fn test_a_second_file_that_comes_or_goes_is_noticed() {
    // Given
    let settings = conf("");
    let page = ":orphan:\n\nTitle\n=====\n";
    let files = [("conf.py", &*settings), ("a.rst", page)];
    let (workspace, mut state) = scanned("markdown_second_file", &files);
    shown(&workspace, &mut state, "a.rst");
    let mut change = |typ| {
        let event = FileEvent::new(workspace.uri("a.md"), typ);
        let mut messages = state.on_watched_files(&[event]);
        messages.extend(render_all(&mut state));
        workspace.codes_for(&messages, "a.rst")
    };

    // When
    workspace.write("a.md", "# Title\n");
    let two = change(FileChangeType::CREATED);
    std::fs::remove_file(workspace.root.join("a.md")).expect("removed");
    let one = change(FileChangeType::DELETED);

    // Then
    assert_eq!(two, Some(vec!["document.duplicate-name".to_string()]));
    assert_eq!(one, Some(Vec::new()));
}

#[test]
fn test_a_second_file_of_another_suffix_is_noticed_in_one_format_too() {
    // Given
    let settings = conf("source_suffix = ['.rst', '.txt', '.md']\n");
    let page = ":orphan:\n\nTitle\n=====\n";
    let files = [("conf.py", &*settings), ("a.rst", page)];
    let (workspace, mut state) = scanned("second_suffix", &files);
    shown(&workspace, &mut state, "a.rst");

    // When
    workspace.write("a.txt", page);
    let event = FileEvent::new(workspace.uri("a.txt"), FileChangeType::CREATED);
    let mut messages = state.on_watched_files(&[event]);
    messages.extend(render_all(&mut state));

    // Then
    let codes = workspace.codes_for(&messages, "a.rst");
    assert_eq!(codes, Some(vec!["document.duplicate-name".to_string()]));
}

#[test]
fn test_a_document_beside_its_double_is_not_called_an_orphan() {
    // Given
    let settings = conf("");
    let index = "# Home\n\n```{toctree}\na\n```\n";
    let files = [
        ("conf.py", &*settings),
        ("index.md", index),
        ("a.md", "# A\n"),
    ];
    let (workspace, mut state) = scanned("double_orphan", &files);
    assert_eq!(shown(&workspace, &mut state, "a.md"), Vec::<String>::new());

    // When
    workspace.write("a.rst", "A\n=\n");
    let event = FileEvent::new(workspace.uri("a.rst"), FileChangeType::CREATED);
    let mut messages = state.on_watched_files(&[event]);
    messages.extend(render_all(&mut state));

    // Then
    let codes = workspace.codes_for(&messages, "a.md");
    assert_eq!(codes, Some(vec!["document.duplicate-name".to_string()]));
}
