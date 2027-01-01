//! Refusing two documents that would be written to one page.
//!
//! A document's page is named by its docname, its path without the suffix of
//! its format, so `guide.rst` and `guide.md` both are `guide.html`. Sphinx
//! warns and builds one of them; here nothing is dropped silently, and Bazel
//! could not declare the page twice anyway.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Diagnostic, DiagnosticCode, SourceFormat};
use rinx_index::page_path;

use super::DocumentDiagnostics;

/// One failure on each of the `documents` that share a docname, naming the
/// other — on both, since either may be the one to rename.
pub(super) fn collect_duplicate_docname_failures(
    documents: &BTreeSet<String>,
) -> Vec<DocumentDiagnostics> {
    let mut by_docname: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in documents {
        by_docname
            .entry(SourceFormat::docname(path))
            .or_default()
            .push(path);
    }
    by_docname
        .values()
        .flat_map(|paths| {
            paths.iter().flat_map(move |path| {
                paths
                    .iter()
                    .filter(move |other| *other != path)
                    .map(move |other| duplicate_docname_failure(path, other))
            })
        })
        .collect()
}

/// The failure on the document at `path`, which shares its docname with the
/// one at `other`.
fn duplicate_docname_failure(path: &str, other: &str) -> DocumentDiagnostics {
    DocumentDiagnostics {
        source_path: path.to_string(),
        diagnostics: vec![duplicate_docname(path, path, other)],
    }
}

/// What is said on the document `doc_path` about its file and the file `other`,
/// which both are it.
#[must_use]
pub fn duplicate_docname(doc_path: &str, file: &str, other: &str) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::DocumentDuplicateName,
        format!(
            "Documents '{file}' and '{other}' would both be written to '{}'; rename one of them.",
            page_path(doc_path)
        ),
        // The mistake is the file's name, which no line of it holds. Having
        // no span is also what keeps a `.. noqa:` from silencing it, in the
        // build and the editor alike (`rinx_ast::Suppression::suppresses`).
        None,
    )
    .naming([file, other])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Suppression, SuppressionCodes, retain_reportable};

    fn failures(documents: &[&str]) -> Vec<DocumentDiagnostics> {
        collect_duplicate_docname_failures(
            &documents.iter().map(|path| (*path).to_string()).collect(),
        )
    }

    #[test]
    fn test_collect_blames_both_documents_of_one_name() {
        // Given / When
        let found = failures(&["guide/intro.rst", "guide/intro.md", "index.rst"]);

        // Then
        assert_eq!(
            found,
            [
                duplicate_docname_failure("guide/intro.md", "guide/intro.rst"),
                duplicate_docname_failure("guide/intro.rst", "guide/intro.md"),
            ]
        );
    }

    #[test]
    fn test_collect_accepts_one_name_in_two_directories() {
        // Given / When
        let found = failures(&["a/index.rst", "b/index.md", "index.rst"]);

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_no_noqa_silences_a_duplicate_docname() {
        // Given — a bare `.. noqa:` covering every line of the document
        let everything = [Suppression {
            start_line: 0,
            end_line: u32::MAX,
            codes: SuppressionCodes::All,
            file: None,
        }];

        // When
        let failure = duplicate_docname_failure("a.md", "a.rst");

        // Then
        assert_eq!(
            retain_reportable(&failure.diagnostics, &everything).count(),
            1
        );
    }

    #[test]
    fn test_duplicate_docname_failure_names_both_files_and_the_page() {
        // Given / When
        let failure = duplicate_docname_failure("a.md", "a.rst");

        // Then
        assert_eq!(failure.source_path, "a.md");
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.code, DiagnosticCode::DocumentDuplicateName);
        assert_eq!(diagnostic.span, None);
        assert_eq!(
            diagnostic.message,
            "Documents 'a.md' and 'a.rst' would both be written to 'a.html'; rename one of them."
        );
    }
}
