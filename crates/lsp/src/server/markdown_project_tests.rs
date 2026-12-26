//! Markdown in projects without a manifest: which files are documents, and how
//! they are read.

use super::test_support::*;
use lsp_types::{DiagnosticSeverity, FileChangeType, FileEvent};

/// A `conf.py` with MyST-Parser and the settings `text`.
fn conf(text: &str) -> String {
    format!("extensions = ['myst_parser']\n{text}")
}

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
