//! Reading what the build prints and the server publishes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// One reported problem: 0-based line, 0-based character column, code.
pub(super) type Finding = (u32, u32, String);

/// What was reported, by the absolute path of the file it is in.
pub(super) type Findings = BTreeMap<PathBuf, BTreeSet<Finding>>;

pub(super) fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root exists")
}

/// The file and finding of one line `rinx parse` printed about `document`,
/// or `None` for a line that is no warning.
pub(super) fn parse_warning(line: &str, document: &Path) -> Option<(PathBuf, Finding)> {
    let rest = line.strip_prefix("warning: ")?;
    let own = format!("{}:", document.display());
    if let Some(rest) = rest.strip_prefix(&own) {
        return Some((document.to_path_buf(), parse_warning_location(rest)));
    }
    let included_from = format!(" (included from {}):", document.display());
    let (location, after) = rest.split_once(&included_from)?;
    let (path, position) = location.split_once(':')?;
    let finding = parse_warning_location(&format!("{position}:{after}"));
    Some((PathBuf::from(path), finding))
}

/// The finding behind the rest of a warning line after `path:`, which is
/// either ` code: message` (no position) or `line:column: code: message`, the
/// column followed by ` (included from page)` in an included file.
pub(super) fn parse_warning_location(rest: &str) -> Finding {
    if let Some(positionless) = rest.strip_prefix(' ') {
        let code = positionless.split(": ").next().unwrap_or_default();
        // The server places a diagnostic without a span at the very start.
        return (0, 0, code.to_string());
    }
    let mut parts = rest.splitn(3, ':');
    let line: u32 = parts.next().and_then(|n| n.parse().ok()).expect("a line");
    let column = parts.next().and_then(|place| place.split(' ').next());
    let column: u32 = column.and_then(|n| n.parse().ok()).expect("a column");
    let code = parts
        .next()
        .and_then(|after| after.trim_start().split(": ").next())
        .expect("a code");
    (line - 1, column - 1, code.to_string())
}

/// What the server publishes, by file, leaving out files with nothing to
/// report as the build's warnings do — and leaving out the summary an
/// `.. include::` carries of its file's problems, which has no code and no
/// counterpart in the build: those problems are compared on the file itself.
pub(super) fn editor_findings(publishes: &[Value]) -> Findings {
    let as_u32 = |value: &Value| u32::try_from(value.as_u64().expect("a number")).unwrap();
    let mut findings = Findings::new();
    for published in publishes {
        let uri = published["uri"].as_str().expect("a uri");
        let path = PathBuf::from(uri.strip_prefix("file://").expect("a file uri"));
        let found: BTreeSet<Finding> = published["diagnostics"]
            .as_array()
            .expect("a diagnostics array")
            .iter()
            .filter(|diagnostic| diagnostic.get("code").is_some())
            .map(|diagnostic| {
                let start = &diagnostic["range"]["start"];
                (
                    as_u32(&start["line"]),
                    as_u32(&start["character"]),
                    diagnostic["code"].as_str().expect("a code").to_string(),
                )
            })
            .collect();
        if !found.is_empty() {
            findings.insert(path, found);
        }
    }
    findings
}

#[test]
fn test_parse_warning_location_reads_a_positioned_warning() {
    // Given / When
    let finding = parse_warning_location("12:5: directive.unknown: unknown directive 'x'");

    // Then — converted to the protocol's 0-based positions
    assert_eq!(finding, (11, 4, "directive.unknown".to_string()));
}

#[test]
fn test_parse_warning_location_places_a_positionless_warning_at_the_start() {
    // Given / When
    let finding = parse_warning_location(" csv-table.empty: no rows: a: b");

    // Then
    assert_eq!(finding, (0, 0, "csv-table.empty".to_string()));
}

#[test]
fn test_parse_warning_reads_a_warning_about_the_document() {
    // Given / When
    let parsed = parse_warning(
        "warning: /d/index.rst:3:1: directive.unknown: unknown",
        Path::new("/d/index.rst"),
    );

    // Then
    assert_eq!(
        parsed,
        Some((
            PathBuf::from("/d/index.rst"),
            (2, 0, "directive.unknown".to_string())
        ))
    );
}

