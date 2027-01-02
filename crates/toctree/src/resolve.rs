//! Turning a toctree's written entries into the documents they name.
//!
//! One function does this for every phase that needs it, because each needs it
//! against a *different* set of documents:
//!
//! | caller | universe | purpose |
//! |---|---|---|
//! | `rinx`'s `validate_toctree` | the Bazel `--allowed` deps | strict-deps enforcement |
//! | [`crate::build_project_index`] | every document in the project | numbering, page order, diagnostics |
//! | the renderer | the documents the index knows | rendering |
//!
//! That is why a glob is stored unexpanded in the AST and the index: expanding
//! it once, early, would leave the strict-deps check either reimplementing the
//! matcher against its narrower list, or not checking globs at all.

use rinx_ast::{
    RefusedPath, SourceFormat, Span, TocEntry, Toctree, ToctreeFlag, WrittenIn, find_docname,
    find_named_document, module_root, resolve_document_name, unknown_module_message,
};
use std::collections::BTreeSet;

use super::glob::matching_documents;

/// What one toctree entry turned out to name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TocTarget {
    /// A document in the project, by its path as the universe holds it.
    Document {
        doc_path: String,
        /// The author's explicit title, when they wrote one. `None` means the
        /// document's own title should be looked up instead.
        title: Option<String>,
        span: Option<Span>,
    },
    /// A link out of the project. It names no document, so no phase resolves,
    /// numbers or orders it.
    External {
        url: String,
        title: Option<String>,
        span: Option<Span>,
    },
}

/// An entry that named nothing, for the caller to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmatchedEntry {
    pub kind: UnmatchedKind,
    /// The entry as the author wrote it, for the diagnostic message.
    pub text: String,
    /// What it was resolved to against the document writing it: a name or a
    /// pattern from the source root, with a suffix only where one was written.
    pub resolved: String,
    /// What is wrong with the path itself, if anything is.
    pub path_fault: Option<PathFault>,
    /// Set when only the suffix the entry was written with keeps it from
    /// naming a document.
    pub other_format: Option<OtherFormat>,
    pub span: Option<Span>,
}

/// What is wrong with the path of a document, whichever documents there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathFault {
    /// No build follows it, for the reason given.
    Refused(String),
    /// It names a module that the universe has nothing of, as the text says.
    UnknownModule(String),
}

impl PathFault {
    /// What to tell the author.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Refused(message) | Self::UnknownModule(message) => message,
        }
    }

    /// What is wrong with the path of `written`, the name of a document or a
    /// pattern for several in `written_in`, where `has_module` knows the modules
    /// that are not at the source root. `None` where only the document is missing.
    pub fn of(
        written_in: WrittenIn<'_>,
        written: &str,
        has_module: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        match name_from_root(written_in, written) {
            Err(refused) if refused.names_unknown_module() => {
                Some(Self::UnknownModule(refused.reason()))
            }
            Err(refused) => Some(Self::Refused(refused.reason())),
            Ok(_) => written_in
                .unknown_module(written, has_module)
                .map(|module| Self::UnknownModule(unknown_module_message(module, "page"))),
        }
    }
}

/// The document an entry would name without the suffix it was written with,
/// which is that of another format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherFormat {
    /// The path of that document; a glob's first match.
    pub doc_path: String,
    /// The entry without its suffix.
    pub write: String,
}

impl OtherFormat {
    /// What a message about the entry says to do instead.
    #[must_use]
    pub fn advice(&self) -> String {
        format!(
            "there is '{}', which the entry '{}' names",
            self.doc_path, self.write
        )
    }

