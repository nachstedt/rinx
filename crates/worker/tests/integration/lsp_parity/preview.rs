//! What the preview draws against the page of the build.

use std::path::Path;

use serde_json::json;

use super::support::{repository_root, rinx};
use crate::lsp_client::Server;

/// The page `rinx lsp` previews for `document` of the folder `project`,
/// opened as it is on the disk.
fn previewed_page(project: &Path, document: &str) -> String {
    let uri = format!("file://{}", project.join(document).display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", project.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        lsp_server::Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": uri, "languageId": "restructuredtext", "version": 1,
            "text": std::fs::read_to_string(project.join(document)).expect("the document"),
        }}),
    );
    server.request(2, "rinx/preview", json!({ "textDocument": { "uri": uri } }));
    let previewed = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            lsp_server::Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the preview");
    previewed.response_result.expect("a page")["html"]
        .as_str()
        .expect("html")
        .to_string()
}

/// `page` with its stylesheet's address replaced by `STYLESHEET`.
fn with_stylesheet_named(page: &str) -> String {
    let start = page
        .find("<link rel=\"stylesheet\" href=\"")
        .expect("a stylesheet link")
        + 29;
    let end = start + page[start..].find('"').expect("the end of the address");
    format!("{}STYLESHEET{}", &page[..start], &page[end..])
}

/// Writes a folder of two documents to `project`: the root's toctree names the
/// other, which links back by label and embeds an image.
fn write_previewed_project(project: &Path) {
    let _ = std::fs::remove_dir_all(project);
    std::fs::create_dir_all(project).expect("a project directory");
    std::fs::write(
        project.join("index.rst"),
        ".. _home:\n\nHome\n====\n\nWelcome.\n\n.. toctree::\n   :numbered:\n\n   guide\n",
    )
    .expect("index.rst");
    std::fs::write(
        project.join("guide.rst"),
        "Guide\n=====\n\nBack to :ref:`home`, or to the :ref:`search`.\n\nSection\n-------\n\n\
         .. image:: logo.svg\n   :loading: embed\n",
    )
    .expect("guide.rst");
    std::fs::write(project.join("logo.svg"), "<svg/>").expect("logo.svg");
    std::fs::write(project.join("rinx.toml"), "").expect("rinx.toml");
}

#[test]
fn test_the_preview_draws_the_page_the_build_writes() {
    // Given a folder of two documents, the root's toctree naming the other,
    // which links back by label and embeds an image
    let project =
        std::env::temp_dir().join(format!("rinx_lsp_parity_preview_{}", std::process::id()));
    write_previewed_project(&project);
    let template = repository_root().join("templates/default.html");
    let template = template.to_str().expect("a UTF-8 path");

    // When — the build parses, indexes and renders `guide.rst` with the
    // default template, and the server previews it
    for document in ["index", "guide"] {
        rinx(
            &project,
            &[
                "parse",
                "--input",
                &format!("{document}.rst"),
                "--output",
                &format!("{document}.ast"),
            ],
        );
    }
    rinx(
        &project,
        &[
            "index",
            "--output",
            "project.index",
            "--search",
            "--inputs",
            "index.ast",
            "guide.ast",
        ],
    );
    rinx(
        &project,
        &[
            "embed_assets",
            "--input",
            "guide.ast",
            "--output",
            "guide.embeds.json",
        ],
    );
    rinx(
        &project,
        &[
            "render",
            "--input",
            "guide.ast",
            "--index",
            "project.index",
            "--doc-path",
            "guide.rst",
            "--output",
            "guide.html",
            "--config",
            "rinx.toml",
            "--embeds",
            "guide.embeds.json",
            "--template",
            template,
        ],
    );
    let built = std::fs::read_to_string(project.join("guide.html")).expect("the built page");
    for generated in [
        "index.ast",
        "guide.ast",
        "project.index",
        "guide.embeds.json",
        "guide.html",
    ] {
        std::fs::remove_file(project.join(generated)).expect("a generated file");
    }
    let previewed = previewed_page(&project, "guide.rst");
    let _ = std::fs::remove_dir_all(&project);

    // Then — the same page, but for where it finds its stylesheet
    assert!(
        built.contains("<span class=\"section-number\">1.1. </span>Section"),
        "the section numbers are drawn: {built}"
    );
    assert!(
        built.contains("<a href=\"search.html\">Search Page</a>"),
        "the search page is linked: {built}"
    );
    assert!(
        built.contains("src=\"data:image/svg+xml;base64,"),
        "the image is embedded: {built}"
    );
    assert_eq!(
        with_stylesheet_named(&previewed),
        with_stylesheet_named(&built)
    );
}
