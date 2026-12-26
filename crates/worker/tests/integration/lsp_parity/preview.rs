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

/// Writes a folder of three documents to `project`: the root's toctree names the
/// two others, one in each format, which link back by label and embed an image.
fn write_previewed_project(project: &Path) {
    let _ = std::fs::remove_dir_all(project);
    std::fs::create_dir_all(project).expect("a project directory");
    std::fs::write(
        project.join("index.rst"),
        ".. _home:\n\nHome\n====\n\nWelcome.\n\n.. toctree::\n   :numbered:\n\n   guide\n   trees\n",
    )
    .expect("index.rst");
    std::fs::write(
        project.join("guide.rst"),
        "Guide\n=====\n\nBack to :ref:`home`, or to the :ref:`search`.\n\nSection\n-------\n\n\
         .. image:: logo.svg\n   :loading: embed\n",
    )
    .expect("guide.rst");
    std::fs::write(
        project.join("trees.md"),
        "---\nauthor: Ada\nmyst:\n  heading_anchors: 2\n  enable_extensions: [dollarmath, tasklist]\n---\n\
         # Trees\n\nBack to [home](#home), to {ref}`search`, [](guide.rst) and [](#section).\n\n\
         ## Section\n\n```{image} logo.svg\n:loading: embed\n```\n\n- [ ] $a^2$\n\n<b>B</b>\n",
    )
    .expect("trees.md");
    std::fs::write(project.join("logo.svg"), "<svg/>").expect("logo.svg");
    std::fs::write(project.join("rinx.toml"), "").expect("rinx.toml");
    // Without which no Markdown is read.
    std::fs::write(project.join("conf.py"), "extensions = ['myst_parser']\n").expect("conf.py");
}

/// The page that the build's actions write for `document` of `project`, whose
/// index is there, with the default template.
fn built_page(project: &Path, document: &str) -> String {
    let template = repository_root().join("templates/default.html");
    let ast = format!("{document}.ast");
    let embed = [
        "embed_assets",
        "--input",
        &ast,
        "--output",
        "page.embeds.json",
    ];
    rinx(project, &embed);
    let render = [
        "render",
        "--input",
        &ast,
        "--index",
        "project.index",
        "--doc-path",
        document,
        "--output",
        "page.html",
        "--config",
        "rinx.toml",
        "--embeds",
        "page.embeds.json",
        "--template",
        template.to_str().expect("a UTF-8 path"),
    ];
    rinx(project, &render);
    let built = std::fs::read_to_string(project.join("page.html")).expect("the built page");
    for generated in ["page.embeds.json", "page.html"] {
        std::fs::remove_file(project.join(generated)).expect("a generated file");
    }
    built
}

#[test]
fn test_the_preview_draws_the_page_the_build_writes() {
    // Given a folder of documents in both formats
    let project =
        std::env::temp_dir().join(format!("rinx_lsp_parity_preview_{}", std::process::id()));
    write_previewed_project(&project);

    // When — the build parses, indexes and renders the pages with the default
    // template, and the server previews them
    let documents = ["index.rst", "guide.rst", "trees.md"];
    let asts = documents.map(|document| format!("{document}.ast"));
    for (document, ast) in documents.iter().zip(&asts) {
        rinx(&project, &["parse", "--input", document, "--output", ast]);
    }
    let index = [
        "index",
        "--output",
        "project.index",
        "--search",
        "--inputs",
        &asts[0],
        &asts[1],
        &asts[2],
    ];
    rinx(&project, &index);
    let built = ["guide.rst", "trees.md"].map(|document| built_page(&project, document));
    for generated in asts.iter().map(String::as_str).chain(["project.index"]) {
        std::fs::remove_file(project.join(generated)).expect("a generated file");
    }
    let previewed = ["guide.rst", "trees.md"].map(|document| previewed_page(&project, document));
    let _ = std::fs::remove_dir_all(&project);

    // Then — the same pages, but for where they find their stylesheet
    for (number, (built, previewed)) in built.iter().zip(&previewed).enumerate() {
        let number = number + 1;
        assert!(
            built.contains(&format!(
                "<span class=\"section-number\">{number}.1. </span>Section"
            )),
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
            with_stylesheet_named(previewed),
            with_stylesheet_named(built)
        );
    }
}
