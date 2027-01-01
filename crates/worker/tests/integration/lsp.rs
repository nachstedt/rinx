//! The language server as an editor runs it: the `rinx lsp` process, spoken to
//! over its standard input and output with the protocol's own framing.
//!
//! The handlers are tested in `rinx_lsp` without a process; what only these
//! tests see is the wiring around them — the command line, the stdio threads,
//! and the exit code the protocol asks for.

use std::process::{Command, Stdio};

use lsp_server::{ErrorCode, Message};
use serde_json::{Value, json};

use crate::lsp_client::Server;

const URI: &str = "file:///docs/index.rst";

fn did_open(text: &str) -> Value {
    json!({
        "textDocument": {
            "uri": URI,
            "languageId": "restructuredtext",
            "version": 1,
            "text": text,
        }
    })
}

fn did_change(text: &str) -> Value {
    json!({
        "textDocument": { "uri": URI, "version": 2 },
        "contentChanges": [{ "text": text }],
    })
}

fn codes(published: &Value) -> Vec<&str> {
    published["diagnostics"]
        .as_array()
        .expect("a diagnostics array")
        .iter()
        .filter_map(|diagnostic| diagnostic["code"].as_str())
        .collect()
}

#[test]
fn test_lsp_serves_a_session_over_stdio() {
    // Given
    let mut server = Server::spawn();
    let initialized = server.initialize(&json!({}));

    // When — a broken document is opened, then fixed
    server.notify("textDocument/didOpen", did_open(".. foo::\n"));
    let opened = server.published();
    server.notify("textDocument/didChange", did_change("Fixed.\n"));
    let changed = server.published();

    // Then
    let result = initialized.response_result.expect("initialize succeeds");
    assert_eq!(result["serverInfo"]["name"], "rinx");
    assert_eq!(opened["uri"], URI);
    assert_eq!(codes(&opened), vec!["directive.unknown"]);
    assert_eq!(changed["diagnostics"], json!([]));
}

#[test]
fn test_lsp_survives_a_document_nested_thousands_of_levels_deep() {
    // Given
    let mut server = Server::spawn();
    server.initialize(&json!({}));

    // When
    let deep = "- ".repeat(5000) + "a\n";
    server.notify("textDocument/didOpen", did_open(&deep));
    let opened = server.published();
    server.request(
        2,
        "textDocument/foldingRange",
        json!({ "textDocument": { "uri": URI } }),
    );
    let folded = server.response();

    // Then
    assert_eq!(codes(&opened), vec!["block.depth-exceeded"]);
    assert!(folded.response_result.is_ok());
}

#[test]
fn test_lsp_underlines_a_mistake_in_an_included_file_in_that_file() {
    // Given a document including a fragment whose third line is broken
    let dir = std::env::temp_dir().join(format!("rinx_lsp_stdio_include_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("part.rst"), "Fine.\n\n.. foo::\n").expect("the fragment");
    let index = format!("file://{}", dir.join("index.rst").display());
    let part = format!("file://{}", dir.join("part.rst").display());
    let mut server = Server::spawn();
    server.initialize(&json!({}));

    // When — the includer is opened, then the fragment, fixed in its buffer
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": ".. include:: part.rst\n",
        }}),
    );
    let opened = server.published_until(&index);
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": part, "languageId": "restructuredtext", "version": 1,
            "text": "Fine.\n",
        }}),
    );
    let fixed = server.published_until(&part);
    let _ = std::fs::remove_dir_all(&dir);

    // Then — on the fragment's own line, summarized on the include and
    // linked from there; then cleared in both places
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert_eq!(opened[0]["uri"], part.as_str());
    assert_eq!(codes(&opened[0]), vec!["directive.unknown"]);
    assert_eq!(opened[0]["diagnostics"][0]["range"]["start"]["line"], 2);
    assert_eq!(opened[1]["uri"], index.as_str());
    let summary = &opened[1]["diagnostics"][0];
    assert_eq!(summary["range"]["start"]["line"], 0);
    assert_eq!(summary["severity"], 3, "information: {summary}");
    assert_eq!(
        summary["relatedInformation"][0]["location"]["uri"],
        part.as_str()
    );
    assert_eq!(fixed.len(), 2, "{fixed:?}");
    assert_eq!(fixed[0]["uri"], index.as_str());
    assert_eq!(fixed[0]["diagnostics"], json!([]));
    assert_eq!(fixed[1]["diagnostics"], json!([]));
}

#[test]
fn test_lsp_indexes_its_workspace_folder_and_reports_it_ready() {
    // Given — a workspace folder with three documents, one of them hidden
    // away where the scan must not look.
    let root = std::env::temp_dir().join("rinx_lsp_stdio_workspace");
    let _ = std::fs::remove_dir_all(&root);
    for (file, text) in [
        ("index.rst", "Home\n====\n"),
        ("guide/setup.rst", "Setup\n=====\n"),
        ("guide/usage.rst", "Usage\n=====\n"),
        (".venv/lib/readme.rst", "Not a document\n"),
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }
    let mut server = Server::spawn();

    // When
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    let statuses: Vec<Value> = std::iter::from_fn(|| match server.receive() {
        lsp_server::Message::Notification(notification) if notification.method == "rinx/status" => {
            Some(notification.params)
        }
        other => panic!("expected rinx/status, got {other:?}"),
    })
    .take(2)
    .collect();

    // Then
    assert_eq!(
        statuses[0],
        json!({"state": "indexing", "documents": 0, "projects": []})
    );
    assert_eq!(statuses[1]["state"], "ready");
    assert_eq!(statuses[1]["documents"], 3);
    assert!(statuses[1]["elapsedMs"].is_u64(), "{statuses:?}");
    assert_eq!(
        statuses[1]["projects"],
        json!([{"kind": "folder", "root": "rinx_lsp_stdio_workspace"}])
    );
}