    /// What `find` knows about `resolved` without its format's suffix, for
    /// the entry `written` that matched nothing with it. `None` when it has
    /// no such suffix, or names nothing without it either.
    fn of(written: &str, resolved: &str, find: impl Fn(&str) -> Option<String>) -> Option<Self> {
        SourceFormat::of_path(resolved)?;
        Some(Self {
            doc_path: find(SourceFormat::docname(resolved))?,
            write: SourceFormat::docname(written).to_string(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnmatchedKind {
    /// A plain entry naming a document that is not in the universe.
    MissingDocument,
    /// A `:glob:` pattern that matched no document.
    GlobMatchedNothing,
}

/// The document an author means by `written` in the document
/// `written_in`, among those `find` knows by their paths — or `None`
/// when it knows no such document.
///
/// The one rule for a document named in running text or in a toctree, so a
/// page a `.. toctree::` reaches under a name is linked by `:doc:` under the
/// same name: resolved against the referencing document by [`name_from_root`],
/// then looked up by [`find_named_document`].
pub fn resolve_document<T>(
    written_in: WrittenIn<'_>,
    written: &str,
    find: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    find_named_document(&name_from_root(written_in, written).ok()?, find)
}

/// `written`, a document's name or a pattern for several, resolved against
/// the document containing it into a normalized path from the source root,
/// with a suffix only where one was written.
///
/// A leading `/` makes the name absolute — relative to the root of the
/// document's repository rather than to the referencing document — which is
/// Sphinx's rule, and a [`rinx_ast::ModulePath`] starts from the module it
/// names. Everything else is relative to the referencing document's
/// directory. Also as in Sphinx, a name does not climb above that root.
///
/// # Errors
///
/// As [`resolve_document_name`].
fn name_from_root(written_in: WrittenIn<'_>, written: &str) -> Result<String, RefusedPath> {
    let name = resolve_document_name(written, written_in)?;
    Ok(name.to_string_lossy().replace('\\', "/"))
}

/// Whether `universe`, paths of documents, has one of the module `name` that is
/// not at the source root.
fn has_documents_of(universe: &BTreeSet<String>, name: &str) -> bool {
    let root = module_root(name);
    universe
        .range(root.clone()..)
        .next()
        .is_some_and(|path| path.starts_with(&root))
}

/// Expands `toctree`'s entries into the documents and links they name.
///
/// `written_in` is the document containing the toctree, used to
/// resolve relative entries, to give `self` its meaning, and to keep a glob
/// from matching the document that wrote it. `universe` holds the path of
/// every document the caller considers to exist.
///
/// `:reversed:` is applied here, *after* expansion, so that a reversed glob
/// reverses its matches rather than only the pattern's position — and so that
/// navigation, page order and section numbering all see one order.
///
/// A `:glob:` pattern adds only documents no earlier entry of the toctree
/// has, as in Sphinx: `*` after some entries with a title stands for the
/// rest. Unlike Sphinx, one that is left with nothing to add is not reported,
/// since it did match.
#[must_use]
pub fn expand_toctree(
    toctree: &Toctree,
    written_in: WrittenIn<'_>,
    universe: &BTreeSet<String>,
) -> (Vec<TocTarget>, Vec<UnmatchedEntry>) {
    let owner = written_in.doc_path();
    let path_fault =
        |written: &str| PathFault::of(written_in, written, |it| has_documents_of(universe, it));
    let mut targets = Vec::new();
    let mut unmatched = Vec::new();
    let mut listed: BTreeSet<String> = BTreeSet::new();

    for entry in &toctree.entries {
        match entry {
            TocEntry::SelfRef { title, span } => targets.push(TocTarget::Document {
                doc_path: owner.to_string(),
                title: title.clone(),
                span: *span,
            }),
            TocEntry::External { title, url, span } => targets.push(TocTarget::External {
                url: url.clone(),
                title: title.clone(),
                span: *span,
            }),
            TocEntry::Document {
                title,
                docname,
                span,
            } => {
                if let Some(doc_path) =
                    resolve_document(written_in, docname, |path| universe.get(path).cloned())
                {
                    listed.insert(doc_path.clone());
                    targets.push(TocTarget::Document {
                        doc_path,
                        title: title.clone(),
                        span: *span,
                    });
                } else {
                    let resolved = name_from_root(written_in, docname).unwrap_or_default();
                    let other_format = OtherFormat::of(docname, &resolved, |name| {
                        find_docname(name, |path| universe.get(path).cloned())
                    });
                    unmatched.push(UnmatchedEntry {
                        kind: UnmatchedKind::MissingDocument,
                        text: docname.clone(),
                        path_fault: path_fault(docname),
                        resolved,
                        other_format,
                        span: *span,
                    });
                }
            }
            TocEntry::Glob { pattern, span } => {
                // A pattern is written relative to the referencing document
                // just as a plain entry is, so it is resolved the same way
                // before matching.
                let resolved = name_from_root(written_in, pattern).unwrap_or_default();
                let matched =
                    matching_documents(&resolved, universe.iter().map(String::as_str), written_in);
                if matched.is_empty() {
                    let other_format = OtherFormat::of(pattern, &resolved, |stripped| {
                        matching_documents(
                            stripped,
                            universe.iter().map(String::as_str),
                            written_in,
                        )
                        .first()
                        .map(ToString::to_string)
                    });
                    unmatched.push(UnmatchedEntry {
                        kind: UnmatchedKind::GlobMatchedNothing,
                        text: pattern.clone(),
                        path_fault: path_fault(pattern),
                        other_format,
                        resolved,
                        span: *span,
                    });
                }
                for doc_path in matched {
                    if listed.insert(doc_path.to_string()) {
                        targets.push(TocTarget::Document {
                            doc_path: doc_path.to_string(),
                            title: None,
                            span: *span,
                        });
                    }
                }
            }
        }
    }

    if toctree.options.has(ToctreeFlag::Reversed) {
        targets.reverse();
    }

    (targets, unmatched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{ModuleName, ToctreeOptions};

    fn universe(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|p| (*p).to_string()).collect()
    }

    fn toctree(entries: Vec<TocEntry>) -> Toctree {
        Toctree {
            entries,
            options: ToctreeOptions::default(),
        }
    }

    fn document(docname: &str) -> TocEntry {
        TocEntry::Document {
            title: None,
            docname: docname.to_string(),
            span: None,
        }
    }

    fn glob(pattern: &str) -> TocEntry {
        TocEntry::Glob {
            pattern: pattern.to_string(),
            span: None,
        }
    }

    fn resolved_paths(targets: &[TocTarget]) -> Vec<String> {
        targets
            .iter()
            .filter_map(|target| match target {
                TocTarget::Document { doc_path, .. } => Some(doc_path.clone()),
                TocTarget::External { .. } => None,
            })
            .collect()
    }

    /// The document of `known` that `written` names in `owner`.
    fn resolved(owner: &str, written: &str, known: &[&str]) -> Option<String> {
        let known = universe(known);
        resolve_document(WrittenIn::new(owner, None), written, |path| {
            known.get(path).cloned()
        })
    }

    #[test]
    fn test_resolve_document_finds_a_document_of_either_format() {
        // Given
        let known = ["intro.rst", "usage.md"];

        // When / Then
        assert_eq!(
            resolved("index.rst", "intro", &known).as_deref(),
            Some("intro.rst")
        );
        assert_eq!(
            resolved("index.rst", "usage", &known).as_deref(),
            Some("usage.md")
        );
    }

    #[test]
    fn test_resolve_document_takes_a_suffix_at_its_word() {
        // Given
        let known = ["intro.rst"];

        // When / Then
        assert_eq!(
            resolved("index.rst", "intro.rst", &known).as_deref(),
            Some("intro.rst")
        );
        assert_eq!(resolved("index.rst", "intro.md", &known), None);
    }

    #[test]
    fn test_resolve_document_is_relative_to_the_referencing_document() {
        // Given / When
        let found = resolved(
            "docs/index.rst",
            "team_a/index",
            &["docs/team_a/index.rst", "team_a/index.rst"],
        );

        // Then
        assert_eq!(found.as_deref(), Some("docs/team_a/index.rst"));
    }

    #[test]
    fn test_name_from_root_resolves_parent_segments() {
        // Given / When / Then
        assert_eq!(
            name_from_root(
                WrittenIn::new("docs/team_a/index.rst", None),
                "../team_b/index"
            ),
            Ok("docs/team_b/index".to_string())
        );
    }

    #[test]
    fn test_name_from_root_treats_a_leading_slash_as_source_root_relative() {
        // Given — Sphinx's absolute-docname form.
        let name = name_from_root(WrittenIn::new("docs/team_a/index.rst", None), "/intro");

        // When / Then — not `docs/team_a/intro`.
        assert_eq!(name, Ok("intro".to_string()));
    }

    #[test]
    fn test_expand_toctree_follows_an_entry_into_another_module() {
        // Given
        let maindocs = ModuleName::new("maindocs").unwrap();
        let glob = |pattern: &str| TocEntry::Glob {
            pattern: pattern.to_string(),
            span: None,
        };
        let universe = universe(&[
            "a.rst",
            "guide/b.rst",
            "_external/extdocs/a.rst",
            "_external/extdocs/guide/b.rst",
        ]);
        let toctree = toctree(vec![
            document("extdocs:/a"),
            glob("extdocs:/**"),
            document("maindocs:/a"),
            glob("maindocs:/**"),
        ]);
        for owner in ["index.rst", "_external/extdocs/guide/index.rst"] {
            // When
            let written_in = WrittenIn::new(owner, Some(&maindocs));
            let (targets, unmatched) = expand_toctree(&toctree, written_in, &universe);

            // Then — and a glob stays in the module it names
            assert!(unmatched.is_empty());
            assert_eq!(
                resolved_paths(&targets),
                [
                    "_external/extdocs/a.rst",
                    "_external/extdocs/guide/b.rst",
                    "a.rst",
                    "guide/b.rst"
                ]
            );
        }
    }

    #[test]
    fn test_expand_toctree_says_what_is_wrong_with_a_path() {
        // Given
        let toctree = toctree(vec![
            document("/_external/extdocs/a"),
            document("typo:/a"),
            document("extdocs:/none"),
        ]);
        let universe = universe(&["_external/extdocs/a.rst"]);

        // When
        let (targets, unmatched) =
            expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe);

        // Then
        assert!(targets.is_empty());
        let [spelling, unknown, missing] = &unmatched[..] else {
            panic!("{unmatched:?}");
        };
        assert!(matches!(
            &spelling.path_fault,
            Some(PathFault::Refused(why)) if why.ends_with("write 'extdocs:/a'")
        ));
        assert!(matches!(
            &unknown.path_fault,
            Some(PathFault::UnknownModule(why)) if why.contains("a module 'typo' here")
        ));
        assert_eq!(missing.path_fault, None);
        assert_eq!(missing.resolved, "_external/extdocs/none");
    }

    #[test]
    fn test_expand_toctree_resolves_a_plain_document_entry() {
        // Given
        let toctree = toctree(vec![document("intro")]);

        // When
        let (targets, unmatched) = expand_toctree(
            &toctree,
            WrittenIn::new("index.rst", None),
            &universe(&["intro.rst"]),
        );

        // Then
        assert!(unmatched.is_empty());
        assert_eq!(resolved_paths(&targets), vec!["intro.rst"]);
    }

    #[test]
    fn test_expand_toctree_mixes_both_formats() {
        // Given — a Markdown page named with and without its suffix, and a
        // glob reaching both formats
        let toctree = toctree(vec![
            document("usage"),
            document("usage.md"),
            TocEntry::Glob {
                pattern: "api/*".to_string(),
                span: None,
            },
        ]);
        let universe = universe(&["api/client.rst", "api/server.md", "usage.md"]);

        // When
        let (targets, unmatched) =
            expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe);

        // Then
        assert!(unmatched.is_empty());
        assert_eq!(
            resolved_paths(&targets),
            ["usage.md", "usage.md", "api/client.rst", "api/server.md"]
        );
    }

    #[test]
    fn test_expand_toctree_reports_a_document_outside_the_universe() {
        // Given
        let toctree = toctree(vec![document("missing")]);

        // When
        let (targets, unmatched) = expand_toctree(
            &toctree,
            WrittenIn::new("index.rst", None),
            &universe(&["intro.rst"]),
        );

        // Then
        assert!(targets.is_empty());
        assert_eq!(unmatched.len(), 1);
        assert_eq!(unmatched[0].kind, UnmatchedKind::MissingDocument);
        assert_eq!(unmatched[0].text, "missing");
    }

    #[test]
    fn test_expand_toctree_resolves_self_to_the_owning_document() {
        // Given
        let toctree = toctree(vec![TocEntry::SelfRef {
            title: Some("Overview".to_string()),
            span: None,
        }]);

        // When
        let (targets, unmatched) = expand_toctree(
            &toctree,
            WrittenIn::new("guide/index.rst", None),
            &universe(&[]),
        );

        // Then — `self` needs no entry in the universe; it is the owner.
        assert!(unmatched.is_empty());
        assert_eq!(
            targets,
            vec![TocTarget::Document {
                doc_path: "guide/index.rst".to_string(),
                title: Some("Overview".to_string()),
                span: None,
            }]
        );
    }

    #[test]
    fn test_expand_toctree_passes_an_external_link_through_unresolved() {
        // Given
        let toctree = toctree(vec![TocEntry::External {
            title: Some("Upstream".to_string()),
            url: "https://example.org".to_string(),
            span: None,
        }]);

        // When
        let (targets, unmatched) =
            expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe(&[]));

        // Then — never looked up, so never missing.
        assert!(unmatched.is_empty());
        assert_eq!(
            targets,
            vec![TocTarget::External {
                url: "https://example.org".to_string(),
                title: Some("Upstream".to_string()),
                span: None,
            }]
        );
    }

    #[test]
    fn test_expand_toctree_expands_a_glob_in_sorted_order() {
        // Given
        let toctree = toctree(vec![TocEntry::Glob {
            pattern: "api/*".to_string(),
            span: None,
        }]);
        let universe = universe(&["api/server.rst", "api/client.rst", "intro.rst"]);

        // When
        let (targets, unmatched) =
            expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe);

        // Then
        assert!(unmatched.is_empty());
        assert_eq!(
            resolved_paths(&targets),
            vec!["api/client.rst", "api/server.rst"]
        );
    }

    #[test]
    fn test_expand_toctree_resolves_a_glob_relative_to_the_referencing_document() {
        // Given — a pattern written in a nested document.
        let toctree = toctree(vec![TocEntry::Glob {
            pattern: "*".to_string(),
            span: None,
        }]);
        let universe = universe(&["guide/index.rst", "guide/setup.rst", "intro.rst"]);

        // When
        let (targets, _) =
            expand_toctree(&toctree, WrittenIn::new("guide/index.rst", None), &universe);

        // Then — matches inside `guide/`, and not the owner or the top level.
        assert_eq!(resolved_paths(&targets), vec!["guide/setup.rst"]);
    }

    #[test]
    fn test_expand_toctree_adds_no_document_twice_by_a_glob() {
        // Given — an entry, and two patterns that match its document as well.
        let glob = |pattern: &str| TocEntry::Glob {
            pattern: pattern.to_string(),
            span: None,
        };
        let toctree = toctree(vec![document("setup"), glob("s*"), glob("*")]);
        let universe = universe(&["index.rst", "intro.rst", "setup.rst"]);

        // When
        let (targets, unmatched) =
            expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe);

        // Then — `s*` adds nothing, but it did match.
        assert_eq!(resolved_paths(&targets), vec!["setup.rst", "intro.rst"]);
        assert!(unmatched.is_empty());
    }

