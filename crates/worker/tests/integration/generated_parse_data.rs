//! `rinx parse` reading files a Bazel rule generated: each lies below the
//! output directory, and the `.ast` names it by its project path only.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory laid out as a parse action's sandbox: the document and the
/// schema the build `parse`s with, and `files` below `OUT`.
struct Sandbox {
    root: PathBuf,
}

/// Where a generated file lies.
const OUT: &str = "bazel-out/k8-fastbuild/bin";

impl Sandbox {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("rinx_generated_parse_data_{name}"));
        let _ = fs::remove_dir_all(&root);
        let sandbox = Self { root };
        for (path, text) in files {
            let target = sandbox.root.join(path);
            fs::create_dir_all(target.parent().expect("a parent")).expect("create a directory");
            fs::write(target, text).expect("write a file");
        }
        sandbox
    }

    /// Runs `rinx parse` on `docs/index.rst` as `rinx_library` does, locating
    /// each of `generated`, with `extra` arguments.
    fn parse(&self, generated: &[&str], extra: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rinx"));
        command
            .current_dir(&self.root)
            .args([
                "parse",
                "--input",
                "docs/index.rst",
                "--output",
                "index.ast",
            ])
            .args(extra);
        for path in generated {
            command.args(["--parse-file", path, &format!("{OUT}/{path}")]);
        }
        command.output().expect("run rinx")
    }

    fn ast(&self) -> String {
        fs::read_to_string(self.root.join(Path::new("index.ast"))).expect("an AST")
    }
}

#[test]
fn test_every_reader_reads_a_generated_file_and_names_its_project_path() {
    // Given one generated file for each directive that reads one, the
    // include's from another package and including a source file in turn
    let document = "\
{% include \"docs/header.rst\" %}

.. csv-table::
   :file: rows.csv

.. include:: ../gen/part.rst

.. literalinclude:: new.py
   :diff: old.py

.. needimport:: needs.json

.. needimport:: up
";
    let needs = |id: &str| {
        format!(
            r#"{{"current_version": "1", "versions": {{"1": {{"needs": {{"{id}": {{"id": "{id}", "type": "req"}}}}}}}}}}"#
        )
    };
    let sandbox = Sandbox::new(
        "readers",
        &[
            ("docs/index.rst", document),
            ("gen/source.rst", "FromSource\n"),
            (&format!("{OUT}/docs/header.rst"), "FromTemplate\n"),
            (&format!("{OUT}/docs/rows.csv"), "FromCsv\n"),
            (
                &format!("{OUT}/gen/part.rst"),
                "FromInclude\n\n.. include:: source.rst\n",
            ),
            (&format!("{OUT}/docs/new.py"), "from_new\n"),
            (&format!("{OUT}/docs/old.py"), "from_old\n"),
            (&format!("{OUT}/docs/needs.json"), &needs("REQ_1")),
            (&format!("{OUT}/docs/up.json"), &needs("REQ_2")),
            (
                &format!("{OUT}/docs/entities.toml"),
                "[import_keys]\nup = \"up.json\"\n\n[[entity_type]]\nname = \"req\"\n",
            ),
        ],
    );

    // When
    let output = sandbox.parse(
        &[
            "docs/header.rst",
            "docs/rows.csv",
            "gen/part.rst",
            "docs/new.py",
            "docs/old.py",
            "docs/needs.json",
            "docs/up.json",
            "docs/entities.toml",
        ],
        &[
            "--jinja",
            "--entity-schema",
            &format!("{OUT}/docs/entities.toml"),
        ],
    );

    // Then
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stderr, "");
    let ast = sandbox.ast();
    for text in [
        "FromTemplate",
        "FromCsv",
        "FromInclude",
        "FromSource",
        "from_new",
        "from_old",
        "REQ_1",
        "REQ_2",
    ] {
        assert!(ast.contains(text), "{text} is missing in {ast}");
    }
    assert!(!ast.contains("bazel-out"), "{ast}");
}

#[test]
fn test_a_mistake_in_a_generated_fragment_names_its_project_path() {
    // Given
    let sandbox = Sandbox::new(
        "mistake",
        &[
            ("docs/index.rst", ".. include:: part.rst\n"),
            (&format!("{OUT}/docs/part.rst"), "\n.. nonsense::\n"),
        ],
    );

    // When
    let output = sandbox.parse(&["docs/part.rst"], &[]);

    // Then
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("docs/part.rst:2:1"), "{stderr}");
    assert!(!stderr.contains("bazel-out"), "{stderr}");
}

#[test]
fn test_a_file_nothing_declared_fails_naming_the_attribute() {
    // Given a generated file the command line does not locate
    let sandbox = Sandbox::new(
        "undeclared",
        &[
            ("docs/index.rst", ".. include:: part.rst\n"),
            (&format!("{OUT}/docs/part.rst"), "Part.\n"),
        ],
    );

    // When
    let output = sandbox.parse(&[], &[]);

    // Then
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("parse_data"), "{stderr}");
}
