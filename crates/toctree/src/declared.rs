//! Whether a document's toctrees reach only documents the build declared.
//!
//! A Bazel build makes a toctree a dependency: an entry may name a document
//! of its own library or of a library in its `deps`, and the build fails on
//! any other. The worker's `validate_toctree` action and the language server
//! both ask [`undeclared_toctree_entries`], so the editor underlines exactly
//! what fails the build.
//!
//! Sharing [`expand_toctree`] is what makes `:glob:` enforceable. A pattern is
//! expanded against the *declared dependencies* here and against the whole
//! project later, so a glob that reaches an undeclared document still fails
//! the build — it simply matches nothing in this narrower universe.

use std::collections::BTreeSet;

use rinx_ast::{
    Diagnostic, DiagnosticCode, DiagnosticSubject, Document, UndeclaredEntry, collect_toctrees,
};

use crate::resolve::{PathFault, UnmatchedEntry, UnmatchedKind, expand_toctree};

/// The documents a library's toctrees may name: its own and its direct
/// dependencies', each by its path from the source root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeclaredDocuments(BTreeSet<String>);

impl DeclaredDocuments {
    /// The declared documents at `paths`, as `rules/library.bzl` passes them:
    /// with their suffixes, which say what format each is in.
    #[must_use]
    pub fn at_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        Self(paths.into_iter().map(str::to_string).collect())
    }
}

/// One error per entry of `doc`'s toctrees that names no document of
/// `declared`, at the entry.
///
/// `self` and external links name no dependency and are skipped, which
/// [`expand_toctree`] already does.
#[must_use]
pub fn undeclared_toctree_entries(doc: &Document, declared: &DeclaredDocuments) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for toctree in collect_toctrees(&doc.nodes) {
        let (_, unmatched) = expand_toctree(toctree, doc.written_in(), &declared.0);
        for entry in unmatched {
            let code = match entry.kind {
                UnmatchedKind::MissingDocument => DiagnosticCode::ToctreeUndeclaredDependency,
                UnmatchedKind::GlobMatchedNothing => DiagnosticCode::ToctreeGlobMatchesNoDependency,
            };
            found.push(match (&entry.path_fault, &entry.other_format) {
                (Some(PathFault::Refused(why)), _) => {
                    Diagnostic::at(code, no_declared_document(&entry, why), entry.span)
                }
                // No dependency would help: the document is declared.
                (_, Some(other)) => {
                    let message = no_declared_document(&entry, &other.advice());
                    Diagnostic::at(code, message, entry.span).naming([&other.doc_path])
                }
                (_, None) => missing_dependency(code, entry),
            });
        }
    }
    found
}

/// What is said about an entry that no dependency alone would mend, for the
/// reason `why`.
fn no_declared_document(entry: &UnmatchedEntry, why: &str) -> String {
    let (what, names) = match entry.kind {
        UnmatchedKind::MissingDocument => ("entry", "names"),
        UnmatchedKind::GlobMatchedNothing => ("glob", "matches"),
    };
    format!(
        "toctree {what} '{}' {names} no document of this library or its deps: {why}",
        entry.text,
    )
}