    #[test]
    fn test_expand_toctree_reports_a_glob_that_matched_nothing() {
        // Given
        let toctree = toctree(vec![TocEntry::Glob {
            pattern: "nope/*".to_string(),
            span: None,
        }]);

        // When
        let (targets, unmatched) = expand_toctree(
            &toctree,
            WrittenIn::new("index.rst", None),
            &universe(&["intro.rst"]),
        );

        // Then
        assert!(targets.is_empty());
        assert_eq!(unmatched.len(), 1);
        assert_eq!(unmatched[0].kind, UnmatchedKind::GlobMatchedNothing);
        assert_eq!(unmatched[0].text, "nope/*");
    }

    #[test]
    fn test_expand_toctree_records_what_an_unmatched_entry_resolved_to() {
        // Given — both entries written relative to `guide/index.rst`
        let toctree = toctree(vec![
            document("../missing"),
            TocEntry::Glob {
                pattern: "nope/*".to_string(),
                span: None,
            },
        ]);

        // When
        let (_, unmatched) = expand_toctree(
            &toctree,
            WrittenIn::new("guide/index.rst", None),
            &universe(&[]),
        );

        // Then — each from the source root, with no suffix it was not given
        let resolved: Vec<&str> = unmatched
            .iter()
            .map(|entry| entry.resolved.as_str())
            .collect();
        assert_eq!(resolved, ["missing", "guide/nope/*"]);
    }

