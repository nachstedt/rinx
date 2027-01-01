//! A project without an `index`, whose front page includes another page: only
//! what is included tells that the front page is the one candidate for it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::support::{Findings, documents_build_findings, editor_findings_in};

const DOCUMENTS: [&str; 3] = ["home.rst", "a.rst", "part.rst"];

/// The manifest of a site of [`DOCUMENTS`], in one library.
fn manifest() -> String {
    let sources = DOCUMENTS.map(|document| json!({ "source": document, "path": document }));
    json!({
        "inventories": [],
        "libraries": [{
            "allowed_docs": DOCUMENTS,
            "default_domain": "py",
            "default_role": null,
            "deps": [],
            "diagrams": false,
            "downloads": [],
            "entity_schema": null,
            "images": [],
            "jinja": false,
            "jinja_context": {},
            "label": "//:docs",
            "parse_data": ["part.rst"],
            "rst_epilog": null,
            "rst_prolog": null,
            "srcs": sources,
        }],
        "site": {
            "config": { "source": "rinx.toml" },
            "css": { "source": "default.css" },
            "domain_indices": [],
            "entity_schema": null,
            "entity_templates": [],
            "label": "//:site",
            "search": false,
            "strict_links": false,
            "template": { "source": "default.html" },
        },
        "version": 3,
    })
    .to_string()
}

/// What the build and the editor report about a project configured by the file
/// `configuration`, whose front page ends in `end`.
fn findings(configuration: (&str, &str), end: &str) -> (PathBuf, Findings, Findings) {
    let (name, text) = configuration;
    let project =
        std::env::temp_dir().join(format!("rinx_lsp_parity_{name}_{}", std::process::id()));
    let scratch = project.join(".scratch");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&scratch).expect("a scratch directory");
    let write = |file: &str, text: &str| {
        std::fs::write(project.join(file), text).expect("the file is written");
    };
    write(name, text);
    write("rinx.toml", "");
    write(
        "home.rst",
        &format!("Home\n====\n\n.. toctree::\n\n   a\n\n{end}\n"),
    );
    write("a.rst", "A\n=\n");
    write("part.rst", "Text.\n");

    let settings = ["--parse-file", "part.rst", "part.rst"];
    let build = documents_build_findings(&project, &DOCUMENTS, &settings, &[], &scratch);
    let editor = editor_findings_in(&project, &DOCUMENTS);
    let _ = std::fs::remove_dir_all(&project);
    (project, build, editor)
}

/// The documents of `project` that are reported as in no toctree.
fn unlisted<'a>(project: &Path, findings: &'a Findings) -> BTreeSet<&'a Path> {
    findings
        .iter()
        .filter(|(_, found)| {
            found
                .iter()
                .any(|(_, _, code)| code == "toctree.orphan-document")
        })
        .map(|(path, _)| path.strip_prefix(project).expect("a file of the project"))
        .collect()
}

#[test]
fn test_the_editor_counts_an_included_page_as_the_build_does() {
    let manifest = manifest();
    for configuration in [
        ("conf.py", ""),
        ("site.lsp_manifest.json", manifest.as_str()),
    ] {
        for end in [
            ".. include:: part.rst",
            ".. csv-table::\n   :file: part.rst",
        ] {
            // Given a front page that includes the other page in no toctree
            let (project, build, editor) = findings(configuration, end);

            // Then it alone can be the front page
            assert_eq!(unlisted(&project, &build), BTreeSet::new());
            assert_eq!(editor, build, "{}", configuration.0);
        }

        // Given one that does not
        let (project, build, editor) = findings(configuration, "Text.");

        // Then either could be
        let both = ["home.rst", "part.rst"].map(Path::new);
        assert_eq!(unlisted(&project, &build), BTreeSet::from(both));
        assert_eq!(editor, build, "{}", configuration.0);
    }
}
