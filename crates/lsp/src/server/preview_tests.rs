//! The preview: what a `rinx/preview` request is answered with, from the
//! open document's latest parse and its project's current index.

use super::bazel_manifest_tests::{
    answer, bazel_workspace, library, manifest, manifest_requests, scanned_with,
};
use super::bazel_manifests::ManifestSource;
use super::test_support::*;
use crate::preview::{PREVIEW_METHOD, PreviewParams, PreviewResult};

/// A root document whose toctree names `setup`.
const INDEX: &str = "Home\n====\n\n.. toctree::\n\n   setup\n";
const SETUP: &str = "Installing\n==========\n";

pub(super) fn preview(uri: Uri) -> Request {
    preview_naming_lines(uri, false)
}

/// A `rinx/preview` request for `uri`, asking for each block's line when
/// `source_lines`.
fn preview_naming_lines(uri: Uri, source_lines: bool) -> Request {
    Request::new(
        RequestId::from(9),
        PREVIEW_METHOD.to_string(),
        PreviewParams {
            text_document: TextDocumentIdentifier::new(uri),
            resource_root: None,
            source_lines,
        },
    )
}

/// The page `response` carries.
pub(super) fn page_of(response: &Response) -> String {
    let result = match &response.response_result {
        Ok(result) => result.clone(),
        Err(error) => panic!("a result, not {error:?}"),
    };
    serde_json::from_value::<PreviewResult>(result)
        .expect("a preview")
        .html
}

/// The error code and message `response` carries.
fn error_of(response: &Response) -> (i32, String) {
    let error = response.response_result.clone().expect_err("an error");
    (error.code, error.message)
}

#[test]
fn test_preview_draws_the_open_documents_page() {
    // Given
    let (workspace, mut state) = scanned(
        "preview_page",
        &[("index.rst", INDEX), ("setup.rst", SETUP)],
    );
    handle_notification(&mut state, workspace.open("index.rst", INDEX));

    // When
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then — the default template, with the sidebar naming `setup`'s title
    let page = page_of(&response);
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert!(page.contains("<title>Home"), "{page}");
    assert!(page.contains("Installing"), "{page}");
}

#[test]
fn test_preview_shows_an_example_in_both_formats_in_tabs() {
    // Given
    let text = "Home\n====\n\n.. markup-example::\n\n   .. rst-example::\n\n      *a*\n\n   .. myst-example::\n\n      *a*\n";
    let (workspace, mut state) = scanned("preview_tabs", &[("index.rst", text)]);
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then
    let page = page_of(&response);
    assert_eq!(page.matches("class=\"sd-tab-label\"").count(), 2, "{page}");
    assert_eq!(page.matches("class=\"result docutils").count(), 1, "{page}");
    // Nothing serves the script there.
    assert!(!page.contains("tabs.js"), "{page}");
}

#[test]
fn test_preview_names_each_blocks_line_in_the_unsaved_buffer_when_asked() {
    // Given — two lines are added above the toctree, unsaved
    let (workspace, mut state) = scanned(
        "preview_lines",
        &[("index.rst", INDEX), ("setup.rst", SETUP)],
    );
    handle_notification(&mut state, workspace.open("index.rst", INDEX));
    handle_notification(
        &mut state,
        workspace.change(
            "index.rst",
            2,
            "Home\n====\n\nIntro.\n\n.. toctree::\n\n   setup\n",
        ),
    );

    // When
    let marked = page_of(&handle_request(
        &mut state,
        preview_naming_lines(workspace.uri("index.rst"), true),
    ));
    let plain = page_of(&handle_request(
        &mut state,
        preview(workspace.uri("index.rst")),
    ));

    // Then
    assert!(
        marked.contains("<p data-source-line=\"3\">Intro."),
        "{marked}"
    );
    assert!(!plain.contains("data-source-line"), "{plain}");
}

#[test]
fn test_preview_shows_a_title_changed_a_moment_ago_in_another_document() {
    // Given
    let (workspace, mut state) = scanned(
        "preview_fresh",
        &[("index.rst", INDEX), ("setup.rst", SETUP)],
    );
    handle_notification(&mut state, workspace.open("index.rst", INDEX));
    handle_notification(&mut state, workspace.open("setup.rst", SETUP));

    // When — the other document's title changes in its unsaved buffer
    handle_notification(
        &mut state,
        workspace.change("setup.rst", 2, "Getting started\n===============\n"),
    );
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then
    let page = page_of(&response);
    assert!(page.contains("Getting started"), "{page}");
    assert!(!page.contains("Installing"), "{page}");
}