    #[test]
    fn test_expand_toctree_reverses_after_expanding() {
        // Given — `:reversed:` over a glob plus a plain entry.
        let mut toctree = toctree(vec![
            TocEntry::Glob {
                pattern: "api/*".to_string(),
                span: None,
            },
            document("intro"),
        ]);
        toctree.options.set(ToctreeFlag::Reversed);
        let universe = universe(&["api/client.rst", "api/server.rst", "intro.rst"]);

        // When
        let (targets, _) = expand_toctree(&toctree, WrittenIn::new("index.rst", None), &universe);

        // Then — the glob's own matches are reversed too, not just its slot.
        assert_eq!(
            resolved_paths(&targets),
            vec!["intro.rst", "api/server.rst", "api/client.rst"]
        );
    }

    #[test]
    fn test_expand_toctree_keeps_written_order_without_reversed() {
        // Given
        let toctree = toctree(vec![document("b"), document("a")]);

        // When
        let (targets, _) = expand_toctree(
            &toctree,
            WrittenIn::new("index.rst", None),
            &universe(&["a.rst", "b.rst"]),
        );

        // Then
        assert_eq!(resolved_paths(&targets), vec!["b.rst", "a.rst"]);
    }

    #[test]
    fn test_expand_toctree_keeps_an_explicit_title() {
        // Given
        let toctree = toctree(vec![TocEntry::Document {
            title: Some("Getting started".to_string()),
            docname: "intro".to_string(),
            span: None,
        }]);

        // When
        let (targets, _) = expand_toctree(
            &toctree,
            WrittenIn::new("index.rst", None),
            &universe(&["intro.rst"]),
        );

        // Then
        assert_eq!(
            targets[0],
            TocTarget::Document {
                doc_path: "intro.rst".to_string(),
                title: Some("Getting started".to_string()),
                span: None,
            }
        );
    }

