//! Documents without a project: what `rinx parse` warns about.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use lsp_server::Message;
use serde_json::{Value, json};

use super::support::{Findings, editor_findings, parse_warning, repository_root};
use crate::ast_round_trip::ALL_EXTENSIONS;
use crate::lsp_client::Server;

/// Every document, in either format, under `examples/` and `docs/`, plus this
/// test's own fixtures (`crates/worker/tests/parity/`), sorted. The fixtures
/// hold the mistakes a published page must not: the corpus alone has none
/// inside an included fragment, so without them that path would pass for
/// want of anything to compare.
fn corpus(root: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).expect("a readable directory") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                collect(&path, found);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "rst" || extension == "md")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    collect(&root.join("examples"), &mut found);
    collect(&root.join("docs"), &mut found);
    collect(&root.join("crates/worker/tests/parity"), &mut found);
    found.sort();
    found
}

/// `documents`, those first that another one in Markdown includes. An editor
/// shows such a file as the document that includes it reads it, once it knows
/// that one, while the build is asked about the file by itself.
fn included_first(documents: Vec<PathBuf>) -> Vec<PathBuf> {
    let texts = documents.iter().map(std::fs::read_to_string);
    let texts: Vec<String> = texts.map(|text| text.expect("a document")).collect();
    let included: BTreeSet<&str> = texts
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| line.split_once("{include} "))
        .filter_map(|(_, path)| path.rsplit('/').next())
        .collect();
    let is_included = |path: &PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str());
        name.is_some_and(|name| included.contains(name))
    };
    let (mut first, others): (Vec<_>, Vec<_>) = documents.into_iter().partition(is_included);
    first.extend(others);
    first
}

/// What `rinx parse` warns about in `document` and the files it includes,
/// read off the `warning: path:line:column: code: message` lines it prints —
/// with ` (included from …)` after the position for an included file, whose
/// path is absolute because `document`'s is. Markdown is read with the
/// extensions that `config` turns on.
fn build_findings(document: &Path, config: &Path, scratch: &Path) -> Findings {
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .arg("parse")
        .arg("--input")
        .arg(document)
        .arg("--output")
        .arg(scratch.join("parity.ast"))
        // So a diagram is parsed rather than refused: the server has no
        // library to ask whether diagrams are enabled.
        .arg("--diagrams")
        .arg("--parse-config")
        .arg(config)
        .output()
        .expect("rinx parse runs");
    let mut findings = Findings::new();
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        if let Some((path, finding)) = parse_warning(line, document) {
            findings.entry(path).or_default().insert(finding);
        }
    }
    findings
}

/// What `server` shows when it opens `document`, before it has rendered it.
///
/// The document is closed at once. What is said about an open one has its
/// version, so what has none is said last, whenever the server found the time to
/// render. The first word on each file is that of the parse.
fn opened_findings(server: &mut Server, document: &Path) -> Findings {
    let path = document.to_str().expect("a UTF-8 path");
    assert!(
        path.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)),
        "{path} would need percent-encoding in its URI"
    );
    let uri = format!("file://{path}");
    let text = std::fs::read_to_string(document).expect("a readable document");
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": uri, "languageId": "restructuredtext", "version": 1, "text": text,
        }}),
    );
    server.notify(
        "textDocument/didClose",
        json!({ "textDocument": { "uri": uri } }),
    );
    let mut first: BTreeMap<String, Value> = BTreeMap::new();
    loop {
        let published = server.published_until(&uri);
        let is_closed = published
            .iter()
            .any(|it| it["uri"] == uri.as_str() && it["version"].is_null());
        for file in published {
            let name = file["uri"].as_str().expect("a uri").to_string();
            first.entry(name).or_insert(file);
        }
        if is_closed {
            let first: Vec<Value> = first.into_values().collect();
            return editor_findings(&first);
        }
    }
}

#[test]
fn test_the_editor_reports_what_the_build_reports() {
    // Given — two servers that count columns in characters as a warning does:
    // one without a project for reStructuredText, and one over a Sphinx project
    // in which this repository lies, since Markdown is read nowhere else
    let root = repository_root();
    let documents = included_first(corpus(&root));
    assert!(
        documents.len() > 50,
        "the corpus went missing: {documents:?}"
    );
    let scratch = std::env::temp_dir().join(format!("rinx_lsp_parity_{}", std::process::id()));
    let project = scratch.join("project");
    std::fs::create_dir_all(&project).expect("a scratch directory");
    let config = scratch.join("parser.toml");
    std::fs::write(&config, ALL_EXTENSIONS).expect("the configuration");
    let settings = ALL_EXTENSIONS.replace("[myst]\n", "myst_");
    let conf = format!("extensions = ['myst_parser']\n{settings}");
    std::fs::write(project.join("conf.py"), conf).expect("conf.py");
    let linked = project.join("repository");
    std::os::unix::fs::symlink(&root, &linked).expect("a link to the repository");
    let encodings = json!({ "positionEncodings": ["utf-32"] });
    let mut without_project = Server::spawn();
    without_project.initialize(&json!({ "general": encodings }));
    let mut with_project = Server::spawn();
    let folder = format!("file://{}", project.display());
    with_project.initialize_with(json!({
        "capabilities": { "general": encodings },
        "workspaceFolders": [{ "uri": folder, "name": "project" }],
    }));
    // Until it has found the project it says nothing about Markdown.
    let is_ready = |message: Message| {
        matches!(message, Message::Notification(it)
            if it.method == "rinx/status" && it.params["state"] == "ready")
    };
    while !is_ready(with_project.receive()) {}

    // When
    let mut mismatches = String::new();
    for document in &documents {
        let relative = document
            .strip_prefix(&root)
            .expect("a file of the repository");
        let is_markdown = document.extension().is_some_and(|it| it == "md");
        let (server, document) = if is_markdown {
            (&mut with_project, linked.join(relative))
        } else {
            (&mut without_project, document.clone())
        };
        let editor = opened_findings(server, &document);
        let build = build_findings(&document, &config, &scratch);

        // Then — collected, so one run lists every document that disagrees
        if build != editor {
            let _ = writeln!(
                mismatches,
                "{}:\n  build:  {build:?}\n  editor: {editor:?}",
                relative.display(),
            );
        }
    }
    let _ = std::fs::remove_file(&linked);
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        mismatches.is_empty(),
        "the editor and the build disagree:\n{mismatches}"
    );
}
