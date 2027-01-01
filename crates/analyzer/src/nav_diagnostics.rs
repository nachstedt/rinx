//! The problems only a project-wide view can see.
//!
//! A missing document, a glob matching nothing and an orphan are all invisible
//! to the parser, which reads one file at a time and cannot know what else
//! exists. They are found here, while the project index is built, and reported
//! by the `index` subcommand.
//!
//! Every diagnostic is attached to the document whose line caused it, carrying
//! that line's span — which is why [`rinx_ast::TocEntry`] keeps a span
//! all the way into the serialized index. Suppression is applied by the
//! reporter, never here: this phase records everything it finds, exactly as
//! `docs/decisions/003-diagnostics.md` requires.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Diagnostic, DiagnosticCode, SourceFormat};
use rinx_index::ProjectIndex;

use super::document_analysis::{DocumentAnalysis, documents_needing_no_toctree};
use rinx_toctree::{TocTarget, UnmatchedEntry, UnmatchedKind, expand_toctree};

/// One document's project-wide diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentDiagnostics {
    /// The path of the document the diagnostics belong to, which is the file
    /// a reader can open and the key the suppressions are stored under.
    pub source_path: String,
    pub diagnostics: Vec<Diagnostic>,
}

/// Every project-wide toctree problem in `docs`.
///
/// Returns one entry per document that has at least one, so the caller can
/// filter each against that document's own `.. noqa:` suppressions.
///
/// `asks_for_root_doc` is [`super::IndexSettings::asks_for_root_doc`].
#[must_use]
pub(super) fn collect_nav_diagnostics(
    analyses: &BTreeMap<String, DocumentAnalysis>,
    index: &ProjectIndex,
    asks_for_root_doc: bool,
) -> Vec<DocumentDiagnostics> {
    let universe: BTreeSet<String> = analyses.keys().cloned().collect();
    let mut by_document: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();

    // How many toctrees name each document, so a second one can be reported.
    let mut referenced: BTreeMap<String, usize> = BTreeMap::new();

    for (owner, toctrees) in &index.toctrees {
        for placed in toctrees {
            let (targets, unmatched) =
                expand_toctree(&placed.toctree, index.written_in(owner), &universe);

            for entry in unmatched {
                by_document
                    .entry(owner.clone())
                    .or_default()
                    .push(unmatched_diagnostic(&entry));
            }

            for target in targets {
                let TocTarget::Document { doc_path, span, .. } = target else {
                    continue;
                };
                // `self` names its own document without making it a second
                // arrival, so it is not counted as a reference.
                if doc_path == *owner {
                    continue;
                }
                let count = referenced.entry(doc_path.clone()).or_default();
                *count += 1;
                if *count == 2 {
                    by_document.entry(owner.clone()).or_default().push(
                        Diagnostic::at(
                            DiagnosticCode::ToctreeDuplicateEntry,
                            format!(
                                "Document '{doc_path}' is already listed by another \
                                     toctree; it will appear twice in the navigation."
                            ),
                            span,
                        )
                        .naming([doc_path]),
                    );
                }
            }
        }
    }

    let exempt = documents_needing_no_toctree(analyses);
    let unlisted = |path: &String| !exempt.contains(path.as_str());
    let unreachable = analyses
        .keys()
        .filter(|path| unlisted(path) && is_unreachable(path, index))
        .map(|path| (path, orphan_message(path)));
    // Several roots were inferred, so nothing tells the front page from the
    // orphans: each is reported, and none is picked.
    let mut front_pages: Vec<&String> = index
        .root_documents
        .iter()
        .filter(|path| unlisted(path))
        .collect();
    if !asks_for_root_doc || front_pages.len() == 1 {
        front_pages.clear();
    }
    let ambiguous = front_pages
        .into_iter()
        .map(|path| (path, ambiguous_front_page_message(path)));
    for (path, message) in unreachable.chain(ambiguous) {
        by_document.entry(path.clone()).or_default().push(
            Diagnostic::at(
                DiagnosticCode::ToctreeOrphanDocument,
                message,
                // The problem is the *absence* of a line, in a different
                // file, so there is no position to point at. Reporting none
                // is better than inventing one.
                None,
            )
            .naming([path]),
        );
    }

    by_document
        .into_iter()
        .map(|(source_path, diagnostics)| DocumentDiagnostics {
            source_path,
            diagnostics,
        })
        .collect()
}