#[test]
fn test_lsp_reads_a_sphinx_projects_conf_py() {
    // Given — a Sphinx project excluding one document, and computing a
    // setting the server reads
    let root = std::env::temp_dir().join("rinx_lsp_stdio_sphinx");
    let _ = std::fs::remove_dir_all(&root);
    for (file, text) in [
        (
            "docs/conf.py",
            "import os\nexclude_patterns = ['drafts']\nroot_doc = os.getenv('ROOT')\n",
        ),
        ("docs/index.rst", "Home\n====\n"),
        ("docs/drafts/wip.rst", "Draft\n=====\n"),
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }
    let mut server = Server::spawn();

    // When — reading up to the ready status
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    let mut published = Vec::new();
    let ready = loop {
        match server.receive() {
            lsp_server::Message::Notification(notification)
                if notification.method == "rinx/status"
                    && notification.params["state"] == "ready" =>
            {
                break notification.params;
            }
            lsp_server::Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics" =>
            {
                published.push(notification.params);
            }
            _ => {}
        }
    };

    // Then
    assert_eq!(ready["documents"], 1);
    assert_eq!(
        ready["projects"],
        json!([{"kind": "sphinx", "conf": "docs/conf.py"}])
    );
    let conf = published
        .iter()
        .find(|params| {
            params["uri"]
                .as_str()
                .is_some_and(|uri| uri.ends_with("docs/conf.py"))
        })
        .expect("conf.py is published");
    assert_eq!(conf["diagnostics"][0]["code"], "conf.unread-setting");
    assert_eq!(conf["diagnostics"][0]["range"]["start"]["line"], 2);
}

#[test]
fn test_lsp_reports_what_a_project_does_not_support() {
    // Given — a Sphinx project declaring autodoc and using it
    let root = std::env::temp_dir().join("rinx_lsp_stdio_analysis");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("conf.py"),
        "extensions = ['sphinx.ext.autodoc']\n",
    )
    .expect("write");
    std::fs::write(root.join("index.rst"), ".. automodule:: spam\n").expect("write");
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}

    // When
    server.request(2, "rinx/analyseProject", json!({}));
    let report = loop {
        if let Message::Response(response) = server.receive() {
            break response.response_result.expect("the report");
        }
    };

    // Then
    assert_eq!(report["complete"], true);
    let construct = &report["projects"][0]["constructs"][0];
    assert_eq!(construct["kind"], "unknownDirective");
    assert_eq!(construct["name"], "automodule");
    assert_eq!(construct["provider"], "sphinx.ext.autodoc");
    assert!(
        construct["link"]
            .as_str()
            .is_some_and(|link| link.ends_with("#compatibility-autodoc")),
        "{construct}"
    );
}

#[test]
fn test_lsp_offers_a_client_creating_files_to_migrate_a_sphinx_project() {
    // Given — a Sphinx project, and a client taking edits that create files
    let root = std::env::temp_dir().join("rinx_lsp_stdio_migrate");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("conf.py"), "project = 'Demo'\n").expect("write");
    std::fs::write(root.join("index.rst"), "Home\n====\n").expect("write");
    let conf = format!("file://{}", root.join("conf.py").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {"workspace": {"workspaceEdit": {
            "documentChanges": true, "resourceOperations": ["create"],
        }}},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}

    // When
    server.request(
        2,
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": conf },
            "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 0 } },
            "context": { "diagnostics": [], "only": ["source"] },
        }),
    );
    let actions = loop {
        if let Message::Response(response) = server.receive() {
            break response.response_result.expect("code actions");
        }
    };

    // Then — it creates the build file first, and writes it
    assert_eq!(actions[0]["kind"], "source.migrateToRinx");
    let operations = &actions[0]["edit"]["documentChanges"];
    let build = format!("file://{}", root.join("BUILD.bazel").display());
    assert_eq!(operations[0]["kind"], "create");
    assert_eq!(operations[0]["uri"], build);
    assert_eq!(operations[1]["textDocument"]["uri"], build);
    assert!(
        operations[1]["edits"][0]["newText"]
            .as_str()
            .is_some_and(|text| text.contains("rinx_library(")),
        "{operations}"
    );
}

#[test]
fn test_lsp_lowers_what_a_sphinx_projects_extensions_explain() {
    // Given — a project declaring autodoc, and an extension no profile models
    let root = std::env::temp_dir().join("rinx_lsp_stdio_extensions");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("conf.py"),
        "extensions = ['sphinx.ext.autodoc', 'my_ext']\n",
    )
    .expect("write");
    let text = "Home\n====\n\n.. automodule:: spam\n";
    std::fs::write(root.join("index.rst"), text).expect("write");
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));

    // When — reading up to the ready status, then opening the document
    let mut shown = Vec::new();
    loop {
        match server.receive() {
            Message::Notification(notification)
                if notification.method == "rinx/status"
                    && notification.params["state"] == "ready" =>
            {
                break;
            }
            Message::Notification(notification) if notification.method == "window/showMessage" => {
                shown.push(notification.params);
            }
            _ => {}
        }
    }
    let uri = format!("file://{}", root.join("index.rst").display());
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": uri, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    let published = std::iter::from_fn(|| match server.receive() {
        Message::Notification(notification) => Some(notification),
        _ => None,
    })
    .filter(|notification| notification.method == "textDocument/publishDiagnostics")
    .map(|notification| notification.params)
    .find(|published| published["uri"] == uri.as_str())
    .expect("the document is published");

    // Then — the unmodelled extension is named once, as information, and the
    // directive autodoc provides is information too
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0]["type"], 3);
    assert!(
        shown[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("`my_ext`")),
        "{shown:?}"
    );
    assert_eq!(published["diagnostics"][0]["code"], "directive.unknown");
    assert_eq!(published["diagnostics"][0]["severity"], 3);
}