#[test]
fn test_parse_warning_reads_a_warning_about_an_included_file() {
    // Given / When
    let parsed = parse_warning(
        "warning: /d/part.rst:3:5 (included from /d/index.rst): directive.unknown: unknown",
        Path::new("/d/index.rst"),
    );

    // Then
    assert_eq!(
        parsed,
        Some((
            PathBuf::from("/d/part.rst"),
            (2, 4, "directive.unknown".to_string())
        ))
    );
}

#[test]
fn test_parse_warning_skips_a_line_that_is_no_warning() {
    // Given / When / Then
    assert_eq!(
        parse_warning("error: cannot read", Path::new("/d/index.rst")),
        None
    );
}

/// Runs `rinx` with `args` in `directory`, returning what it printed to
/// stdout and stderr, and failing the test when it fails.
pub(super) fn rinx(directory: &Path, args: &[&str]) -> (String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .args(args)
        .current_dir(directory)
        .output()
        .expect("rinx runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "rinx {args:?} failed:\n{stderr}");
    (String::from_utf8_lossy(&output.stdout).into_owned(), stderr)
}

/// What parsing, indexing and rendering `documents` of `project` reports, each
/// phase given `settings` (the later phases not those of parsing alone), and the index
/// `index_settings` besides.
pub(super) fn documents_build_findings(
    project: &Path,
    documents: &[&str],
    settings: &[&str],
    index_settings: &[&str],
    scratch: &Path,
) -> Findings {
    // `--parse-file` and `--parse-config` are flags of `parse` alone.
    let shared = if settings
        .first()
        .is_some_and(|flag| flag.starts_with("--parse-"))
    {
        &[]
    } else {
        settings
    };
    let mut warnings = String::new();
    let mut asts = Vec::new();
    for document in documents {
        let ast = scratch.join(format!("{document}.ast"));
        let ast = ast.to_str().expect("a UTF-8 path").to_string();
        // Diagrams as the server parses a document: no library to ask.
        let parse = ["parse", "--input", document, "--output", &ast, "--diagrams"];
        let (_, stderr) = rinx(project, &[&parse, settings].concat());
        warnings.push_str(&stderr);
        asts.push(ast);
    }
    let index = scratch.join("project.index");
    let output = ["index", "--output", index.to_str().expect("a UTF-8 path")];
    let mut args = [&output, shared, index_settings, &["--inputs"]].concat();
    args.extend(asts.iter().map(String::as_str));
    let (_, stderr) = rinx(project, &args);
    warnings.push_str(&stderr);

    // What rendering finds — a diagram the project cannot draw among it —
    // as each page's render action reports it.
    let root = repository_root();
    let config = root.join("templates/default_config.toml");
    let template = root.join("templates/default.html");
    for (document, ast) in documents.iter().zip(&asts) {
        let page = scratch.join(format!("{document}.html"));
        let (_, stderr) = rinx(
            project,
            &[
                &[
                    "render",
                    "--input",
                    ast,
                    "--index",
                    index.to_str().expect("a UTF-8 path"),
                    "--doc-path",
                    document,
                    "--output",
                    page.to_str().expect("a UTF-8 path"),
                    "--config",
                    config.to_str().expect("a UTF-8 path"),
                    "--template",
                    template.to_str().expect("a UTF-8 path"),
                ],
                shared,
            ]
            .concat(),
        );
        warnings.push_str(&stderr);
    }

    let mut findings = Findings::new();
    for line in warnings.lines() {
        let Some(rest) = line.strip_prefix("warning: ") else {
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

/// Every finding `rinx lsp --check` shows over `project`, granted its
/// `site.lsp_manifest.json`, in the files `files` names under it.
pub(super) fn editor_findings_in(project: &Path, files: &[&str]) -> Findings {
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
    let publishes: Vec<Value> = check["published"]
        .as_object()
        .expect("a map of publishes")
        .iter()
        .map(|(uri, diagnostics)| json!({ "uri": uri, "diagnostics": diagnostics }))
        .collect();
    let wanted: BTreeSet<PathBuf> = files.iter().map(|file| project.join(file)).collect();
    editor_findings(&publishes)
        .into_iter()
        .filter(|(path, _)| wanted.contains(path))
        .collect()
}
