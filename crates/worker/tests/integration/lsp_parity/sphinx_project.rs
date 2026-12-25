//! A Sphinx project: what the whole index and the rendered pages tell.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use super::support::{Findings, documents_build_findings, editor_findings, repository_root, rinx};

/// What the build warns about in `project`'s documents, parsing each and
/// indexing them all as a site does — run in `project`, so a document is
/// named as the server names it, against the entity schema `rinx needs_schema`
/// writes from its `ubproject.toml`.
fn project_build_findings(project: &Path, documents: &[&str], scratch: &Path) -> Findings {
    let schema = scratch.join("entities.toml");
    let schema = schema.to_str().expect("a UTF-8 path");
    rinx(
        project,
        &[
            "needs_schema",
            "--ubproject",
            "ubproject.toml",
            "--output",
            schema,
        ],
    );
    let schema = ["--entity-schema", schema];
    documents_build_findings(project, documents, &schema, &["--search"], scratch)
}

#[test]
fn test_the_editor_reports_what_the_index_reports() {
    // Given a project whose mistakes only the whole of it reveals: a toctree
    // entry naming no document, a label two documents define, a need
    // linking to one no document declares, and diagrams the project cannot
    // draw
    let project = repository_root().join("crates/worker/tests/parity_project");
    let scratch =
        std::env::temp_dir().join(format!("rinx_lsp_parity_project_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("a scratch directory");

    // When — the build parses, indexes and renders it; the server checks the
    // folder
    let build = project_build_findings(
        &project,
        &["index.rst", "labels.rst", "needs.rst", "diagrams.rst"],
        &scratch,
    );
    let (stdout, _) = rinx(
        &project,
        &["lsp", "--check", project.to_str().expect("a UTF-8 path")],
    );
    let check: Value = serde_json::from_str(&stdout).expect("--check prints JSON");
    let publishes: Vec<Value> = check["published"]
        .as_object()
        .expect("a map of publishes")
        .iter()
        // `conf.py` shows what the editor reads of the configuration, which
        // has no counterpart in the build.
        .filter(|(uri, _)| {
            Path::new(uri.as_str())
                .extension()
                .is_some_and(|ext| ext == "rst")
        })
        .map(|(uri, diagnostics)| json!({ "uri": uri, "diagnostics": diagnostics }))
        .collect();
    let editor = editor_findings(&publishes);
    let _ = std::fs::remove_dir_all(&scratch);

    // Then — the same, and something: a fixture that reported nothing would
    // pass for want of anything to compare
    let codes: BTreeSet<&str> = build
        .values()
        .flatten()
        .map(|(_, _, code)| code.as_str())
        .collect();
    assert_eq!(
        codes,
        BTreeSet::from([
            "entity-flow.empty-result",
            "entity-sequence.unknown-start",
            "entity.unknown-target",
            "target.duplicate-name",
            "toctree.missing-document",
            "uml.template-error",
            "uml.unknown-entity",
        ])
    );
    // — each finding on the line to change, which a positionless one is not:
    // `:implements:` is `needs.rst`'s eleventh line
    assert!(
        build[&project.join("needs.rst")].contains(&(10, 3, "entity.unknown-target".to_string())),
        "{build:?}"
    );
    // — and a template error on its own line of the template, `diagrams.rst`'s
    // fifteenth, rather than on the directive
    assert!(
        build[&project.join("diagrams.rst")].contains(&(14, 3, "uml.template-error".to_string())),
        "{build:?}"
    );
    assert_eq!(editor, build);
}
