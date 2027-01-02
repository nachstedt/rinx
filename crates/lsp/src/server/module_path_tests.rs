//! Documents of two modules in one site, each naming files of the other:
//! `extdocs:/b.rst` (ADR-057).

use super::bazel_manifest_tests::{bazel_workspace, granted, library, manifest};
use super::markdown_completion_tests::{items_in, labels};
use super::preview_tests::{page_of, preview};
use super::test_support::*;

/// What is here: a page in each format.
const INDEX: &str = "Home\n====\n\n:doc:`extdocs:/b` :ref:`theirs`\n\n.. toctree::\n\n   page\n   \
                     extdocs:/b\n   extdocs:/c\n";
const PAGE: &str = "# Page\n\n[](extdocs:/b.rst#theirs) ![a](extdocs:/a.png)\n";
/// What `extdocs` has.
const THEIR_B: &str = ".. _theirs:\n\nB\n=\n\n:doc:`maindocs:/page`\n";
const THEIR_C: &str = "# C\n\n[](maindocs:/page.md) {ref}`theirs`\n";

const B_FILE: &str = "external/extdocs+/b.rst";
const C_FILE: &str = "external/extdocs+/c.md";

/// A server over the site of `maindocs`, which includes `extdocs`, with every
/// document open.
fn server(name: &str) -> (Workspace, ServerState) {
    let located = |path: &str| {
        serde_json::json!({
            "source": format!("../extdocs+/{path}"), "path": format!("_external/extdocs/{path}"),
        })
    };
    let all = [
        "index.rst",
        "page.md",
        "_external/extdocs/b.rst",
        "_external/extdocs/c.md",
    ];
    let ours = serde_json::json!({"allowed_docs": all});
    let theirs = serde_json::json!({
        "srcs": [located("b.rst"), located("c.md")],
        "images": ["_external/extdocs/a.png"],
        "relocated": {"_external/extdocs/a.png": {"source": "../extdocs+/a.png"}},
        "allowed_docs": all,
    });
    let libraries = vec![
        library("//:docs", &["index.rst", "page.md"], &ours),
        library("@@extdocs+//:docs", &[], &theirs),
    ];
    // Only the site has a `config`.
    let manifest = manifest("//:site", libraries)
        .replace("\"config\"", "\"module\": \"maindocs\", \"config\"");
    let documents = [
        ("index.rst", INDEX),
        ("page.md", PAGE),
        (B_FILE, THEIR_B),
        (C_FILE, THEIR_C),
    ];
    let others = [
        ("external/extdocs+/a.png", ""),
        ("site.lsp_manifest.json", manifest.as_str()),
    ];
    let workspace = bazel_workspace(name, &[documents.as_slice(), &others].concat());
    let mut state = granted(&workspace);
    for (file, text) in documents {
        handle_notification(&mut state, workspace.open(file, text));
    }
    (workspace, state)
}

/// The line and column one character into `at` in `text`.
fn inside(text: &str, at: &str) -> (u32, u32) {
    let (before, _) = text.split_once(at).expect("the text has it");
    let column = before.rsplit('\n').next().unwrap_or_default().len() + 1;
    let line = before.matches('\n').count();
    (line.try_into().unwrap(), column.try_into().unwrap())
}

#[test]
fn test_references_to_a_label_are_found_in_both_modules() {
    // Given
    let (workspace, mut state) = server("modules_references");
    for (file, text, at) in [
        (B_FILE, THEIR_B, "theirs"),
        ("index.rst", INDEX, "theirs"),
        ("page.md", PAGE, "theirs"),
        (C_FILE, THEIR_C, "theirs"),
    ] {
        let (line, column) = inside(text, at);

        // When
        let uses = references_at(&mut state, workspace.uri(file), line, column, false);

        // Then
        let mut files: Vec<Uri> = uses
            .expect("uses")
            .into_iter()
            .map(|location| location.uri)
            .collect();
        files.sort_by_key(|uri| uri.to_string());
        let mut expected = ["index.rst", "page.md", C_FILE].map(|file| workspace.uri(file));
        expected.sort_by_key(|uri| uri.to_string());
        assert_eq!(files, expected, "from {file}");
    }
}

#[test]
fn test_a_rename_rewrites_a_label_behind_a_path_into_the_module() {
    // Given
    let (workspace, mut state) = server("modules_rename");
    let (line, column) = inside(PAGE, "theirs");

    // When
    let edit = rename_at(&mut state, workspace.uri("page.md"), line, column, "there");

    // Then
    let written = serde_json::to_value(edit.expect("no refusal").expect("an edit")).unwrap();
    let written = written.to_string();
    for file in ["index.rst", "page.md", B_FILE, C_FILE] {
        let uri = workspace.uri(file).to_string();
        assert!(written.contains(&uri), "{file}: {written}");
    }
    assert_eq!(written.matches("\"there\"").count(), 4, "{written}");
}