#[test]
fn test_lsp_completes_a_label_defined_in_another_document() {
    // Given — a scanned folder whose `setup.rst` labels a section
    let root = std::env::temp_dir().join("rinx_lsp_stdio_completion");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        ".. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "restructuredtext", "version": 1,
            "text": "See :ref:`\n",
        }}),
    );
    server.published_until(&notes);

    // When
    server.request(
        2,
        "textDocument/completion",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 10 },
        }),
    );
    let completed = server.response();

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(
        capabilities["completionProvider"]["triggerCharacters"],
        json!(["`", "<", "/", ".", ":", " ", "{", "(", "#"])
    );
    let list = completed.response_result.expect("a completion");
    assert_eq!(list["isIncomplete"], false);
    assert_eq!(list["items"][0]["label"], "install");
    assert_eq!(list["items"][0]["detail"], "Installing");
}

#[test]
fn test_lsp_completes_a_directive_s_name_as_a_snippet_and_its_options() {
    // Given — a client taking snippets, typing an option of a toctree
    let root = std::env::temp_dir().join("rinx_lsp_stdio_directive_completion");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": { "textDocument": { "completion": {
            "completionItem": { "snippetSupport": true },
        }}},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": ".. toctree::\n   :max\n\n.. no\n",
        }}),
    );
    server.published_until(&index);

    // When — after `:max`, then after `.. no`
    let mut complete = |id: i32, line: u32, character: u32| {
        server.request(
            id,
            "textDocument/completion",
            json!({
                "textDocument": { "uri": index },
                "position": { "line": line, "character": character },
            }),
        );
        let completed = server.response();
        completed.response_result.expect("a completion")["items"]
            .as_array()
            .expect("items")
            .clone()
    };
    let options = complete(2, 1, 7);
    let names = complete(3, 3, 5);

    // Then
    let maxdepth = options
        .iter()
        .find(|item| item["label"] == "maxdepth")
        .expect("`:maxdepth:` is offered");
    assert_eq!(maxdepth["textEdit"]["newText"], "maxdepth: ");
    let note = names
        .iter()
        .find(|item| item["label"] == "note")
        .expect("`note` is offered");
    assert_eq!(note["textEdit"]["newText"], "note::\n\n   $0");
    assert_eq!(note["insertTextFormat"], 2);
}

#[test]
fn test_lsp_completes_a_role_s_name_as_a_snippet() {
    // Given — a client taking snippets, typing a role below a `.. role::`
    let root = std::env::temp_dir().join("rinx_lsp_stdio_role_name_completion");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": { "textDocument": { "completion": {
            "completionItem": { "snippetSupport": true },
        }}},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": ".. role:: python(code)\n\nSee :\n",
        }}),
    );
    server.published_until(&index);

    // When — after `See :`
    server.request(
        2,
        "textDocument/completion",
        json!({
            "textDocument": { "uri": index },
            "position": { "line": 2, "character": 5 },
        }),
    );
    let completed = server.response();

    // Then
    let items = completed.response_result.expect("a completion")["items"]
        .as_array()
        .expect("items")
        .clone();
    let reference = items
        .iter()
        .find(|item| item["label"] == "ref")
        .expect("`ref` is offered");
    assert_eq!(reference["textEdit"]["newText"], "ref:`$1`$0");
    assert_eq!(reference["insertTextFormat"], 2);
    assert!(items.iter().any(|item| item["label"] == "python"));
}