/// The warning for a toctree entry that named nothing.
fn unmatched_diagnostic(entry: &UnmatchedEntry) -> Diagnostic {
    let (code, what) = match entry.kind {
        UnmatchedKind::MissingDocument => (
            DiagnosticCode::ToctreeMissingDocument,
            format!(
                "Toctree entry '{}' names no document in this project",
                entry.text
            ),
        ),
        UnmatchedKind::GlobMatchedNothing => (
            DiagnosticCode::ToctreeGlobNoMatch,
            format!("Toctree glob '{}' matched no document", entry.text),
        ),
    };
    let message = match (&entry.path_fault, &entry.other_format) {
        (Some(fault), _) => format!("{what}: {}.", fault.message()),
        (None, Some(other)) => format!("{what}: {}.", other.advice()),
        (None, None) => format!("{what}."),
    };
    Diagnostic::at(code, message, entry.span)
        .naming(entry.other_format.iter().map(|other| &other.doc_path))
}

/// What is said about the unreachable document at `path`, in terms of its format.
fn orphan_message(path: &str) -> String {
    let remedy = orphan_remedy(path);
    format!(
        "Document '{path}' is in no toctree that the navigation reaches. Add it to one that is \
         reached, or write {remedy} of the file."
    )
}

/// What is said about the document at `path` when it is one of several that
/// could be the front page.
fn ambiguous_front_page_message(path: &str) -> String {
    let docname = SourceFormat::docname(path);
    let remedy = orphan_remedy(path);
    format!(
        "Document '{path}' is not included in any toctree, and the site's 'root_doc' names no \
         document. If this is the front page, set 'root_doc' to '{docname}'. Otherwise add it \
         to a toctree, or write {remedy} of the file."
    )
}

/// How the document at `path` says that no toctree is to list it.
fn orphan_remedy(path: &str) -> &'static str {
    match SourceFormat::of_path(path) {
        Some(SourceFormat::Markdown) => "'orphan: true' in the front matter",
        _ => "':orphan:' at the top",
    }
}