#[test]
fn test_preview_shows_the_buffer_not_the_file() {
    // Given
    let (workspace, mut state) = scanned("preview_buffer", &[("index.rst", INDEX)]);
    handle_notification(&mut state, workspace.open("index.rst", INDEX));

    // When
    handle_notification(
        &mut state,
        workspace.change("index.rst", 2, "Edited\n======\n\nNew words.\n"),
    );
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then
    assert!(page_of(&response).contains("New words."));
}

#[test]
fn test_preview_draws_a_document_in_no_project_on_its_own() {
    // Given — a server with no workspace folder
    let mut state = ServerState::new(PositionEncoding::Utf16);
    handle_notification(&mut state, did_open("Alone\n=====\n\nWords.\n"));

    // When
    let response = handle_request(&mut state, preview(uri()));

    // Then
    let page = page_of(&response);
    assert!(page.contains("<title>Alone"), "{page}");
    assert!(page.contains("Words."), "{page}");
}

#[test]
fn test_preview_links_an_image_where_it_lies_under_the_resource_root() {
    // Given — a Sphinx project under `docs/`, whose page one directory down
    // shows an image beside it
    let page = "Intro\n=====\n\n.. image:: logo.png\n";
    let (workspace, mut state) = scanned(
        "preview_image",
        &[
            ("docs/conf.py", "project = 'Images'\n"),
            ("docs/index.rst", INDEX),
            ("docs/guide/intro.rst", page),
        ],
    );
    handle_notification(&mut state, workspace.open("docs/guide/intro.rst", page));
    let mut request = preview(workspace.uri("docs/guide/intro.rst"));
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);

    // Then — the file in the source tree, not the site's `_images/` copy
    let image = workspace.uri("docs/guide/logo.png");
    let src = format!("src=\"https://webview{}\"", image.path().as_str());
    let page = page_of(&response);
    assert!(page.contains(&src), "{page}");
}

#[test]
fn test_preview_versions_an_image_on_disk_by_its_modification_time() {
    // Given — the image exists, so it was last modified at some time
    let page = "Intro\n=====\n\n.. image:: logo.png\n";
    let (workspace, mut state) = scanned(
        "preview_image_version",
        &[
            ("docs/conf.py", "project = 'Images'\n"),
            ("docs/index.rst", INDEX),
            ("docs/guide/intro.rst", page),
            ("docs/guide/logo.png", "PNG"),
        ],
    );
    handle_notification(&mut state, workspace.open("docs/guide/intro.rst", page));
    let mut request = preview(workspace.uri("docs/guide/intro.rst"));
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);

    // Then — the address changes with the file, so no stale copy is shown
    let image = workspace.uri("docs/guide/logo.png");
    let modified = version_of(&workspace.root.join("docs/guide/logo.png"));
    let src = format!(
        "src=\"https://webview{}?v={modified}\"",
        image.path().as_str()
    );
    let page = page_of(&response);
    assert!(page.contains(&src), "{page}");
}

#[test]
fn test_preview_links_an_image_into_the_site_without_a_resource_root() {
    // Given
    let page = "Intro\n=====\n\n.. image:: logo.png\n";
    let (workspace, mut state) = scanned("preview_image_site", &[("guide/intro.rst", page)]);
    handle_notification(&mut state, workspace.open("guide/intro.rst", page));

    // When
    let response = handle_request(&mut state, preview(workspace.uri("guide/intro.rst")));

    // Then — the page the build writes
    let page = page_of(&response);
    assert!(page.contains("src=\"../_images/guide/logo.png\""), "{page}");
}

#[test]
fn test_preview_refuses_a_document_that_is_not_open() {
    // Given
    let (workspace, mut state) = scanned("preview_closed", &[("index.rst", INDEX)]);

    // When
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then
    assert_eq!(
        error_of(&response),
        (
            lsp_server::ErrorCode::InvalidParams as i32,
            "the document is not open".to_string()
        )
    );
}

#[test]
fn test_preview_refuses_parameters_that_do_not_parse() {
    // Given
    let (_, mut state) = scanned("preview_invalid", &[("index.rst", INDEX)]);
    let request = Request::new(
        RequestId::from(9),
        PREVIEW_METHOD.to_string(),
        serde_json::json!({}),
    );

    // When
    let response = handle_request(&mut state, request);

    // Then
    assert_eq!(
        error_of(&response).0,
        lsp_server::ErrorCode::InvalidParams as i32
    );
}