    #[test]
    fn test_an_entry_with_the_other_suffix_gets_the_document_and_the_entry_to_write() {
        // Given
        let tree = toctree(vec![document("page.md"), document("/sub/other.rst")]);

        // When
        let (_, unmatched) = expand_toctree(
            &tree,
            WrittenIn::new("index.rst", None),
            &universe(&["page.rst", "sub/other.md"]),
        );

        // Then
        let found: Vec<_> = unmatched
            .iter()
            .map(|entry| entry.other_format.clone())
            .collect();
        assert_eq!(
            found,
            [
                Some(OtherFormat {
                    doc_path: "page.rst".to_string(),
                    write: "page".to_string(),
                }),
                Some(OtherFormat {
                    doc_path: "sub/other.md".to_string(),
                    write: "/sub/other".to_string(),
                }),
            ]
        );
    }

    #[test]
    fn test_an_entry_naming_no_document_of_either_format_gets_no_other_one() {
        // Given
        let tree = toctree(vec![
            document("gone.md"),
            document("gone"),
            glob("gone*.md"),
            glob("gone*"),
        ]);

        // When
        let (_, unmatched) = expand_toctree(
            &tree,
            WrittenIn::new("index.rst", None),
            &universe(&["page.rst"]),
        );

        // Then
        assert_eq!(unmatched.len(), 4);
        assert!(unmatched.iter().all(|entry| entry.other_format.is_none()));
    }

    #[test]
    fn test_a_glob_with_the_other_suffix_gets_the_first_document_and_the_glob_to_write() {
        // Given
        let tree = toctree(vec![glob("sub/*.md")]);

        // When
        let (_, unmatched) = expand_toctree(
            &tree,
            WrittenIn::new("index.rst", None),
            &universe(&["sub/b.rst", "sub/a.rst"]),
        );

        // Then
        assert_eq!(
            unmatched[0].other_format,
            Some(OtherFormat {
                doc_path: "sub/a.rst".to_string(),
                write: "sub/*".to_string(),
            })
        );
    }

    #[test]
    fn test_other_format_advice_says_what_is_there_and_what_to_write() {
        // Given
        let other = OtherFormat {
            doc_path: "page.rst".to_string(),
            write: "page".to_string(),
        };

        // When / Then
        assert_eq!(
            other.advice(),
            "there is 'page.rst', which the entry 'page' names"
        );
    }
}