/// Whether the navigation leads to the document at `path` from no root. A root
/// document is reachable by definition.
fn is_unreachable(path: &String, index: &ProjectIndex) -> bool {
    !index.root_documents.contains(path) && !index.page_order.contains(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Document;
    use rinx_ast::{Directive, Node, TocEntry, Toctree, ToctreeFlag, ToctreeOptions};

    fn toctree_node(entries: Vec<TocEntry>, glob: bool) -> Node {
        let mut options = ToctreeOptions::default();
        if glob {
            options.set(ToctreeFlag::Glob);
        }
        Node::directive(Directive::Toctree(Toctree { entries, options }))
    }

    fn document(docname: &str) -> TocEntry {
        TocEntry::Document {
            title: None,
            docname: docname.to_string(),
            span: None,
        }
    }

    /// Builds the index for `docs` and collects their diagnostics.
    fn diagnose(docs: &[Document]) -> Vec<DocumentDiagnostics> {
        let index =
            super::super::build_project_index(docs, "index", &rinx_entity::EntitySchema::empty());
        let analyses = docs
            .iter()
            .map(|doc| (doc.path.clone(), DocumentAnalysis::of(doc, None)))
            .collect();
        collect_nav_diagnostics(&analyses, &index, true)
    }

    fn codes(reported: &[DocumentDiagnostics]) -> Vec<DiagnosticCode> {
        reported
            .iter()
            .flat_map(|entry| entry.diagnostics.iter().map(|d| d.code))
            .collect()
    }

    #[test]
    fn test_orphan_message_gives_the_remedy_of_the_format() {
        // Given / When / Then
        assert!(orphan_message("a.rst").ends_with("write ':orphan:' at the top of the file."));
        assert!(
            orphan_message("a.md")
                .ends_with("write 'orphan: true' in the front matter of the file.")
        );
    }

    #[test]
    fn test_unmatched_diagnostic_of_an_entry_without_another_format_ends_at_the_name() {
        // Given
        let entry = UnmatchedEntry {
            kind: UnmatchedKind::MissingDocument,
            text: "gone".to_string(),
            resolved: "gone".to_string(),
            path_fault: None,
            other_format: None,
            span: None,
        };

        // When
        let diagnostic = unmatched_diagnostic(&entry);

        // Then
        assert_eq!(
            diagnostic.message,
            "Toctree entry 'gone' names no document in this project."
        );
    }

    #[test]
    fn test_reports_an_entry_naming_no_document() {
        // Given
        let docs = vec![Document::new(
            "index.rst".to_string(),
            vec![toctree_node(vec![document("missing")], false)],
        )];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(codes(&reported).contains(&DiagnosticCode::ToctreeMissingDocument));
        assert_eq!(reported[0].source_path, "index.rst");
    }

    #[test]
    fn test_names_the_document_of_the_other_format_and_the_entry_to_write() {
        // Given
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(
                    vec![
                        document("page.md"),
                        TocEntry::Glob {
                            pattern: "pa*.md".to_string(),
                            span: None,
                        },
                    ],
                    true,
                )],
            ),
            Document::new("page.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        let messages: Vec<&str> = reported[0]
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "Toctree entry 'page.md' names no document in this project: there is \
                 'page.rst', which the entry 'page' names.",
                "Toctree glob 'pa*.md' matched no document: there is 'page.rst', which the \
                 entry 'pa*' names."
            ]
        );
    }

    #[test]
    fn test_reports_a_glob_matching_nothing() {
        // Given
        let docs = vec![Document::new(
            "index.rst".to_string(),
            vec![toctree_node(
                vec![TocEntry::Glob {
                    pattern: "nope/*".to_string(),
                    span: None,
                }],
                true,
            )],
        )];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(codes(&reported).contains(&DiagnosticCode::ToctreeGlobNoMatch));
    }

    #[test]
    fn test_reports_a_document_listed_by_two_toctrees() {
        // Given — both `a` and `b` list `shared`.
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(vec![document("a"), document("b")], false)],
            ),
            Document::new(
                "a.rst".to_string(),
                vec![toctree_node(vec![document("shared")], false)],
            ),
            Document::new(
                "b.rst".to_string(),
                vec![toctree_node(vec![document("shared")], false)],
            ),
            Document::new("shared.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then — reported once, on the second toctree to claim it.
        let duplicates: Vec<_> = codes(&reported)
            .into_iter()
            .filter(|code| *code == DiagnosticCode::ToctreeDuplicateEntry)
            .collect();
        assert_eq!(duplicates.len(), 1);
    }

    #[test]
    fn test_reports_an_orphan_document() {
        // Given
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(vec![document("a")], false)],
            ),
            Document::new("a.rst".to_string(), vec![]),
            Document::new("stray.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        let orphans: Vec<_> = reported
            .iter()
            .filter(|entry| {
                entry
                    .diagnostics
                    .iter()
                    .any(|d| d.code == DiagnosticCode::ToctreeOrphanDocument)
            })
            .map(|entry| entry.source_path.clone())
            .collect();
        assert_eq!(orphans, vec!["stray.rst"]);
    }

    #[test]
    fn test_orphan_metadata_silences_the_orphan_warning() {
        // Given — the author said the omission is deliberate.
        let mut stray = Document::new("stray.rst".to_string(), vec![]);
        stray.metadata.insert("orphan".to_string(), String::new());
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(vec![document("a")], false)],
            ),
            Document::new("a.rst".to_string(), vec![]),
            stray,
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(!codes(&reported).contains(&DiagnosticCode::ToctreeOrphanDocument));
    }

    #[test]
    fn test_reports_documents_listed_only_where_the_navigation_does_not_reach() {
        // Given — two documents listing each other, and one an orphan lists.
        let listing = |path: &str, listed: &str| {
            Document::new(
                path.to_string(),
                vec![toctree_node(vec![document(listed)], false)],
            )
        };
        let mut orphan = listing("orphan.rst", "child");
        orphan.metadata.insert("orphan".to_string(), String::new());
        let docs = vec![
            Document::new("index.rst".to_string(), vec![]),
            listing("a.rst", "b"),
            listing("b.rst", "a"),
            orphan,
            Document::new("child.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then — of none is it said that no toctree lists it.
        let messages: Vec<&str> = reported
            .iter()
            .flat_map(|entry| entry.diagnostics.iter().map(|d| d.message.as_str()))
            .collect();
        let expected = ["a.rst", "b.rst", "child.rst"].map(|path| {
            format!(
                "Document '{path}' is in no toctree that the navigation reaches. Add it to one \
                 that is reached, or write ':orphan:' at the top of the file."
            )
        });
        assert_eq!(messages, expected);
    }

    #[test]
    fn test_a_document_that_another_includes_is_no_orphan() {
        // Given
        let mut index = Document::new(
            "index.rst".to_string(),
            vec![toctree_node(vec![document("a")], false)],
        );
        index.source_files = vec!["part.md".to_string()];
        let docs = vec![
            index,
            Document::new("a.rst".to_string(), vec![]),
            Document::new("part.md".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(!codes(&reported).contains(&DiagnosticCode::ToctreeOrphanDocument));
    }

    #[test]
    fn test_a_root_document_is_never_an_orphan() {
        // Given — the root is in no toctree by definition.
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(vec![document("a")], false)],
            ),
            Document::new("a.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(!codes(&reported).contains(&DiagnosticCode::ToctreeOrphanDocument));
    }

    /// A site whose front page, `docs/index.md`, no `root_doc` names, with
    /// `others` beside the page it lists.
    fn site_without_root_page(others: Vec<Document>) -> Vec<Document> {
        let home = toctree_node(vec![document("a")], false);
        let mut docs = vec![
            Document::new("docs/index.md".to_string(), vec![home]),
            Document::new("docs/a.md".to_string(), vec![]),
        ];
        docs.extend(others);
        docs
    }

    #[test]
    fn test_reports_each_document_that_could_be_the_front_page() {
        // Given
        let stray = Document::new("docs/stray.rst".to_string(), vec![]);

        // When
        let reported = diagnose(&site_without_root_page(vec![stray]));

        // Then
        assert_eq!(codes(&reported), [DiagnosticCode::ToctreeOrphanDocument; 2]);
        let [home, stray] = &reported[..] else {
            panic!("{reported:?}");
        };
        assert_eq!(home.source_path, "docs/index.md");
        assert!(home.diagnostics[0].message.contains("to 'docs/index'"));
        assert_eq!(stray.source_path, "docs/stray.rst");
    }

    #[test]
    fn test_a_single_possible_front_page_is_not_reported() {
        // Given a page marked as an orphan and one that another includes
        let mut marked = Document::new("docs/marked.md".to_string(), vec![]);
        marked
            .metadata
            .insert("orphan".to_string(), "True".to_string());
        let part = Document::new("docs/part.md".to_string(), vec![]);
        let mut docs = site_without_root_page(vec![marked, part]);
        docs[0].source_files = vec!["docs/part.md".to_string()];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(reported.is_empty(), "{reported:?}");
    }

    #[test]
    fn test_no_front_page_is_asked_for_where_none_can_be_set() {
        // Given
        let stray = Document::new("docs/stray.md".to_string(), vec![]);
        let docs = site_without_root_page(vec![stray]);
        let index =
            super::super::build_project_index(&docs, "index", &rinx_entity::EntitySchema::empty());
        let analyses = docs
            .iter()
            .map(|doc| (doc.path.clone(), DocumentAnalysis::of(doc, None)))
            .collect();

        // When
        let reported = collect_nav_diagnostics(&analyses, &index, false);

        // Then
        assert!(reported.is_empty(), "{reported:?}");
    }

    #[test]
    fn test_ambiguous_front_page_message_gives_the_remedy_of_the_format() {
        // When / Then
        assert!(ambiguous_front_page_message("d/a.rst").contains("':orphan:' at the top"));
        assert!(ambiguous_front_page_message("d/a.md").contains("in the front matter"));
    }

    #[test]
    fn test_is_unreachable_spares_roots_and_what_they_lead_to() {
        // Given
        let index = ProjectIndex {
            root_documents: vec!["index.rst".to_string()],
            page_order: vec!["index.rst".to_string(), "a.rst".to_string()],
            ..ProjectIndex::default()
        };

        // When / Then
        assert!(!is_unreachable(&"index.rst".to_string(), &index));
        assert!(!is_unreachable(&"a.rst".to_string(), &index));
        assert!(is_unreachable(&"b.rst".to_string(), &index));
    }

    #[test]
    fn test_a_well_formed_project_reports_nothing() {
        // Given
        let docs = vec![
            Document::new(
                "index.rst".to_string(),
                vec![toctree_node(vec![document("a")], false)],
            ),
            Document::new("a.rst".to_string(), vec![]),
        ];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(reported.is_empty(), "{reported:?}");
    }

    #[test]
    fn test_a_self_entry_does_not_count_as_a_duplicate_reference() {
        // Given — `index` lists itself with `self` and is also the root.
        let docs = vec![Document::new(
            "index.rst".to_string(),
            vec![toctree_node(
                vec![TocEntry::SelfRef {
                    title: None,
                    span: None,
                }],
                false,
            )],
        )];

        // When
        let reported = diagnose(&docs);

        // Then
        assert!(!codes(&reported).contains(&DiagnosticCode::ToctreeDuplicateEntry));
    }
}