#[test]
fn test_the_preview_follows_a_path_into_either_module() {
    // Given
    let (workspace, mut state) = server("modules_preview");
    for (file, names) in [
        ("index.rst", "href=\"_external/extdocs/b.html\""),
        ("page.md", "href=\"_external/extdocs/b.html#theirs\""),
        ("page.md", "a.png"),
        (B_FILE, "href=\"../../page.html\""),
        (C_FILE, "href=\"../../page.html\""),
    ] {
        // When
        let response = handle_request(&mut state, preview(workspace.uri(file)));

        // Then
        let page = page_of(&response);
        assert!(!page.contains("broken"), "{file}: {page}");
        assert!(page.contains(names), "{names} in {file}: {page}");
    }
}

#[test]
fn test_completion_goes_on_behind_the_name_of_a_module() {
    // Given
    let mut server = server("modules_completion");
    for (file, marked, expected) in [
        ("page.md", "[z](extdocs:/¦)\n", "extdocs:/b.rst"),
        ("page.md", "[z](extdocs:/¦)\n", "extdocs:/a.png"),
        ("page.md", "![i](extdocs:/¦)\n", "extdocs:/a.png"),
        ("page.md", "<extdocs:/¦>\n", "extdocs:/b.rst"),
        ("index.rst", ":doc:`extdocs:/¦`\n", "extdocs:/b"),
    ] {
        // When
        let offered = labels(items_in(&mut server, file, marked, None));

        // Then
        assert!(
            offered.iter().any(|label| label == expected),
            "{expected} in {marked}: {offered:?}"
        );
    }
}

#[test]
fn test_a_project_without_a_build_has_directories_called_like_those_of_modules() {
    // Given a Sphinx project
    let index = "Home\n====\n\n.. toctree::\n\n   _external/foo/a\n\n\
                 .. image:: external/foo+bar/a.png\n\n.. include:: external/foo+bar/part.txt\n\n\
                 :doc:`foo:/a`\n";
    let theirs = "A\n=\n\n:doc:`/index` :doc:`../../index`\n\n.. image:: /_external/foo/a.png\n";
    let (workspace, mut state) = scanned(
        "modules_sphinx",
        &[
            ("conf.py", ""),
            ("index.rst", index),
            ("_external/foo/a.rst", theirs),
            ("_external/foo/a.png", ""),
            ("external/foo+bar/a.png", ""),
            ("external/foo+bar/part.txt", "Part.\n"),
        ],
    );

    // When
    let mut replies = handle_notification(&mut state, workspace.open("index.rst", index));
    let theirs = workspace.open("_external/foo/a.rst", theirs);
    replies.extend(handle_notification(&mut state, theirs));
    replies.extend(render_all(&mut state));

    // Then — only the module is unknown
    let codes = |file| workspace.codes_for(&replies, file).expect("a report");
    assert_eq!(codes("index.rst"), ["link.broken-doc"]);
    assert_eq!(codes("_external/foo/a.rst"), Vec::<String>::new());
}

#[test]
fn test_a_picture_or_download_of_a_module_is_not_reported_before_the_build_is_known() {
    // Given a Bazel workspace whose manifest is not there, as in an editor that
    // hands over none
    let text = "Home\n====\n\n.. image:: none.png\n\n.. image:: extdocs:/a.png\n\n\
                :download:`extdocs:/x.txt`\n";
    let workspace = bazel_workspace("modules_no_manifest", &[("index.rst", text)]);
    let mut state = granted(&workspace);

    // When
    let mut replies = handle_notification(&mut state, workspace.open("index.rst", text));
    replies.extend(render_all(&mut state));

    // Then — what is undeclared is not known, whichever module has the file
    let codes = workspace
        .codes_for(&replies, "index.rst")
        .expect("a report");
    assert_eq!(codes, Vec::<String>::new());
}

#[test]
fn test_an_autolink_with_one_slash_is_an_address_where_its_scheme_is_listed() {
    // Given
    let (workspace, mut state) = server("modules_schemes");
    let listed = "---\nmyst:\n  url_schemes: [https, tel]\n---\n";
    for (front_matter, expected) in [("", vec!["link.broken-markdown"]), (listed, Vec::new())] {
        let text = format!("{front_matter}# Page\n\n<tel:/12>\n");

        // When
        let mut replies = handle_notification(&mut state, workspace.open("page.md", &text));
        replies.extend(render_all(&mut state));

        // Then
        let codes = workspace.codes_for(&replies, "page.md").expect("a report");
        assert_eq!(codes, expected, "{text}");
    }
}
