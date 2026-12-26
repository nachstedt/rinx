//! A Sphinx project in Markdown: what the `myst_*` settings of its `conf.py`
//! change, which the build has from the `[myst]` table that says the same.

use std::collections::BTreeSet;
use std::path::Path;

use super::support::{documents_build_findings, editor_findings_in, repository_root};

/// The settings of the project's `conf.py`, as a `rinx_parser.toml` has them.
/// Its `nested` has a `None`, which TOML does not.
const PARSE_CONFIG: &str = r#"
[myst]
enable_extensions = ["attrs_inline", "deflist", "substitution"]
heading_anchors = 2
fence_as_directive = ["note"]
url_schemes = { https = {}, tree = { url = "https://trees.example/{{path}}" } }
substitutions = { oak = "a *tall* tree", years = 300, nested = ["a", { b = "None" }] }
sub_delimiters = ["[", "]"]
"#;

#[test]
fn test_the_editor_reads_markdown_as_the_build_does() {
    // Given
    let project = repository_root().join("crates/worker/tests/parity_markdown");
    let scratch =
        std::env::temp_dir().join(format!("rinx_lsp_parity_markdown_{}", std::process::id()));
    std::fs::create_dir_all(scratch.join("pages")).expect("a scratch directory");
    let config = scratch.join("parser.toml");
    std::fs::write(&config, PARSE_CONFIG).expect("the configuration is written");

    // When — only the disk tells the server which files a link may serve
    let documents = ["index.md", "history.rst", "pages/oak.md"];
    let settings = ["--parse-config", config.to_str().expect("a UTF-8 path")];
    let declared = [
        "--search",
        "--download",
        "list.txt",
        "--download",
        "drafts/idea.md",
    ];
    let build = documents_build_findings(&project, &documents, &settings, &declared, &scratch);
    let others = ["README.md", "drafts/idea.md", "conf.py"];
    let editor = editor_findings_in(&project, &[&documents[..], &others].concat());
    let _ = std::fs::remove_dir_all(&scratch);

    // Then — the same, and nothing about the files that are no documents
    assert_eq!(editor, build);
    let codes = |document: &str| -> BTreeSet<(u32, &str)> {
        let found = build[&project.join(Path::new(document))].iter();
        found
            .map(|(line, _, code)| (*line, code.as_str()))
            .collect()
    };
    assert_eq!(
        codes("index.md"),
        BTreeSet::from([(5, "toctree.missing-document")])
    );
    assert_eq!(
        codes("pages/oak.md"),
        BTreeSet::from([
            (4, "substitution.undefined"),
            (13, "interpreted.unknown-role"),
            (16, "link.broken-markdown"),
            (17, "link.broken-markdown"),
            (19, "directive.unknown"),
        ])
    );
    assert!(build.contains_key(&project.join("history.rst")));
}
