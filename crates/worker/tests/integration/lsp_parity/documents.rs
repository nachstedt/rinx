//! Documents without a project: what `rinx parse` warns about.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use super::support::{Findings, editor_findings, parse_warning, repository_root};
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

/// What `rinx parse` warns about in `document` and the files it includes,
/// read off the `warning: path:line:column: code: message` lines it prints —
/// with ` (included from …)` after the position for an included file, whose
/// path is absolute because `document`'s is.
fn build_findings(document: &Path, scratch: &Path) -> Findings {
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .arg("parse")
        .arg("--input")
        .arg(document)
        .arg("--output")
        .arg(scratch.join("parity.ast"))
        // So a diagram is parsed rather than refused: the server has no
        // library to ask whether diagrams are enabled.
        .arg("--diagrams")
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

#[test]
fn test_the_editor_reports_what_the_build_reports() {
    // Given — the server, counting columns in characters as a warning does
    let root = repository_root();
    let documents = corpus(&root);
    assert!(
        documents.len() > 50,
        "the corpus went missing: {documents:?}"
    );
    let scratch = std::env::temp_dir().join(format!("rinx_lsp_parity_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("a scratch directory");
    let mut server = Server::spawn();
    server.initialize(&json!({ "general": { "positionEncodings": ["utf-32"] } }));

    // When
    let mut mismatches = String::new();
    for document in &documents {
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
        let editor = editor_findings(&server.published_until(&uri));
        server.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
        // Closing clears the fragments as well as the document.
        server.published_until(&uri);
        let build = build_findings(document, &scratch);

        // Then — collected, so one run lists every document that disagrees
        if build != editor {
            let relative = document.strip_prefix(&root).unwrap_or(document);
            let _ = writeln!(
                mismatches,
                "{}:\n  build:  {build:?}\n  editor: {editor:?}",
                relative.display(),
            );
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        mismatches.is_empty(),
        "the editor and the build disagree:\n{mismatches}"
    );
}
