//! A Bazel site: what fails its build, and the problems of its libraries.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::support::{
    Findings, documents_build_findings, editor_findings, editor_findings_in, parse_warning,
    parse_warning_location, repository_root, rinx,
};

/// Runs `rinx` with `args` in `directory`, expecting it to fail, and
/// returns what it printed to stderr.
fn failing_rinx(directory: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .args(args)
        .current_dir(directory)
        .output()
        .expect("rinx runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        !output.status.success(),
        "rinx {args:?} succeeded:\n{stderr}"
    );
    stderr
}

/// The `error: path:line:column: code: message` lines among `printed`, by
/// the file under `project` each names.
fn error_findings(project: &Path, printed: &str) -> Findings {
    let mut findings = Findings::new();
    for line in printed.lines() {
        let Some(rest) = line.trim_start().strip_prefix("error: ") else {
            continue;
        };
        let (document, after) = rest.split_once(':').expect("a path");
        findings
            .entry(project.join(document))
            .or_default()
            .insert(parse_warning_location(after));
    }
    findings
}

/// What the build's actions print as errors over the Bazel site in
/// `project`: parsing `drawn.rst` without `diagrams`, validating
/// `index.rst`'s toctree against only itself, and validating the assets of
/// `index.rst`, `guide.rst` and `links.md` against an `_images/` holding
/// `logo.png`.
fn bazel_build_errors(project: &Path, scratch: &Path) -> (Findings, String) {
    let images = scratch.join("_images");
    std::fs::create_dir_all(&images).expect("a scratch directory");
    std::fs::write(images.join("logo.png"), "").expect("a bundled image");
    let ast = |name: &str| {
        scratch
            .join(name)
            .to_str()
            .expect("a UTF-8 path")
            .to_string()
    };
    let mut printed = failing_rinx(
        project,
        &[
            "parse",
            "--input",
            "drawn.rst",
            "--output",
            &ast("drawn.ast"),
        ],
    );
    for document in ["index.rst", "guide.rst", "links.md"] {
        rinx(
            project,
            &[
                "parse",
                "--input",
                document,
                "--output",
                &ast(&format!("{document}.ast")),
            ],
        );
    }
    printed.push_str(&failing_rinx(
        project,
        &[
            "validate_toctree",
            "--input",
            &ast("index.rst.ast"),
            "--output",
            &ast("index.validated.ast"),
            "--allowed",
            "index.rst",
        ],
    ));
    printed.push_str(&failing_rinx(
        project,
        &[
            "validate_assets",
            "--inputs",
            &ast("index.rst.ast"),
            &ast("guide.rst.ast"),
            &ast("links.md.ast"),
            "--image-dir",
            images.to_str().expect("a UTF-8 path"),
        ],
    ));
    (error_findings(project, &printed), printed)
}

/// The errors `rinx lsp --check` shows over `project`, granted its
/// `site.lsp_manifest.json`.
fn editor_errors(project: &Path) -> Findings {
    let (stdout, _) = rinx(
        project,
        &[
            "lsp",
            "--check",
            project.to_str().expect("a UTF-8 path"),
            "--manifest",
            project
                .join("site.lsp_manifest.json")
                .to_str()
                .expect("a UTF-8 path"),
        ],
    );
    let check: Value = serde_json::from_str(&stdout).expect("--check prints JSON");
    let errors: Vec<Value> = check["published"]
        .as_object()
        .expect("a map of publishes")
        .iter()
        .map(|(uri, diagnostics)| {
            let errors: Vec<&Value> = diagnostics
                .as_array()
                .expect("a diagnostics array")
                .iter()
                .filter(|diagnostic| diagnostic["severity"] == 1)
                .collect();
            json!({ "uri": uri, "diagnostics": errors })
        })
        .collect();
    editor_findings(&errors)
}