#[test]
fn test_lsp_completes_a_method_by_its_name_in_the_current_class() {
    // Given — a method of class `pkg.Box`, referenced inside that class
    let root = std::env::temp_dir().join("rinx_lsp_stdio_target_completion");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": ".. py:module:: pkg\n\n.. py:class:: Box\n\n   .. py:method:: open()\n\n   See :py:meth:`\n",
        }}),
    );
    server.published_until(&index);

    // When — after `:py:meth:` and its backtick
    server.request(
        2,
        "textDocument/completion",
        json!({
            "textDocument": { "uri": index },
            "position": { "line": 6, "character": 17 },
        }),
    );
    let completed = server.response();

    // Then
    let list = completed.response_result.expect("a completion");
    assert_eq!(list["isIncomplete"], true);
    assert_eq!(list["items"][0]["label"], "open");
    assert_eq!(list["items"][0]["detail"], "pkg.Box.open");
    assert_eq!(list["items"][0]["textEdit"]["newText"], "open");
}

#[test]
fn test_lsp_shows_where_a_reference_leads_on_hover() {
    // Given — a scanned folder whose `setup.rst` labels a section
    let root = std::env::temp_dir().join("rinx_lsp_stdio_hover");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        ".. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "restructuredtext", "version": 1,
            "text": "See :ref:`install`.\n",
        }}),
    );
    server.published_until(&notes);

    // When
    server.request(
        2,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 8 },
        }),
    );
    let hovered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the hover");

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["hoverProvider"], true);
    let hover = hovered.response_result.expect("a hover");
    assert_eq!(hover["contents"]["kind"], "markdown");
    let markdown = hover["contents"]["value"].as_str().expect("markdown");
    assert!(
        markdown.starts_with("**Installing**\n\n[setup\\.rst](file://"),
        "{markdown}"
    );
    assert_eq!(
        hover["range"]["start"],
        json!({ "line": 0, "character": 4 })
    );
}

#[test]
fn test_lsp_previews_an_open_documents_page_naming_its_lines() {
    // Given — a scanned folder whose root document names `setup.rst`
    let root = std::env::temp_dir().join("rinx_lsp_stdio_preview");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("setup.rst"), "Installing\n==========\n").expect("write");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": "Home\n====\n\n.. toctree::\n\n   setup\n",
        }}),
    );

    // When
    server.request(
        2,
        "rinx/preview",
        json!({ "textDocument": { "uri": index }, "sourceLines": true }),
    );
    let previewed = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the preview");

    // Then — the default template, with the sidebar naming the other title
    let page = previewed.response_result.expect("a page");
    let html = page["html"].as_str().expect("html");
    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    assert!(html.contains("<title>Home"), "{html}");
    assert!(html.contains("Installing"), "{html}");
    // …and each block naming the line it was written on, as asked
    assert!(html.contains("<h1 data-source-line=\"0\""), "{html}");
}

#[test]
fn test_lsp_follows_a_link_of_the_preview_to_its_source() {
    // Given — a scanned folder whose `setup.rst` labels a section
    let root = std::env::temp_dir().join("rinx_lsp_stdio_preview_link");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        ".. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1,
            "text": "Home\n====\n\nSee :ref:`install`.\n",
        }}),
    );

    // When
    server.request(
        2,
        "rinx/previewLink",
        json!({ "textDocument": { "uri": index }, "href": "setup.html#install" }),
    );
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the link's target");

    // Then
    assert_eq!(
        answered.response_result.expect("a target"),
        json!({
            "kind": "document",
            "uri": format!("file://{}", root.join("setup.rst").display()),
            "fragment": "install",
        })
    );
}

#[test]
fn test_lsp_opens_the_line_a_reference_leads_to() {
    // Given — a scanned folder whose `setup.rst` labels a section on its
    // third line
    let root = std::env::temp_dir().join("rinx_lsp_stdio_definition");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        "Intro.\n\n.. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "restructuredtext", "version": 1,
            "text": "See :ref:`install`.\n",
        }}),
    );
    server.published_until(&notes);

    // When
    server.request(
        2,
        "textDocument/definition",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 8 },
        }),
    );
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the definition");

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["definitionProvider"], true);
    let location = answered.response_result.expect("a definition");
    assert_eq!(
        location["uri"],
        format!("file://{}", root.join("setup.rst").display())
    );
    assert_eq!(
        location["range"],
        json!({
            "start": { "line": 2, "character": 0 },
            "end": { "line": 2, "character": 12 },
        })
    );
}

#[test]
fn test_lsp_lists_every_use_of_the_label_a_reference_leads_to() {
    // Given — a scanned folder whose `setup.rst` labels a section, and whose
    // `guide.rst`, never opened, uses the label too
    let root = std::env::temp_dir().join("rinx_lsp_stdio_references");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        "Intro.\n\n.. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    std::fs::write(root.join("guide.rst"), "First :ref:`install`.\n").expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "restructuredtext", "version": 1,
            "text": "See :ref:`install`.\n",
        }}),
    );
    server.published_until(&notes);

    // When
    server.request(
        2,
        "textDocument/references",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 8 },
            "context": { "includeDeclaration": false },
        }),
    );
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the references");

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["referencesProvider"], true);
    let line = |line: u32, start: u32, end: u32| {
        json!({
            "start": { "line": line, "character": start },
            "end": { "line": line, "character": end },
        })
    };
    assert_eq!(
        answered.response_result.expect("references"),
        json!([
            {
                "uri": format!("file://{}", root.join("guide.rst").display()),
                "range": line(0, 6, 20),
            },
            { "uri": notes, "range": line(0, 4, 18) },
        ])
    );
}

#[test]
fn test_lsp_prepares_and_renames_a_label_in_every_document_using_it() {
    // Given — a client preparing its renames and taking document changes,
    // over a folder whose `guide.rst`, never opened, uses the label
    let root = std::env::temp_dir().join("rinx_lsp_stdio_rename");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("setup.rst"), "Intro.\n\n.. _install:\n\nText.\n").expect("write");
    std::fs::write(root.join("guide.rst"), "First :ref:`install`.\n").expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {
            "textDocument": { "rename": { "prepareSupport": true } },
            "workspace": { "workspaceEdit": { "documentChanges": true } },
        },
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "restructuredtext", "version": 3,
            "text": "See :ref:`Install`.\n",
        }}),
    );
    server.published_until(&notes);
    let mut answer = |id: i32, method: &str, params: serde_json::Value| {
        server.request(id, method, params);
        std::iter::from_fn(|| Some(server.receive()))
            .find_map(|message| match message {
                Message::Response(response) => Some(response),
                _ => None,
            })
            .expect("an answer")
    };

    // When
    let at = json!({ "textDocument": { "uri": notes }, "position": { "line": 0, "character": 8 } });
    let prepared = answer(2, "textDocument/prepareRename", at.clone());
    let mut rename = at;
    rename["newName"] = json!("setup");
    let renamed = answer(3, "textDocument/rename", rename);
    let refused = answer(
        4,
        "textDocument/rename",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 8 },
            "newName": "a<b",
        }),
    );

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(
        capabilities["renameProvider"],
        json!({ "prepareProvider": true })
    );
    let line = |line: u32, start: u32, end: u32| {
        json!({
            "start": { "line": line, "character": start },
            "end": { "line": line, "character": end },
        })
    };
    assert_eq!(
        prepared.response_result.expect("prepared"),
        json!({ "range": line(0, 10, 17), "placeholder": "Install" })
    );
    let edit = |file: &str, version: serde_json::Value, range: serde_json::Value| {
        json!({
            "textDocument": {
                "uri": format!("file://{}", root.join(file).display()),
                "version": version,
            },
            "edits": [{ "range": range, "newText": "setup" }],
        })
    };
    assert_eq!(
        renamed.response_result.expect("renamed"),
        json!({ "documentChanges": [
            edit("guide.rst", json!(null), line(0, 12, 19)),
            edit("notes.rst", json!(3), line(0, 10, 17)),
            edit("setup.rst", json!(null), line(2, 4, 11)),
        ]})
    );
    let error = refused.response_result.expect_err("refused");
    assert_eq!(error.code, -32803);
    assert!(error.message.contains("angle bracket"), "{}", error.message);
}

#[test]
fn test_lsp_searches_the_definitions_of_documents_no_editor_holds_open() {
    // Given — a scanned folder whose `setup.rst`, never opened, labels a
    // section
    let root = std::env::temp_dir().join("rinx_lsp_stdio_workspace_symbols");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("setup.rst"),
        "Intro.\n\n.. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}

    // When
    server.request(2, "workspace/symbol", json!({ "query": "instal" }));
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the symbols");

    // Then — the label first, then the section, each where it was written
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["workspaceSymbolProvider"], true);
    let setup = format!("file://{}", root.join("setup.rst").display());
    let line = |line: u32, end: u32| {
        json!({
            "start": { "line": line, "character": 0 },
            "end": { "line": line, "character": end },
        })
    };
    assert_eq!(
        answered.response_result.expect("symbols"),
        json!([
            {
                "name": "install", "kind": 20, "containerName": "setup",
                "location": { "uri": setup, "range": line(2, 12) },
            },
            {
                "name": "Installing", "kind": 15, "containerName": "setup",
                "location": { "uri": setup, "range": line(4, 10) },
            },
        ])
    );
}

#[test]
fn test_lsp_outlines_an_open_document_nested_for_a_client_taking_it() {
    // Given — a client taking nested symbols, with a document open
    let root = std::env::temp_dir().join("rinx_lsp_stdio_outline");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let guide = format!("file://{}", root.join("guide.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": { "textDocument": { "documentSymbol": {
            "hierarchicalDocumentSymbolSupport": true,
        }}},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": guide, "languageId": "restructuredtext", "version": 1,
            "text": "Guide\n=====\n\nInstall\n-------\n",
        }}),
    );
    server.published_until(&guide);

    // When
    server.request(
        2,
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": guide } }),
    );
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the outline");

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["documentSymbolProvider"], true);
    let outline = answered.response_result.expect("an outline");
    assert_eq!(outline[0]["name"], "Guide");
    assert_eq!(outline[0]["children"][0]["name"], "Install");
    assert_eq!(
        outline[0]["children"][0]["selectionRange"]["start"],
        json!({ "line": 3, "character": 0 })
    );
}

#[test]
fn test_lsp_folds_and_colours_an_open_document() {
    // Given — a document open in a workspace folder
    let root = std::env::temp_dir().join("rinx_lsp_stdio_folding_and_tokens");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let guide = format!("file://{}", root.join("guide.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": guide, "languageId": "restructuredtext", "version": 1,
            "text": "Guide\n=====\n\n.. note::\n\n   See :ref:`install`.\n",
        }}),
    );
    server.published_until(&guide);

    // When
    server.request(
        2,
        "textDocument/foldingRange",
        json!({ "textDocument": { "uri": guide } }),
    );
    server.request(
        3,
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": guide } }),
    );
    let mut answers =
        std::iter::from_fn(|| Some(server.receive())).filter_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        });
    let folded = answers.next().expect("the folding ranges");
    let coloured = answers.next().expect("the tokens");

    // Then — the section and the note fold; the directive, the role and its
    // target are coloured, as the legend lists them
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(capabilities["foldingRangeProvider"], true);
    let legend = &capabilities["semanticTokensProvider"]["legend"]["tokenTypes"];
    assert_eq!(legend[0], "directive");
    assert_eq!(
        folded.response_result.expect("ranges"),
        json!([
            { "startLine": 0, "endLine": 5 },
            { "startLine": 3, "endLine": 5 },
        ])
    );
    assert_eq!(
        coloured.response_result.expect("tokens")["data"],
        json!([3, 3, 6, 0, 0, 2, 7, 5, 2, 0, 0, 6, 7, 3, 0])
    );
}

#[test]
fn test_lsp_underlines_a_reference_to_a_label_no_document_defines() {
    // Given — a workspace folder whose document references a missing label
    let root = std::env::temp_dir().join("rinx_lsp_stdio_broken_reference");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let text = "Title\n=====\n\nSee :ref:`install`.\n";
    std::fs::write(root.join("index.rst"), text).expect("write");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));

    // When — opened; the render tier follows once the client is quiet
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    let rendered = std::iter::from_fn(|| match server.receive() {
        Message::Notification(notification) => Some(notification),
        _ => None,
    })
    .filter(|notification| notification.method == "textDocument/publishDiagnostics")
    .map(|notification| notification.params)
    .find(|published| !codes(published).is_empty())
    .expect("a publish with diagnostics");

    // Then
    assert_eq!(rendered["uri"], index.as_str());
    assert_eq!(codes(&rendered), vec!["link.broken-ref"]);
    assert_eq!(rendered["diagnostics"][0]["range"]["start"]["line"], 3);
    assert_eq!(
        rendered["diagnostics"][0]["message"],
        "broken ref 'install'"
    );
}

#[test]
fn test_lsp_watches_the_workspace_and_breaks_a_reference_to_a_deleted_file() {
    // Given — a scanned folder whose open `index.rst` refers to `setup.rst`,
    // and a client that registers file watchers on request
    let root = std::env::temp_dir().join("rinx_lsp_stdio_watched_files");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("setup.rst"), "Setup\n=====\n").expect("write");
    let text = "Home\n====\n\nSee :doc:`setup`.\n";
    std::fs::write(root.join("index.rst"), text).expect("write");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {
            "workspace": { "didChangeWatchedFiles": { "dynamicRegistration": true } },
        },
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));
    let registration = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Request(request) if request.method == "client/registerCapability" => {
                Some(request)
            }
            _ => None,
        })
        .expect("the watcher's registration");
    while !matches!(
        server.receive(),
        Message::Notification(notification)
            if notification.method == "rinx/status" && notification.params["state"] == "ready"
    ) {}
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    server.published_until(&index);

    // When — the file is deleted, and the client's watcher reports it
    std::fs::remove_file(root.join("setup.rst")).expect("remove");
    server.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{
            "uri": format!("file://{}", root.join("setup.rst").display()),
            "type": 3,
        }]}),
    );
    let rendered = std::iter::from_fn(|| match server.receive() {
        Message::Notification(notification) => Some(notification),
        _ => None,
    })
    .filter(|notification| notification.method == "textDocument/publishDiagnostics")
    .map(|notification| notification.params)
    .find(|published| !codes(published).is_empty())
    .expect("a publish with diagnostics");

    // Then
    assert_eq!(
        registration.params["registrations"][0]["method"],
        "workspace/didChangeWatchedFiles"
    );
    assert_eq!(rendered["uri"], index.as_str());
    assert_eq!(codes(&rendered), vec!["link.broken-doc"]);
}

#[test]
fn test_lsp_asks_its_client_for_an_inventory_and_resolves_into_it() {
    // Given — a Sphinx project linking into Python's documentation, and a
    // client that downloads inventories
    let root = std::env::temp_dir().join("rinx_lsp_stdio_inventory");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("conf.py"),
        "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = {'python': ('https://docs.python.org/3/', None)}\n",
    )
    .expect("write");
    let text = "Home\n====\n\nSee :py:class:`dict`.\n";
    std::fs::write(root.join("index.rst"), text).expect("write");
    let saved = root.join(".cache").join("python.inv");
    std::fs::create_dir_all(saved.parent().expect("a parent")).expect("mkdir");
    let inventory = rinx_inventory::Inventory {
        project: "Python".to_string(),
        version: "3.14".to_string(),
        entries: vec![rinx_inventory::InventoryEntry {
            name: "dict".to_string(),
            entry_type: rinx_inventory::EntryType::new("py:class").expect("a type"),
            priority: 1,
            uri: "library/stdtypes.html#$".to_string(),
            display_name: None,
        }],
    };
    std::fs::write(&saved, rinx_inventory::write_inventory(&inventory)).expect("write");
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "initializationOptions": { "fetchInventories": true },
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));

    // When — the server asks, and the client answers with the file it saved
    let asked = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Request(request) if request.method == "rinx/fetchInventory" => Some(request),
            _ => None,
        })
        .expect("the inventory's request");
    server.send(lsp_server::Response::new_ok(
        asked.id.clone(),
        json!({ "path": saved }),
    ));
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    server.published_until(&index);
    server.request(
        2,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": index },
            "position": { "line": 3, "character": 16 },
        }),
    );
    let hovered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the hover");

    // Then
    assert_eq!(
        asked.params,
        json!({ "url": "https://docs.python.org/3/objects.inv", "cacheLimitDays": 5 })
    );
    let hover = hovered.response_result.expect("a hover");
    let markdown = hover["contents"]["value"].as_str().expect("markdown");
    assert!(
        markdown.contains("<https://docs.python.org/3/library/stdtypes.html#dict>"),
        "{markdown}"
    );
}

/// Writes `text` to `path` as an executable script.
///
/// The file is written by a `/bin/sh` child rather than by this process:
/// while a test holds the file open for writing, another test thread's
/// fork inherits that descriptor until its exec, and running the script in
/// that window fails with `ETXTBSY` ("Text file busy"). A child's
/// descriptor is gone once it has exited.
#[cfg(unix)]
fn write_executable_script(path: &std::path::Path, text: &str) {
    use std::io::Write;
    let mut writer = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("spawn /bin/sh");
    writer
        .stdin
        .take()
        .expect("a stdin pipe")
        .write_all(text.as_bytes())
        .expect("write the script");
    assert!(
        writer.wait().expect("wait").success(),
        "wrote {}",
        path.display()
    );
}

#[cfg(unix)]
#[test]
fn test_lsp_runs_conf_py_in_the_interpreter_its_client_names() {
    // Given — a project computing its root document, and an interpreter
    // standing in for Python, printing what running `conf.py` would
    let root = std::env::temp_dir().join("rinx_lsp_stdio_conf_run");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(
        root.join("conf.py"),
        "import os\nroot_doc = os.getenv('ROOT', 'contents')\n",
    )
    .expect("write");
    std::fs::write(root.join("contents.rst"), "Home\n====\n").expect("write");
    let python = root.join(".bin").join("python");
    std::fs::create_dir_all(python.parent().expect("a parent")).expect("mkdir");
    write_executable_script(
        &python,
        "#!/bin/sh\ncat <<'EOF'\n{\"values\": {\"root_doc\": \"'contents'\"}}\nEOF\n",
    );
    let conf = format!("file://{}", root.join("conf.py").display());
    let mut server = Server::spawn();
    server.initialize_with(json!({
        "capabilities": {},
        "initializationOptions": { "evaluateConf": true },
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
    }));

    // When — the server asks, and the client names the interpreter
    let asked = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Request(request) if request.method == "rinx/confInterpreter" => Some(request),
            _ => None,
        })
        .expect("the interpreter's request");
    server.send(lsp_server::Response::new_ok(
        asked.id.clone(),
        json!({ "path": python }),
    ));
    let mut conf_published = None;
    let ran = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics"
                    && notification.params["uri"] == conf.as_str() =>
            {
                conf_published = Some(notification.params);
                None
            }
            Message::Notification(notification)
                if notification.method == "rinx/status"
                    && notification.params["projects"][0]["executedWith"].is_string() =>
            {
                Some(notification.params)
            }
            _ => None,
        })
        .expect("the status after the run");

    // Then — the run's value replaced the reading's warning
    assert_eq!(asked.params, json!({ "conf": conf }));
    assert_eq!(
        ran["projects"][0]["executedWith"],
        python.display().to_string()
    );
    assert_eq!(
        conf_published.expect("conf.py is published again")["diagnostics"],
        json!([])
    );
}

#[test]
fn test_lsp_serves_a_client_announcing_only_what_the_protocol_requires() {
    // Given — what an editor other than VS Code may send: a `rootUri` and no
    // folders, no progress, no watcher registration, no initialization
    // options, and a list of encodings led by one the server does not speak;
    // the folder is a Bazel workspace, whose manifests such a client is never
    // asked for
    let root = std::env::temp_dir().join("rinx_lsp_stdio_minimal_client");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    std::fs::write(root.join("MODULE.bazel"), "").expect("write");
    std::fs::write(
        root.join("setup.rst"),
        ".. _install:\n\nInstalling\n==========\n",
    )
    .expect("write");
    let notes = format!("file://{}", root.join("notes.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": { "general": { "positionEncodings": ["utf-8", "utf-32"] } },
        "rootUri": format!("file://{}", root.display()),
    }));
    let mut before_ready = Vec::new();
    loop {
        let message = server.receive();
        let ready = matches!(
            &message,
            Message::Notification(notification)
                if notification.method == "rinx/status" && notification.params["state"] == "ready"
        );
        before_ready.push(message);
        if ready {
            break;
        }
    }

    // When — a document referencing a label of the scanned folder after a
    // character outside the Basic Multilingual Plane, then a hover on it
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": notes, "languageId": "rst", "version": 1,
            "text": "\u{1F600} See :ref:`install`.\n\n.. foo::\n",
        }}),
    );
    let published = server.published_until(&notes);
    server.request(
        2,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": notes },
            "position": { "line": 0, "character": 9 },
        }),
    );
    let mut after_open = Vec::new();
    let hovered = loop {
        match server.receive() {
            Message::Response(response) => break response,
            other => after_open.push(other),
        }
    };

    // Then — UTF-32 is agreed, the root is scanned, and the server asks the
    // client for nothing it did not announce
    let result = initialized.response_result.expect("initialized");
    assert_eq!(result["capabilities"]["positionEncoding"], "utf-32");
    let opened = published.last().expect("the document's diagnostics");
    assert_eq!(codes(opened), vec!["directive.unknown"]);
    let hover = hovered.response_result.expect("a hover");
    let markdown = hover["contents"]["value"].as_str().expect("markdown");
    assert!(markdown.starts_with("**Installing**"), "{markdown}");
    assert_eq!(
        hover["range"]["start"],
        json!({ "line": 0, "character": 6 })
    );
    let requests: Vec<_> = before_ready
        .iter()
        .chain(&after_open)
        .filter_map(|message| match message {
            Message::Request(request) => Some(request.method.as_str()),
            _ => None,
        })
        .collect();
    assert!(requests.is_empty(), "{requests:?}");
}

#[test]
fn test_lsp_exits_with_success_after_shutdown_and_exit() {
    // Given
    let mut server = Server::spawn();
    server.initialize(&json!({}));

    // When
    server.request(2, "shutdown", Value::Null);
    let shutdown = server.receive();
    server.notify("exit", Value::Null);
    let status = server.wait();

    // Then
    assert!(
        matches!(&shutdown, Message::Response(response) if response.response_result.is_ok()),
        "{shutdown:?}"
    );
    assert!(status.success(), "{status:?}");
}

#[test]
fn test_lsp_exits_with_failure_on_exit_without_shutdown() {
    // Given
    let mut server = Server::spawn();
    server.initialize(&json!({}));

    // When
    server.notify("exit", Value::Null);
    let status = server.wait();

    // Then — the protocol asks for exit code 1
    assert_eq!(status.code(), Some(1));
}

#[test]
fn test_lsp_exits_with_failure_when_its_input_closes_without_shutdown() {
    // Given
    let mut server = Server::spawn();
    server.initialize(&json!({}));

    // When — the editor crashed
    let status = server.wait();

    // Then
    assert_eq!(status.code(), Some(1));
}

#[test]
fn test_lsp_refuses_a_request_before_initialize() {
    // Given
    let mut server = Server::spawn();

    // When
    server.request(7, "textDocument/hover", Value::Null);
    let early = server.receive();
    let initialized = server.initialize(&json!({}));

    // Then
    let Message::Response(early) = early else {
        panic!("expected a response, got {early:?}");
    };
    assert_eq!(
        early.response_result.err().map(|error| error.code),
        Some(ErrorCode::ServerNotInitialized as i32)
    );
    assert!(initialized.response_result.is_ok(), "{initialized:?}");
}

/// The codes `rinx lsp --check` shows for `file` of the fixture
/// `crates/worker/tests/bazel_project/`, checked with `args` after it.
fn bazel_project_codes(args: &[&str], file: &str) -> Vec<String> {
    checked_codes("tests/bazel_project", args, file)
}

/// The codes `rinx lsp --check` shows for `file` of `project`, a directory
/// given from this crate's, checked with `args` after it.
fn checked_codes(project: &str, args: &[&str], file: &str) -> Vec<String> {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(project);
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .args(["lsp", "--check", project.to_str().expect("a UTF-8 path")])
        .args(args)
        .current_dir(&project)
        .output()
        .expect("rinx runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let check: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let uri = format!(
        "file://{}",
        std::fs::canonicalize(project.join(file))
            .expect("the file")
            .display()
    );
    check["published"][uri.as_str()]
        .as_array()
        .map(|diagnostics| {
            diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic["code"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn test_lsp_check_reads_each_library_of_a_bazel_manifest_as_the_build_does() {
    // Given — the fixture's manifest, as `rinx_site`'s `lsp_manifest` output
    // group would write it: an entity library, and a `c`-domain library whose
    // `default_role` is `any`, with an include it does not declare. No toctree
    // names any page, and the site's `root_doc` none of them, which is reported
    // only where there is a site.
    let manifest = ["--manifest", "site.lsp_manifest.json"];

    // When / Then — without the manifest the folder knows none of it
    assert_eq!(
        bazel_project_codes(&[], "reqs/index.rst"),
        ["directive.unknown"]
    );
    assert_eq!(
        bazel_project_codes(&manifest, "reqs/index.rst"),
        ["toctree.orphan-document"]
    );
    // `.. macro::` is the `c` domain's, and a bare `nowhere` a `:any:`
    // reference that resolves nowhere, only under the library's settings
    assert_eq!(
        bazel_project_codes(&[], "api/index.rst"),
        ["directive.unknown"]
    );
    assert_eq!(
        bazel_project_codes(&manifest, "api/index.rst"),
        ["link.broken-any", "toctree.orphan-document"]
    );
    assert_eq!(
        bazel_project_codes(&[], "api/undeclared.rst"),
        Vec::<String>::new()
    );
    assert_eq!(
        bazel_project_codes(&manifest, "api/undeclared.rst"),
        ["include.file-unreadable", "toctree.orphan-document"]
    );
}

#[test]
fn test_lsp_check_reads_the_manifest_of_the_vscode_tests() {
    // Given — the manifest of the extension's own tests, written by hand too.
    // Only CI runs those, and an outdated manifest fails there as a timeout.
    let project = "../../editors/vscode/test-fixtures/bazel/workspace";

    // When
    let codes = checked_codes(
        project,
        &["--manifest", "site.lsp_manifest.json"],
        "reqs/index.rst",
    );

    // Then — its `.. req::` is known, by a schema that only the manifest names
    assert_eq!(codes, Vec::<String>::new());
}

#[test]
fn test_lsp_refuses_an_unknown_argument() {
    // Given / When
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .args(["lsp", "--socket=9000"])
        .stdin(Stdio::null())
        .output()
        .expect("rinx runs");

    // Then
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown flag '--socket=9000'"), "{stderr}");
}

#[test]
fn test_lsp_offers_the_missing_dependency_of_a_toctree_entry() {
    // Given — a Bazel workspace whose `//:index` toctree names a document of
    // `//:guide`, which it does not depend on
    let root = std::env::temp_dir().join("rinx_lsp_stdio_quick_fix");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let text = "Home\n====\n\n.. toctree::\n\n   guide\n";
    let build = "rinx_library(\n    name = \"index\",\n    srcs = [\"index.rst\"],\n)\n";
    let library = |label: &str, src: &str, allowed: &[&str]| {
        json!({
            "label": label, "srcs": [{"source": src, "path": src}], "allowed_docs": allowed,
            "default_domain": "py", "default_role": null, "rst_prolog": null,
            "rst_epilog": null, "entity_schema": null,
        })
    };
    let manifest = json!({
        "version": 3,
        "site": {"label": "//:site", "config": {"source": "rinx.toml"}, "entity_schema": null},
        "inventories": [],
        "libraries": [
            library("//:guide", "guide.rst", &["guide.rst"]),
            library("//:index", "index.rst", &["index.rst"]),
        ],
    });
    for (file, content) in [
        ("MODULE.bazel", "module(name = \"docs\")\n".to_string()),
        ("rinx.toml", String::new()),
        ("BUILD.bazel", build.to_string()),
        ("index.rst", text.to_string()),
        ("guide.rst", "Guide\n=====\n".to_string()),
        ("site.lsp_manifest.json", manifest.to_string()),
    ] {
        std::fs::write(root.join(file), content).expect("write");
    }
    let index = format!("file://{}", root.join("index.rst").display());
    let mut server = Server::spawn();
    let initialized = server.initialize_with(json!({
        "capabilities": {},
        "workspaceFolders": [{"uri": format!("file://{}", root.display()), "name": "docs"}],
        "initializationOptions": {"bazelManifests": true},
    }));
    let asked = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Request(request) if request.method == "rinx/bazelManifests" => Some(request),
            _ => None,
        })
        .expect("the manifests asked for");
    server.send(lsp_server::Response::new_ok(
        asked.id,
        json!({"manifests": [root.join("site.lsp_manifest.json")]}),
    ));
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": index, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    std::iter::from_fn(|| match server.receive() {
        Message::Notification(notification) => Some(notification),
        _ => None,
    })
    .filter(|notification| notification.method == "textDocument/publishDiagnostics")
    .map(|notification| notification.params)
    .find(|published| codes(published).contains(&"toctree.undeclared-dependency"))
    .expect("the entry underlined");

    // When
    server.request(
        2,
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": index },
            "range": { "start": { "line": 5, "character": 3 }, "end": { "line": 5, "character": 3 } },
            "context": { "diagnostics": [] },
        }),
    );
    let answered = std::iter::from_fn(|| Some(server.receive()))
        .find_map(|message| match message {
            Message::Response(response) => Some(response),
            _ => None,
        })
        .expect("the code actions");

    // Then
    let capabilities = &initialized.response_result.expect("initialized")["capabilities"];
    assert_eq!(
        capabilities["codeActionProvider"],
        json!({"codeActionKinds": ["quickfix", "source.migrateToRinx"]})
    );
    let actions = answered.response_result.expect("code actions");
    assert_eq!(actions[0]["title"], "Add //:guide to the deps of //:index");
    assert_eq!(actions[0]["kind"], "quickfix");
    let build_uri = format!("file://{}", root.join("BUILD.bazel").display());
    assert_eq!(
        actions[0]["edit"]["changes"][&build_uri],
        // After the comma ending `    srcs = ["index.rst"],`.
        json!([{
            "range": { "start": { "line": 2, "character": 25 }, "end": { "line": 2, "character": 25 } },
            "newText": "\n    deps = [\":guide\"],",
        }])
    );
}