/// When the file at `path` was last modified, as a versioned address names it.
fn version_of(path: &std::path::Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

/// A Bazel workspace whose site `//:site` lists `index.rst` and names
/// `page.html` as its template, with the manifests granted.
fn bazel_site(name: &str, template: Option<&str>) -> (Workspace, ServerState) {
    let manifest = serde_json::json!({
        "version": 2,
        "site": {
            "label": "//:site",
            "config": {"source": "rinx.toml"},
            "entity_schema": null,
            "template": {"source": "page.html"},
            "css": {"source": "site.css"},
        },
        "inventories": [],
        "libraries": [library("//:docs", &["index.rst"], &serde_json::json!({}))],
    })
    .to_string();
    let mut files = vec![
        ("index.rst", INDEX),
        ("site.lsp_manifest.json", manifest.as_str()),
    ];
    if let Some(template) = template {
        files.push(("page.html", template));
    }
    let workspace = bazel_workspace(name, &files);
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));
    handle_notification(&mut state, workspace.open("index.rst", INDEX));
    (workspace, state)
}

#[test]
fn test_preview_draws_a_bazel_site_with_its_own_template() {
    // Given
    let (workspace, mut state) = bazel_site(
        "preview_bazel",
        Some("<h1>{{ page_title }}</h1>|{{ css_path }}"),
    );
    let mut request = preview(workspace.uri("index.rst"));
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);

    // Then — the stylesheet linked under the root the client serves files at
    let stylesheet = workspace.uri("site.css");
    let stylesheet_path = stylesheet.path().as_str();
    assert_eq!(
        page_of(&response),
        format!("<h1>Home</h1>|https://webview{stylesheet_path}")
    );
}

#[test]
fn test_preview_versions_a_stylesheet_on_disk_by_its_modification_time() {
    // Given — the stylesheet exists, so it was last modified at some time
    let (workspace, mut state) = bazel_site("preview_css_version", Some("{{ css_path }}"));
    let file = workspace.root.join("site.css");
    std::fs::write(&file, "p {}").unwrap();
    let mut request = preview(workspace.uri("index.rst"));
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);

    // Then — the address changes with the file, so no stale copy is applied
    let stylesheet = workspace.uri("site.css");
    assert_eq!(
        page_of(&response),
        format!(
            "https://webview{}?v={}",
            stylesheet.path().as_str(),
            version_of(&file)
        )
    );
}

#[test]
fn test_preview_embeds_a_bazel_sites_image_without_a_resource_root() {
    // Given — an image the document's library declares
    let text = "Home\n====\n\n.. image:: logo.svg\n   :loading: embed\n";
    let manifest = manifest(
        "//:site",
        vec![library(
            "//:docs",
            &["index.rst"],
            &serde_json::json!({"images": ["logo.svg"]}),
        )],
    );
    let workspace = bazel_workspace(
        "preview_bazel_embed",
        &[
            ("index.rst", text),
            ("logo.svg", "<svg/>"),
            ("site.lsp_manifest.json", &manifest),
        ],
    );
    let (mut state, messages) = scanned_with(&workspace, ManifestSource::AskClient);
    let request = &manifest_requests(&messages)[0];
    state.on_response(&answer(&workspace, request, &["site.lsp_manifest.json"]));
    handle_notification(&mut state, workspace.open("index.rst", text));

    // When
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then — the file's bytes, as the build's embed action inlines them
    let page = page_of(&response);
    assert!(
        page.contains("src=\"data:image/svg+xml;base64,PHN2Zy8+\""),
        "{page}"
    );
}

#[test]
fn test_preview_names_a_template_it_cannot_read() {
    // Given
    let (workspace, mut state) = bazel_site("preview_bazel_gone", None);

    // When
    let response = handle_request(&mut state, preview(workspace.uri("index.rst")));

    // Then
    let (code, message) = error_of(&response);
    assert_eq!(code, lsp_server::ErrorCode::RequestFailed as i32);
    assert!(message.starts_with("cannot read `"), "{message}");
    assert!(message.contains("page.html"), "{message}");
}