#[test]
fn test_the_editor_fails_where_the_build_fails() {
    // Given a Bazel site whose documents use what their libraries did not
    // declare: a toctree entry outside `deps`, a diagram without
    // `diagrams = True`, an image, a download and a file linked in Markdown
    // that no library bundles — and an
    // image another library of the site bundles, which is no mistake
    let project = repository_root().join("crates/worker/tests/parity_bazel");
    let scratch =
        std::env::temp_dir().join(format!("rinx_lsp_parity_bazel_{}", std::process::id()));

    // When — the build's own actions fail, each on its own mistake, and the
    // server checks the folder under the site's manifest
    let (build, printed) = bazel_build_errors(&project, &scratch);
    let editor = editor_errors(&project);
    let _ = std::fs::remove_dir_all(&scratch);

    // Then — every mistake, each once, and nothing else
    let codes: Vec<&str> = build
        .values()
        .flatten()
        .map(|(_, _, code)| code.as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "uml.diagrams-disabled",
            "toctree.undeclared-dependency",
            "image.undeclared",
            "download.undeclared",
            "download.undeclared",
        ],
        "{printed}"
    );
    assert_eq!(editor, build);
}

#[test]
fn test_the_editor_knows_the_search_page_of_a_site_whose_manifest_has_one() {
    // Given a site with search, one of whose documents links the search page
    let project = repository_root().join("crates/worker/tests/parity_bazel");

    // When
    let editor = editor_findings_in(&project, &["guide.rst"]);

    // Then — no broken reference, as the build reports none
    assert_eq!(editor, Findings::new());
}

#[test]
fn test_the_editor_reports_the_broken_links_of_markdown_as_the_build_does() {
    // Given a document with a link of each kind that leads nowhere, and some
    // that lead to a document, a label, a heading and a declared file
    let project = repository_root().join("crates/worker/tests/parity_bazel");
    let scratch =
        std::env::temp_dir().join(format!("rinx_lsp_parity_links_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("a scratch directory");

    // When
    let documents = ["links.md", "guide.rst"];
    let declared = ["--search", "--download", "table.csv"];
    let build = documents_build_findings(&project, &documents, &[], &declared, &scratch);
    let editor = editor_findings_in(&project, &["links.md"]);
    let _ = std::fs::remove_dir_all(&scratch);

    // Then
    let links = &build[&project.join("links.md")];
    let markdown = |line, column| (line, column, "link.broken-markdown".to_string());
    assert_eq!(
        *links,
        BTreeSet::from([
            markdown(7, 30),
            markdown(8, 8),
            markdown(8, 32),
            markdown(9, 42),
            markdown(10, 32),
            (11, 28, "link.broken-inventory".to_string()),
        ])
    );
    // — but the file that has to be in `downloads`, which is an error and
    // has its own test
    let undeclared = "download.undeclared";
    let editor: BTreeSet<_> = editor[&project.join("links.md")]
        .iter()
        .filter(|(_, _, code)| code != undeclared)
        .cloned()
        .collect();
    assert_eq!(editor, *links);
}

#[test]
fn test_the_editor_places_a_templated_documents_warnings_as_the_build_does() {
    // Given a library rendering its document as a Jinja template, which
    // renders a three-line template in above a mistake of its own, the
    // template holding another
    let project = repository_root().join("crates/worker/tests/parity_bazel");
    let scratch =
        std::env::temp_dir().join(format!("rinx_lsp_parity_jinja_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("a scratch directory");

    // When — the build parses it as `rinx_library(jinja = True, ...)` has
    // it parsed, and the server checks the folder under the site's manifest
    let (_, printed) = rinx(
        &project,
        &[
            "parse",
            "--input",
            "templated.rst",
            "--output",
            scratch
                .join("templated.ast")
                .to_str()
                .expect("a UTF-8 path"),
            "--jinja",
            "--jinja-context",
            "release=0.1",
        ],
    );
    let mut build = Findings::new();
    for line in printed.lines() {
        if let Some((path, finding)) = parse_warning(line, Path::new("templated.rst")) {
            build.entry(project.join(path)).or_default().insert(finding);
        }
    }
    let editor = editor_findings_in(&project, &["templated.rst", "_templates/header.rst"]);
    let _ = std::fs::remove_dir_all(&scratch);

    // Then — each on the line it was written on, in the file it was
    // written in
    assert_eq!(
        build,
        Findings::from([
            (
                project.join("_templates/header.rst"),
                BTreeSet::from([(2, 0, "directive.unknown".to_string())])
            ),
            (
                project.join("templated.rst"),
                BTreeSet::from([(8, 0, "directive.unknown".to_string())])
            ),
        ]),
        "{printed}"
    );
    assert_eq!(editor, build);
}