/// The error for an entry that needs a dependency the library lacks.
fn missing_dependency(code: DiagnosticCode, entry: UnmatchedEntry) -> Diagnostic {
    let (message, needed) = match entry.kind {
        UnmatchedKind::MissingDocument => (
            format!(
                "toctree entry '{}' names a document of no library in this library's \
                 deps — if this is a Bazel build, add its rinx_library to `deps`",
                entry.text
            ),
            UndeclaredEntry::Document(entry.resolved),
        ),
        UnmatchedKind::GlobMatchedNothing => (
            format!(
                "toctree glob '{}' matches no document of this library or its deps — if \
                 this is a Bazel build, add the rinx_library holding them to `deps`",
                entry.text
            ),
            UndeclaredEntry::Glob(entry.resolved),
        ),
    };
    // Of an unknown module, either the dependency is missing or the name is wrong.
    let message = match &entry.path_fault {
        Some(fault) => format!("{message}; {}", fault.message()),
        None => message,
    };
    Diagnostic::at(code, message, entry.span)
        .about(DiagnosticSubject::UndeclaredToctreeEntry(needed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{
        DiagnosticSubject, Directive, Node, Position, Span, TocEntry, Toctree, ToctreeFlag,
        ToctreeOptions, UndeclaredEntry,
    };

    /// Where every entry of these tests is written.
    fn entry_span() -> Span {
        Span::new(Position::new(4, 4), Position::new(4, 16))
    }

    /// A document at `docs/index.rst` holding `toctree`.
    fn index_with(toctree: Toctree) -> Document {
        Document::new(
            "docs/index.rst".to_string(),
            vec![Node::directive(Directive::Toctree(toctree))],
        )
    }

    /// A toctree of plain document entries.
    fn toctree_of(docnames: &[&str]) -> Toctree {
        Toctree {
            entries: docnames
                .iter()
                .map(|docname| TocEntry::Document {
                    title: None,
                    docname: (*docname).to_string(),
                    span: Some(entry_span()),
                })
                .collect(),
            options: ToctreeOptions::default(),
        }
    }

    /// A toctree of one `:glob:` pattern.
    fn globbing_toctree(pattern: &str) -> Toctree {
        let mut options = ToctreeOptions::default();
        options.set(ToctreeFlag::Glob);
        Toctree {
            entries: vec![TocEntry::Glob {
                pattern: pattern.to_string(),
                span: Some(entry_span()),
            }],
            options,
        }
    }

    fn codes(found: &[Diagnostic]) -> Vec<DiagnosticCode> {
        found.iter().map(|diagnostic| diagnostic.code).collect()
    }

    #[test]
    fn test_at_paths_keeps_each_path() {
        // Given / When
        let declared = DeclaredDocuments::at_paths(["docs/a.rst", "docs/b.md"]);

        // Then
        assert_eq!(
            declared.0,
            BTreeSet::from(["docs/a.rst".to_string(), "docs/b.md".to_string()])
        );
    }

    #[test]
    fn test_accepts_an_entry_naming_a_declared_markdown_document() {
        // Given
        let doc = index_with(toctree_of(&["team_a/index"]));
        let declared = DeclaredDocuments::at_paths(["docs/team_a/index.md"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_accepts_an_entry_naming_a_declared_document() {
        // Given
        let doc = index_with(toctree_of(&["team_a/index"]));
        let declared = DeclaredDocuments::at_paths(["docs/team_a/index.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_reports_an_undeclared_entry_at_its_position() {
        // Given
        let doc = index_with(toctree_of(&["team_a/index"]));

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert_eq!(codes(&found), [DiagnosticCode::ToctreeUndeclaredDependency]);
        assert_eq!(found[0].span, Some(entry_span()));
        assert!(
            found[0].message.contains("team_a/index"),
            "{}",
            found[0].message
        );
        assert!(found[0].message.contains("`deps`"), "{}", found[0].message);
    }

    #[test]
    fn test_reports_an_undeclared_entry_of_a_toctree_inside_a_box() {
        // Given
        let doc = Document::new(
            "docs/index.rst".to_string(),
            vec![Node::directive(Directive::SeeAlso {
                body: index_with(toctree_of(&["team_a/index"])).nodes,
                classes: Vec::new(),
                name: None,
            })],
        );

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert_eq!(codes(&found), [DiagnosticCode::ToctreeUndeclaredDependency]);
    }

    #[test]
    fn test_an_undeclared_entry_names_the_document_it_needs() {
        // Given
        let doc = index_with(toctree_of(&["team_a/index"]));

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert_eq!(
            found[0].subject,
            Some(DiagnosticSubject::UndeclaredToctreeEntry(
                UndeclaredEntry::Document("docs/team_a/index".to_string())
            ))
        );
    }

    #[test]
    fn test_an_undeclared_glob_names_the_pattern_it_was_matched_as() {
        // Given
        let doc = index_with(globbing_toctree("team_b/*"));

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert_eq!(
            found[0].subject,
            Some(DiagnosticSubject::UndeclaredToctreeEntry(
                UndeclaredEntry::Glob("docs/team_b/*".to_string())
            ))
        );
    }

    #[test]
    fn test_accepts_an_entry_written_with_its_rst_suffix() {
        // Given
        let doc = index_with(toctree_of(&["team_a/index.rst"]));
        let declared = DeclaredDocuments::at_paths(["docs/team_a/index.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_accepts_an_empty_toctree() {
        // Given
        let doc = index_with(toctree_of(&[]));

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_accepts_a_glob_matching_a_declared_document() {
        // Given
        let doc = index_with(globbing_toctree("team_a/*"));
        let declared = DeclaredDocuments::at_paths(["docs/team_a/index.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_reports_a_glob_matching_no_declared_document() {
        // Given — the pattern is legal, but nothing declared satisfies it.
        // This is the case that would go unchecked if globs were expanded
        // against the whole project instead of against the declared deps.
        let doc = index_with(globbing_toctree("team_b/*"));
        let declared = DeclaredDocuments::at_paths(["docs/team_a/index.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert_eq!(
            codes(&found),
            [DiagnosticCode::ToctreeGlobMatchesNoDependency]
        );
        assert!(
            found[0].message.contains("team_b/*"),
            "{}",
            found[0].message
        );
    }

    #[test]
    fn test_ignores_self_and_external_entries() {
        // Given — neither names a document, so neither needs declaring.
        let doc = index_with(Toctree {
            entries: vec![
                TocEntry::SelfRef {
                    title: None,
                    span: None,
                },
                TocEntry::External {
                    title: None,
                    url: "https://example.org".to_string(),
                    span: None,
                },
            ],
            options: ToctreeOptions::default(),
        });

        // When
        let found = undeclared_toctree_entries(&doc, &DeclaredDocuments::default());

        // Then
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn test_names_the_declared_document_of_the_other_format_instead_of_deps() {
        // Given
        let doc = index_with(toctree_of(&["team_a.md"]));
        let declared = DeclaredDocuments::at_paths(["docs/team_a.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert_eq!(
            found[0].message,
            "toctree entry 'team_a.md' names no document of this library or its deps: there is \
             'docs/team_a.rst', which the entry 'team_a' names"
        );
        assert_eq!(found[0].subject, None);
    }

    #[test]
    fn test_names_a_declared_document_of_the_other_format_for_a_glob() {
        // Given
        let doc = index_with(globbing_toctree("team_*.md"));
        let declared = DeclaredDocuments::at_paths(["docs/team_a.rst"]);

        // When
        let found = undeclared_toctree_entries(&doc, &declared);

        // Then
        assert_eq!(
            found[0].message,
            "toctree glob 'team_*.md' matches no document of this library or its deps: there is \
             'docs/team_a.rst', which the entry 'team_*' names"
        );
        assert_eq!(found[0].subject, None);
    }

    /// An unmatched entry `text` of `kind`.
    fn unmatched(kind: UnmatchedKind, text: &str) -> UnmatchedEntry {
        UnmatchedEntry {
            kind,
            text: text.to_string(),
            resolved: format!("docs/{text}"),
            path_fault: None,
            other_format: None,
            span: Some(entry_span()),
        }
    }

    #[test]
    fn test_no_declared_document_names_the_entry_and_why() {
        // Given / When
        let entry = unmatched(UnmatchedKind::MissingDocument, "a.md");
        let message = no_declared_document(&entry, "there is 'a.rst'");

        // Then
        assert!(message.starts_with("toctree entry 'a.md' names no document"));
        assert!(message.ends_with(": there is 'a.rst'"), "{message}");
    }

    #[test]
    fn test_an_entry_in_another_module_needs_a_dependency_too() {
        // Given
        let declared = DeclaredDocuments::at_paths(["_external/extdocs/a.rst"]);
        let found =
            |entry| undeclared_toctree_entries(&index_with(toctree_of(&[entry])), &declared);

        // When
        let (missing, unknown, spelling) = (
            found("extdocs:/b"),
            found("other:/b"),
            found("/external/extdocs+/a"),
        );

        // Then — where the module is unknown, its library may just be missing
        assert!(found("extdocs:/a").is_empty());
        for found in [&missing, &unknown] {
            assert!(found[0].message.contains("add its rinx_library to `deps`"));
            assert!(found[0].subject.is_some());
        }
        assert!(!missing[0].message.contains("no page of a module"));
        assert!(unknown[0].message.contains("no page of a module 'other'"));
        assert!(spelling[0].message.ends_with("write 'extdocs:/a'"));
        assert_eq!(spelling[0].subject, None);
        assert_eq!(
            codes(&spelling),
            [DiagnosticCode::ToctreeUndeclaredDependency]
        );
    }

    #[test]
    fn test_missing_dependency_records_what_the_entry_resolved_to() {
        // Given
        let entry = unmatched(UnmatchedKind::GlobMatchedNothing, "a/*");

        // When
        let found = missing_dependency(DiagnosticCode::ToctreeGlobMatchesNoDependency, entry);

        // Then
        assert_eq!(
            found.subject,
            Some(DiagnosticSubject::UndeclaredToctreeEntry(
                UndeclaredEntry::Glob("docs/a/*".to_string())
            ))
        );
    }
}
