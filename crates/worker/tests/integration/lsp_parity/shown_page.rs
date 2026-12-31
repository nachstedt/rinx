//! Pages whose source another page shows, which stay pages of their own: the
//! build reports what is wrong in them, and so must the editor.

use std::path::{Path, PathBuf};

use super::support::{Findings, documents_build_findings, editor_findings_in};

/// A page with a problem the parser finds and one only rendering does.
const BROKEN: &str = "Page\n====\n\n:ref:`nowhere`\n\n.. nosuch::\n";
const BROKEN_MARKDOWN: &str = "# Page\n\n{ref}`nowhere`\n\n```{nosuch}\n```\n";

/// The front page lists `listed`, `itself` and `guide`; the others stand in no
/// toctree. `both` is shown by one page and included by another.
const PAGES: [(&str, &str); 7] = [
    (
        "index.rst",
        "Home\n====\n\n.. toctree::\n\n   listed\n   itself\n   guide\n\n\
         .. literalinclude:: listed.rst\n\n\
         .. literalinclude:: unlisted_too.md\n\n\
         .. include:: both.rst\n   :literal:\n",
    ),
    ("listed.rst", BROKEN),
    ("unlisted.rst", BROKEN),
    ("unlisted_too.md", BROKEN_MARKDOWN),
    ("both.rst", BROKEN),
    (
        "itself.rst",
        "Itself\n======\n\n.. nosuch::\n\n.. literalinclude:: itself.rst\n\n\
         .. include:: both.rst\n",
    ),
    (
        "guide.md",
        "# Guide\n\n```{literalinclude} unlisted.rst\n```\n\n\
         ```{include} unlisted_too.md\n:literal:\n```\n",
    ),
];

/// What the build and the editor report about [`PAGES`].
fn findings() -> (PathBuf, Findings, Findings) {
    let project =
        std::env::temp_dir().join(format!("rinx_lsp_parity_shown_{}", std::process::id()));
    let scratch = project.join(".scratch");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&scratch).expect("a scratch directory");
    let write = |file: &str, text: &str| {
        std::fs::write(project.join(file), text).expect("the file is written");
    };
    write("conf.py", "extensions = ['myst_parser']\n");
    for (page, text) in PAGES {
        write(page, text);
    }
    let documents = PAGES.map(|(page, _)| page);
    let files = documents.map(|page| ["--parse-file", page, page]).concat();
    let build = documents_build_findings(&project, &documents, &files, &[], &scratch);
    let editor = editor_findings_in(&project, &documents);
    let _ = std::fs::remove_dir_all(&project);
    (project, build, editor)
}

/// The codes reported about `page` of `project`.
fn codes<'a>(project: &Path, findings: &'a Findings, page: &str) -> Vec<&'a str> {
    let found = findings.get(&project.join(page));
    let mut codes: Vec<&str> = found
        .into_iter()
        .flatten()
        .map(|(_, _, code)| code.as_str())
        .collect();
    codes.sort_unstable();
    codes
}

#[test]
fn test_the_editor_reports_on_a_shown_page_as_the_build_does() {
    // Given / When
    let (project, build, editor) = findings();

    // Then
    let of_a_page = ["directive.unknown", "link.broken-ref"];
    let unlisted = [&of_a_page[..], &["toctree.orphan-document"]].concat();
    assert_eq!(codes(&project, &build, "listed.rst"), of_a_page);
    assert_eq!(codes(&project, &build, "both.rst"), of_a_page);
    assert_eq!(codes(&project, &build, "unlisted.rst"), unlisted);
    assert_eq!(codes(&project, &build, "unlisted_too.md"), unlisted);
    assert_eq!(codes(&project, &build, "itself.rst"), ["directive.unknown"]);
    assert_eq!(editor, build);
}
