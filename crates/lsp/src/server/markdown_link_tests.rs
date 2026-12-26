//! The links of Markdown, which hover, go to definition, find references and
//! rename resolve as the page does.

use super::bazel_manifest_tests::{bazel_workspace, granted, library, manifest};
use super::test_support::*;
use lsp_types::{GotoDefinitionResponse, Position};

/// A label above the title, a heading with an id only, and a use of the label.
const GUIDE: &str = "(install)=\n# Installing\n\n## First steps\n\n{ref}`install`\n";

/// Links to the label, the heading and the document, and to nothing.
const NOTES: &str = "[](#install)\n[a](guide.md#first-steps)\n[](guide.md)\n[](#no)\n";

/// A server over [`GUIDE`] and [`NOTES`], the second one open.
fn server(name: &str) -> (Workspace, ServerState) {
    server_over(name, GUIDE, NOTES)
}

/// A server over the documents `guide.md` and `notes.md`, the second one open.
fn server_over(name: &str, guide: &str, notes: &str) -> (Workspace, ServerState) {
    let manifest = manifest(
        "//:site",
        vec![library(
            "//:docs",
            &["guide.md", "notes.md"],
            &serde_json::json!({}),
        )],
    );
    let files = [
        ("guide.md", guide),
        ("notes.md", notes),
        ("site.lsp_manifest.json", &manifest),
    ];
    let workspace = bazel_workspace(name, &files);
    let mut state = granted(&workspace);
    handle_notification(&mut state, workspace.open("notes.md", notes));
    (workspace, state)
}

#[test]
fn test_hover_shows_what_a_markdown_link_leads_to() {
    // Given
    let (workspace, mut state) = server("markdown_link_hover");
    let mut hover = |line| hover_markdown(&mut state, workspace.uri("notes.md"), line, 3);

    // When / Then
    for (line, title) in [(0, "Installing"), (1, "First steps"), (2, "Installing")] {
        let shown = hover(line).unwrap_or_default();
        assert!(
            shown.starts_with(&format!("**{title}**")),
            "{line}: {shown}"
        );
    }
    assert_eq!(hover(3), None);
}

#[test]
fn test_definition_of_a_markdown_link_is_the_line_of_its_target() {
    // Given
    let (workspace, mut state) = server("markdown_link_definition");
    let mut start = |line| match definition_at(&mut state, workspace.uri("notes.md"), line, 3) {
        Some(GotoDefinitionResponse::Scalar(location)) => {
            Some((location.uri, location.range.start))
        }
        _ => None,
    };

    // When / Then
    for (line, expected) in [(0, 0), (1, 3), (2, 0)] {
        let found = start(line);
        let expected = Some((workspace.uri("guide.md"), Position::new(expected, 0)));
        assert_eq!(found, expected, "{line}");
    }
    assert_eq!(start(3), None);
}

#[test]
fn test_references_of_a_label_have_the_markdown_links_to_it() {
    // Given
    let (workspace, mut state) = server("markdown_link_references");

    // When
    let found = references_at(&mut state, workspace.uri("notes.md"), 0, 3, false);

    // Then
    let found: Vec<_> = found
        .expect("the uses")
        .into_iter()
        .map(|location| (location.uri, location.range.start))
        .collect();
    assert_eq!(
        found,
        [
            (workspace.uri("guide.md"), Position::new(5, 0)),
            (workspace.uri("notes.md"), Position::new(0, 0)),
        ]
    );
}

#[test]
fn test_an_id_given_by_attributes_is_found_as_a_label_is() {
    // Given
    let guide = "---\nmyst:\n  enable_extensions: [attrs_inline]\n---\n\nThe [end]{#end}.\n";
    let notes = "[the end](#end)\n{ref}`end <end>`\n";
    let (workspace, mut state) = server_over("markdown_link_attributes", guide, notes);

    for line in [0, 1] {
        // When
        let definition = definition_at(&mut state, workspace.uri("notes.md"), line, 8);
        let uses = references_at(&mut state, workspace.uri("notes.md"), line, 8, false);

        // Then
        let Some(GotoDefinitionResponse::Scalar(location)) = definition else {
            panic!("a definition: {definition:?}");
        };
        assert_eq!(location.uri, workspace.uri("guide.md"));
        assert_eq!(location.range.start, Position::new(5, 11));
        assert_eq!(uses.map(|uses| uses.len()), Some(2));
    }
}

#[test]
fn test_a_label_that_a_markdown_link_names_is_not_renamed() {
    // Given — no edit is known for the link, which a rename would break
    let (workspace, mut state) = server("markdown_link_rename");

    // When
    let edit = rename_at(&mut state, workspace.uri("guide.md"), 5, 8, "setup");

    // Then
    assert!(!matches!(edit, Ok(Some(_))), "{edit:?}");
}

#[test]
fn test_rename_says_that_it_does_not_edit_html_or_a_substitution() {
    // Given — uses of `install`, and a definition of `ins` with one
    let head = "---\nmyst:\n  enable_extensions: [html_admonition, substitution, attrs_inline]\n  \
                substitutions:\n    s: '{ref}`install`'\n---\n\n# Guide\n\n";
    let box_of = |text: &str| format!("{head}<div class=\"admonition\">\n{text}\n</div>\n");
    let cases = [
        (box_of("{ref}`t <install>`"), "install", 10),
        (box_of("[q](#install)"), "install", 10),
        (box_of("[w]{#ins}"), "ins", 10),
        (format!("{head}Then {{{{ s }}}}.\n"), "install", 10),
    ];

    for (index, (guide, name, line)) in cases.iter().enumerate() {
        let notes = "(install)=\n# Setup\n\n[](#install) [](#ins)\n";
        let (workspace, mut state) = server_over(&format!("rename_unplaced_{index}"), guide, notes);
        let column = if *name == "ins" { 17 } else { 6 };

        // When
        let refused = rename_at(&mut state, workspace.uri("notes.md"), 3, column, "setup");

        // Then
        assert_eq!(
            refused.map(|_| ()),
            Err(format!(
                "'{name}' is in what line {line} of {} writes in HTML or inserts by a \
                 substitution, which a rename does not edit; change it there by hand first",
                workspace.root.join("guide.md").display()
            )),
            "{guide}"
        );
    }
}