#[test]
fn test_preview_finds_what_lies_above_the_folder_of_conf_py() {
    // Given — an image and linked files in the root of the repository
    let page =
        "# Home\n\n![logo](../logo.png) [a](../a.txt) [b](path:../b.txt) [gone](../gone.txt)\n";
    let (workspace, mut state) = scanned(
        "preview_above",
        &[
            ("MODULE.bazel", ""),
            ("logo.png", ""),
            ("a.txt", "A\n"),
            ("b.txt", "B\n"),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            ("docs/index.md", page),
        ],
    );
    let uri = workspace.uri("docs/index.md");
    handle_notification(&mut state, workspace.open("docs/index.md", page));
    let mut request = preview(uri.clone());
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);
    let linked = [
        "_downloads/_above/a.txt",
        "_downloads/_above/b.txt",
        "_downloads/_above/gone.txt",
    ]
    .map(|href| state.preview_link(&uri, href).expect("an open document"));

    // Then
    let page = page_of(&response);
    let image = workspace.uri("logo.png");
    let src = format!("src=\"https://webview{}", image.path().as_str());
    assert!(page.contains(&src), "{page}");
    assert!(page.contains("href=\"_downloads/_above/a.txt\""), "{page}");
    assert!(!page.contains("_above/gone.txt"), "{page}");
    let files = linked.map(|link| link.map(|link| link.uri));
    let expected = [
        Some(workspace.uri("a.txt")),
        Some(workspace.uri("b.txt")),
        None,
    ];
    assert_eq!(files, expected);
}

#[test]
fn test_rendering_finds_what_lies_above_the_folder_of_conf_py() {
    // Given — an embedded image and a link, each once to a file that is there
    // and once to none
    let page = "# Home\n\n```{image} ../logo.png\n:loading: embed\n```\n\n\
                ```{image} ../gone.png\n:loading: embed\n```\n\n[a](../a.txt) [b](../b.txt)\n";
    let (workspace, mut state) = scanned(
        "render_above",
        &[
            ("MODULE.bazel", ""),
            ("logo.png", ""),
            ("a.txt", "A\n"),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            ("docs/index.md", page),
        ],
    );
    handle_notification(&mut state, workspace.open("docs/index.md", page));

    // When
    let mut published = Vec::new();
    while state.has_pending_renders() {
        published.extend(state.render_next());
    }

    // Then
    let published = serde_json::to_string(&published).unwrap();
    assert!(published.contains("gone.png"), "{published}");
    assert!(published.contains("b.txt"), "{published}");
    assert!(!published.contains("logo.png"), "{published}");
    assert!(!published.contains("a.txt"), "{published}");
}

#[test]
fn test_preview_shows_a_file_beside_the_page_and_its_namesake_above() {
    // Given — a page naming both files of each name
    let page = "# Home\n\n![in](top.png) ![up](../top.png) [in](a.txt) [up](../a.txt)\n";
    let (workspace, mut state) = scanned(
        "preview_namesakes",
        &[
            ("MODULE.bazel", ""),
            ("top.png", ""),
            ("a.txt", "A\n"),
            ("docs/top.png", ""),
            ("docs/a.txt", "A\n"),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            ("docs/index.md", page),
        ],
    );
    let uri = workspace.uri("docs/index.md");
    handle_notification(&mut state, workspace.open("docs/index.md", page));
    let mut request = preview(uri.clone());
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);
    let linked = ["_downloads/a.txt", "_downloads/_above/a.txt"]
        .map(|href| state.preview_link(&uri, href).expect("an open document"));

    // Then
    let page = page_of(&response);
    for file in ["docs/top.png", "top.png"] {
        let image = workspace.uri(file);
        let src = format!("src=\"https://webview{}", image.path().as_str());
        assert!(page.contains(&src), "{page}");
    }
    let files = linked.map(|link| link.map(|link| link.uri));
    assert_eq!(
        files,
        ["docs/a.txt", "a.txt"].map(|file| Some(workspace.uri(file)))
    );
}

#[test]
fn test_preview_shows_nothing_from_above_the_source_root() {
    // Given — no Bazel workspace holds the project, and each file is there
    let page = "# Home\n\n![logo](../logo.png) [a](../a.txt) [b](path:../b.txt)\n";
    let (workspace, mut state) = scanned(
        "preview_refused",
        &[
            ("logo.png", ""),
            ("a.txt", "A\n"),
            ("b.txt", "B\n"),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            ("docs/index.md", page),
        ],
    );
    let uri = workspace.uri("docs/index.md");
    handle_notification(&mut state, workspace.open("docs/index.md", page));
    let mut request = preview(uri.clone());
    request.params["resourceRoot"] = serde_json::json!("https://webview/");

    // When
    let response = handle_request(&mut state, request);
    let linked = state
        .preview_link(&uri, "_downloads/_above/b.txt")
        .expect("an open document");

    // Then
    let page = page_of(&response);
    assert!(!page.contains("https://webview/"), "{page}");
    assert!(linked.is_none());
}
