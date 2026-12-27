//! Walking a toctree's entries into the tree of pages and sections it shows.
//!
//! This is where `:maxdepth:`, `:titlesonly:` and `:includehidden:` actually
//! take effect, and where cycles are broken. It works from the *graph* stored
//! in the index — each document's toctrees plus each document's section
//! outline — rather than from a pre-flattened tree, which is what lets two
//! toctrees in one document, with different options, render differently.
//!
//! # Depth
//!
//! Documents and sections share one counter, which is Sphinx's rule and the
//! reason `:maxdepth: 2` over a set of chapter files shows each chapter's own
//! sections but not the contents of any toctree inside them. A toctree's own
//! entries are depth 1.

use std::collections::BTreeSet;

use rinx_ast::{SectionId, TocEntry, Toctree, ToctreeFlag};
use rinx_index::{OutlineSection, ProjectIndex};

use super::collapse::SidebarTree;
use super::entry::{ResolvedNavEntry, SidebarGroup};
use super::resolve::{document_href, document_title};
use crate::nav::secnumber::secnumber_for;

/// Everything the walk needs that does not change as it descends.
struct Walk<'a> {
    index: &'a ProjectIndex,
    /// The site-relative logical path of the page being rendered, which every
    /// href is computed relative to.
    from_doc: &'a str,
    /// The path of the page being rendered, so the current entry can be
    /// marked.
    current_doc: &'a str,
    /// The path of every document the index knows.
    universe: BTreeSet<String>,
    /// `:maxdepth:` — `None` is unlimited.
    maxdepth: Option<usize>,
    /// `:titlesonly:` — drop section entries entirely.
    titles_only: bool,
    /// `:includehidden:` — descend into a referenced document's own `:hidden:`
    /// toctrees as well.
    include_hidden: bool,
}

impl Walk<'_> {
    /// Whether an entry at `depth` may still be emitted.
    const fn within_depth(&self, depth: usize) -> bool {
        match self.maxdepth {
            Some(maxdepth) => depth <= maxdepth,
            None => true,
        }
    }
}

/// Expands one toctree into the entries it displays.
///
/// `owner` is the path of the document containing the directive.
#[must_use]
pub(crate) fn expand_toctree_entries(
    toctree: &Toctree,
    owner: &str,
    index: &ProjectIndex,
    from_doc: &str,
    current_doc: &str,
) -> Vec<ResolvedNavEntry> {
    let walk = Walk {
        index,
        from_doc,
        current_doc,
        universe: navigable_documents(index),
        maxdepth: toctree.options.maxdepth.map(std::num::NonZeroUsize::get),
        titles_only: toctree.options.has(ToctreeFlag::TitlesOnly),
        include_hidden: toctree.options.has(ToctreeFlag::IncludeHidden),
    };

    // The ancestor chain, so a document cannot be nested inside itself. It is
    // an ancestor set rather than a global seen-set, so a document legitimately
    // referenced from two branches still appears in both.
    let mut ancestors = BTreeSet::new();
    ancestors.insert(owner.to_string());

    expand_one(&walk, toctree, owner, 1, &mut ancestors)
}

/// The path of every document a toctree entry may lead to: the documents the
/// index knows a title for, which is what an entry naming any other is drawn
/// without.
fn navigable_documents(index: &ProjectIndex) -> BTreeSet<String> {
    index.document_titles.keys().cloned().collect()
}

/// The paths of the documents `entry`, written in a toctree of the
/// document `owner`, links — one for a document or `self`, every match for a
/// glob, none for an external link or a document the index does not know —
/// as the toctree's own expansion links them.
#[must_use]
pub(crate) fn entry_documents(entry: &TocEntry, owner: &str, index: &ProjectIndex) -> Vec<String> {
    let toctree = Toctree {
        entries: vec![entry.clone()],
        ..Toctree::default()
    };
    let (targets, _) = rinx_toctree::expand_toctree(&toctree, owner, &navigable_documents(index));
    targets
        .into_iter()
        .filter_map(|target| match target {
            rinx_toctree::TocTarget::Document { doc_path, .. } => Some(doc_path),
            rinx_toctree::TocTarget::External { .. } => None,
        })
        .collect()
}

/// The entries of `toctree`, whose directive lives in `owner`, at `depth`.
fn expand_one(
    walk: &Walk<'_>,
    toctree: &Toctree,
    owner: &str,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    if !walk.within_depth(depth) {
        return Vec::new();
    }

    let (targets, _) = rinx_toctree::expand_toctree(toctree, owner, &walk.universe);
    targets
        .into_iter()
        .map(|target| match target {
            rinx_toctree::TocTarget::External { url, title, .. } => ResolvedNavEntry::External {
                title: title.unwrap_or_else(|| url.clone()),
                href: minijinja::Value::from_safe_string(url),
            },
            rinx_toctree::TocTarget::Document {
                doc_path,
                title,
                span: _,
            } => document_entry(walk, &doc_path, title.as_deref(), depth, ancestors),
        })
        .collect()
}

/// One document entry, with whatever the walk is still allowed to nest inside
/// it.
fn document_entry(
    walk: &Walk<'_>,
    doc_path: &str,
    explicit_title: Option<&str>,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> ResolvedNavEntry {
    let title = document_title(doc_path, explicit_title, walk.index);
    let href = document_href(doc_path, None, walk.from_doc);
    let secnumber = secnumber_for(walk.index, doc_path, None);
    let is_current = doc_path == walk.current_doc;

    // A document already on the ancestor chain would nest inside itself, so it
    // is emitted as a leaf and the cycle stops there.
    let children = if ancestors.insert(doc_path.to_string()) {
        let nested = children_of(walk, doc_path, depth, ancestors);
        ancestors.remove(doc_path);
        nested
    } else {
        Vec::new()
    };

    let is_ancestor = children.iter().any(ResolvedNavEntry::contains_current);

    ResolvedNavEntry::Page {
        title,
        href,
        anchor: None,
        secnumber,
        is_current,
        is_ancestor,
        children,
    }
}

/// What nests under `doc_path`: its own sections, with the entries of its own
/// toctrees spliced in wherever those directives were written.
fn children_of(
    walk: &Walk<'_>,
    doc_path: &str,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    if !walk.within_depth(depth + 1) {
        return Vec::new();
    }

    let mut children = Vec::new();

    if !walk.titles_only
        && let Some(outline) = walk.index.document_outlines.get(doc_path)
    {
        for section in &outline.sections {
            children.push(section_entry(walk, doc_path, section, depth + 1, ancestors));
        }
    }

    // Toctrees written before the document's first section belong to the
    // document itself. Ones written inside a section were spliced in there by
    // `section_entry`, so they are not repeated here.
    children.extend(nested_toctree_entries(
        walk, doc_path, None, depth, ancestors,
    ));

    children
}

/// The entries of every toctree in `doc_path` that was written inside
/// `section` (or, for `None`, at the document level).
fn nested_toctree_entries(
    walk: &Walk<'_>,
    doc_path: &str,
    section: Option<&SectionId>,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    let Some(toctrees) = walk.index.toctrees.get(doc_path) else {
        return Vec::new();
    };

    toctrees
        .iter()
        .filter(|placed| placed.section.as_ref() == section)
        // A `:hidden:` toctree contributes structure but displays nothing, so
        // it is skipped unless the toctree being rendered asked for it.
        .filter(|placed| walk.include_hidden || !placed.toctree.options.has(ToctreeFlag::Hidden))
        .flat_map(|placed| expand_one(walk, &placed.toctree, doc_path, depth + 1, ancestors))
        .collect()
}

/// One section of `doc_path`, its subsections, and any toctree written inside
/// it.
fn section_entry(
    walk: &Walk<'_>,
    doc_path: &str,
    section: &OutlineSection,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> ResolvedNavEntry {
    let mut children = Vec::new();
    if walk.within_depth(depth + 1) {
        for child in &section.children {
            children.push(section_entry(walk, doc_path, child, depth + 1, ancestors));
        }
        children.extend(nested_toctree_entries(
            walk,
            doc_path,
            Some(&section.id),
            depth,
            ancestors,
        ));
    }

    let is_ancestor = children.iter().any(ResolvedNavEntry::contains_current);

    ResolvedNavEntry::Page {
        title: section.title.clone(),
        href: document_href(doc_path, Some(&section.id), walk.from_doc),
        anchor: Some(section.id.clone()),
        secnumber: secnumber_for(walk.index, doc_path, Some(&section.id)),
        // A section is never "the current page"; the document holding it is.
        is_current: false,
        is_ancestor,
        children,
    }
}

/// The sidebar's entries, a group for each toctree of the root documents that
/// has any: expanded, then shaped as `tree` asks.
///
/// The sidebar expands the same tree on every page — only `is_current` and
/// `is_ancestor` differ — so it always expands with `:includehidden:` in
/// effect. A `:hidden:` toctree exists precisely to contribute structure the
/// sidebar shows while the page body does not.
#[must_use]
pub(crate) fn sidebar_groups(
    index: &ProjectIndex,
    from_doc: &str,
    current_doc: &str,
    tree: SidebarTree,
) -> Vec<SidebarGroup> {
    let mut groups = Vec::new();
    for root in &index.root_documents {
        let Some(toctrees) = index.toctrees.get(root) else {
            continue;
        };
        for placed in toctrees {
            // The sidebar honours each toctree's own `:maxdepth:` and
            // `:titlesonly:`, but never its `:hidden:` — see above.
            let mut toctree = placed.toctree.clone();
            toctree.options.set(ToctreeFlag::IncludeHidden);
            let entries = expand_toctree_entries(&toctree, root, index, from_doc, current_doc);
            if !entries.is_empty() {
                groups.push(SidebarGroup {
                    caption: toctree.options.caption,
                    entries: tree.shape(entries),
                });
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::ToctreeOptions;
    use rinx_index::{DocumentOutline, DocumentToctree, OutlineSection};

    fn toctree(docnames: &[&str]) -> Toctree {
        Toctree {
            entries: docnames
                .iter()
                .map(|docname| TocEntry::Document {
                    title: None,
                    docname: (*docname).to_string(),
                    span: None,
                })
                .collect(),
            options: ToctreeOptions::default(),
        }
    }

    fn section(title: &str, children: Vec<OutlineSection>) -> OutlineSection {
        OutlineSection {
            title: title.to_string(),
            id: SectionId::from_title(title),
            children,
        }
    }

    /// An index knowing `docs` (docname without extension → title).
    fn index_of(docs: &[(&str, &str)]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for (docname, title) in docs {
            index
                .document_titles
                .insert(format!("{docname}.rst"), (*title).to_string());
        }
        index
    }

    /// A compact shape of the rendered tree: titles, children in parentheses.
    fn shape(entries: &[ResolvedNavEntry]) -> String {
        entries
            .iter()
            .map(|entry| {
                if entry.children().is_empty() {
                    entry.title().to_string()
                } else {
                    format!("{}({})", entry.title(), shape(entry.children()))
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn document_entry_named(docname: &str) -> TocEntry {
        TocEntry::Document {
            title: Some("Shown".to_string()),
            docname: docname.to_string(),
            span: None,
        }
    }

    fn glob_entry(pattern: &str) -> TocEntry {
        TocEntry::Glob {
            pattern: pattern.to_string(),
            span: None,
        }
    }

    #[test]
    fn test_navigable_documents_are_the_titled_documents() {
        // Given
        let index = index_of(&[("index", "Home"), ("guide/setup", "Setup")]);

        // When
        let documents = navigable_documents(&index);

        // Then
        assert_eq!(
            documents.into_iter().collect::<Vec<_>>(),
            vec!["guide/setup.rst".to_string(), "index.rst".to_string()]
        );
    }

    #[test]
    fn test_entry_documents_resolves_a_document_relative_to_its_owner() {
        // Given
        let index = index_of(&[("guide/setup", "Setup"), ("setup", "Other")]);

        // When
        let documents = entry_documents(&document_entry_named("setup"), "guide/intro.rst", &index);

        // Then
        assert_eq!(documents, vec!["guide/setup.rst".to_string()]);
    }

    #[test]
    fn test_entry_documents_resolves_an_absolute_and_a_climbing_name() {
        // Given
        let index = index_of(&[("setup", "Setup")]);

        // When
        let absolute = entry_documents(&document_entry_named("/setup"), "guide/intro.rst", &index);
        let climbing =
            entry_documents(&document_entry_named("../setup"), "guide/intro.rst", &index);

        // Then
        assert_eq!(absolute, vec!["setup.rst".to_string()]);
        assert_eq!(climbing, absolute);
    }

    #[test]
    fn test_entry_documents_leads_self_to_its_owner() {
        // Given
        let entry = TocEntry::SelfRef {
            title: None,
            span: None,
        };

        // When
        let documents = entry_documents(&entry, "index.rst", &index_of(&[]));

        // Then
        assert_eq!(documents, vec!["index.rst".to_string()]);
    }

    #[test]
    fn test_entry_documents_lists_every_match_of_a_glob_but_its_owner() {
        // Given
        let index = index_of(&[("api/b", "B"), ("api/a", "A"), ("api/index", "API")]);

        // When
        let documents = entry_documents(&glob_entry("*"), "api/index.rst", &index);

        // Then
        assert_eq!(
            documents,
            vec!["api/a.rst".to_string(), "api/b.rst".to_string()]
        );
    }

    #[test]
    fn test_entry_documents_is_empty_for_an_external_link_or_a_missing_document() {
        // Given
        let index = index_of(&[("index", "Home")]);
        let external = TocEntry::External {
            title: None,
            url: "https://example.org".to_string(),
            span: None,
        };

        // When / Then
        assert!(entry_documents(&external, "index.rst", &index).is_empty());
        assert!(entry_documents(&document_entry_named("gone"), "index.rst", &index).is_empty());
    }

    fn expand(toctree: &Toctree, index: &ProjectIndex) -> Vec<ResolvedNavEntry> {
        expand_toctree_entries(toctree, "index.rst", index, "index", "index.rst")
    }

    #[test]
    fn test_expand_lists_the_documents_the_toctree_names() {
        // Given
        let index = index_of(&[("intro", "Introduction"), ("guide", "Guide")]);

        // When
        let entries = expand(&toctree(&["intro", "guide"]), &index);

        // Then
        assert_eq!(shape(&entries), "Introduction,Guide");
    }

    #[test]
    fn test_expand_lists_documents_of_both_formats() {
        // Given
        let mut index = index_of(&[("intro", "Introduction")]);
        index
            .document_titles
            .insert("guide.md".to_string(), "Guide".to_string());
        index.document_outlines.insert(
            "guide.md".to_string(),
            DocumentOutline {
                sections: vec![section("Install", vec![])],
                title_section: None,
                object_sections: Vec::new(),
            },
        );
        let globbed = Toctree {
            entries: vec![glob_entry("*")],
            options: ToctreeOptions::default(),
        };

        // When / Then
        assert_eq!(
            shape(&expand(&toctree(&["intro", "guide"]), &index)),
            "Introduction,Guide(Install)"
        );
        assert_eq!(
            shape(&expand(&globbed, &index)),
            "Guide(Install),Introduction"
        );
    }

    #[test]
    fn test_expand_nests_a_referenced_documents_sections() {
        // Given — the default behaviour `:titlesonly:` switches off.
        let mut index = index_of(&[("guide", "Guide")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Install", vec![section("From Source", vec![])])],
            },
        );

        // When
        let entries = expand(&toctree(&["guide"]), &index);

        // Then
        assert_eq!(shape(&entries), "Guide(Install(From Source))");
    }

    #[test]
    fn test_titlesonly_drops_section_entries() {
        // Given
        let mut index = index_of(&[("guide", "Guide")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Install", vec![])],
            },
        );
        let mut toctree = toctree(&["guide"]);
        toctree.options.set(ToctreeFlag::TitlesOnly);

        // When
        let entries = expand(&toctree, &index);

        // Then
        assert_eq!(shape(&entries), "Guide");
    }

    #[test]
    fn test_maxdepth_counts_documents_and_sections_on_one_counter() {
        // Given — `:maxdepth: 2` shows the document (depth 1) and its
        // top-level sections (depth 2), but not their subsections.
        let mut index = index_of(&[("guide", "Guide")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Install", vec![section("From Source", vec![])])],
            },
        );
        let mut toctree = toctree(&["guide"]);
        toctree.options.maxdepth = std::num::NonZeroUsize::new(2);

        // When
        let entries = expand(&toctree, &index);

        // Then
        assert_eq!(shape(&entries), "Guide(Install)");
    }

    #[test]
    fn test_maxdepth_of_one_shows_documents_alone() {
        // Given
        let mut index = index_of(&[("guide", "Guide")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Install", vec![])],
            },
        );
        let mut toctree = toctree(&["guide"]);
        toctree.options.maxdepth = std::num::NonZeroUsize::new(1);

        // When
        let entries = expand(&toctree, &index);

        // Then
        assert_eq!(shape(&entries), "Guide");
    }

    #[test]
    fn test_two_toctrees_with_different_maxdepth_render_differently() {
        // Given — the headline regression: before this rewrite both toctrees
        // in one document rendered the same list, because the renderer looked
        // the *document* up in a flattened tree instead of using the
        // directive's own entries and options.
        let mut index = index_of(&[("guide", "Guide")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Install", vec![])],
            },
        );

        let shallow = {
            let mut toctree = toctree(&["guide"]);
            toctree.options.maxdepth = std::num::NonZeroUsize::new(1);
            toctree
        };
        let deep = toctree(&["guide"]);

        // When
        let shallow_entries = expand(&shallow, &index);
        let deep_entries = expand(&deep, &index);

        // Then
        assert_eq!(shape(&shallow_entries), "Guide");
        assert_eq!(shape(&deep_entries), "Guide(Install)");
        assert_ne!(shape(&shallow_entries), shape(&deep_entries));
    }

    #[test]
    fn test_two_toctrees_listing_different_documents_render_differently() {
        // Given
        let index = index_of(&[("a", "Alpha"), ("b", "Beta")]);

        // When
        let first = expand(&toctree(&["a"]), &index);
        let second = expand(&toctree(&["b"]), &index);

        // Then
        assert_eq!(shape(&first), "Alpha");
        assert_eq!(shape(&second), "Beta");
    }

    #[test]
    fn test_expand_descends_into_a_referenced_documents_own_toctree() {
        // Given
        let mut index = index_of(&[("guide", "Guide"), ("setup", "Setup")]);
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: toctree(&["setup"]),
                section: None,
            }],
        );

        // When
        let entries = expand(&toctree(&["guide"]), &index);

        // Then
        assert_eq!(shape(&entries), "Guide(Setup)");
    }

    #[test]
    fn test_expand_splices_a_nested_toctree_under_the_section_it_was_written_in() {
        // Given — Sphinx puts a toctree's entries where the directive sits.
        let mut index = index_of(&[("guide", "Guide"), ("setup", "Setup")]);
        index.document_outlines.insert(
            "guide.rst".to_string(),
            DocumentOutline {
                title_section: None,
                object_sections: Vec::new(),
                sections: vec![section("Advanced", vec![])],
            },
        );
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: toctree(&["setup"]),
                section: Some(SectionId::from_title("Advanced")),
            }],
        );

        // When
        let entries = expand(&toctree(&["guide"]), &index);

        // Then — Setup is under Advanced, not beside it.
        assert_eq!(shape(&entries), "Guide(Advanced(Setup))");
    }

    #[test]
    fn test_expand_skips_a_hidden_nested_toctree_by_default() {
        // Given
        let mut index = index_of(&[("guide", "Guide"), ("setup", "Setup")]);
        let hidden = {
            let mut toctree = toctree(&["setup"]);
            toctree.options.set(ToctreeFlag::Hidden);
            toctree
        };
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: hidden,
                section: None,
            }],
        );

        // When
        let entries = expand(&toctree(&["guide"]), &index);

        // Then
        assert_eq!(shape(&entries), "Guide");
    }

    #[test]
    fn test_includehidden_descends_into_a_hidden_nested_toctree() {
        // Given
        let mut index = index_of(&[("guide", "Guide"), ("setup", "Setup")]);
        let hidden = {
            let mut toctree = toctree(&["setup"]);
            toctree.options.set(ToctreeFlag::Hidden);
            toctree
        };
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: hidden,
                section: None,
            }],
        );
        let mut outer = toctree(&["guide"]);
        outer.options.set(ToctreeFlag::IncludeHidden);

        // When
        let entries = expand(&outer, &index);

        // Then
        assert_eq!(shape(&entries), "Guide(Setup)");
    }

    #[test]
    fn test_expand_breaks_a_cycle() {
        // Given — guide references back to index.
        let mut index = index_of(&[("index", "Home"), ("guide", "Guide")]);
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: toctree(&["index"]),
                section: None,
            }],
        );

        // When
        let entries = expand(&toctree(&["guide"]), &index);

        // Then — Home appears once as a leaf, and the walk terminates.
        assert_eq!(shape(&entries), "Guide(Home)");
    }

    #[test]
    fn test_expand_allows_one_document_in_two_branches() {
        // Given — shared is referenced from both left and right, which is not
        // a cycle.
        let mut index = index_of(&[("left", "Left"), ("right", "Right"), ("shared", "Shared")]);
        for owner in ["left", "right"] {
            index.toctrees.insert(
                format!("{owner}.rst"),
                vec![DocumentToctree {
                    toctree: toctree(&["shared"]),
                    section: None,
                }],
            );
        }

        // When
        let entries = expand(&toctree(&["left", "right"]), &index);

        // Then
        assert_eq!(shape(&entries), "Left(Shared),Right(Shared)");
    }

    #[test]
    fn test_expand_renders_an_external_entry_without_children() {
        // Given
        let index = ProjectIndex::default();
        let toctree = Toctree {
            entries: vec![TocEntry::External {
                title: Some("Upstream".to_string()),
                url: "https://example.org".to_string(),
                span: None,
            }],
            options: ToctreeOptions::default(),
        };

        // When
        let entries = expand(&toctree, &index);

        // Then
        assert_eq!(
            entries,
            vec![ResolvedNavEntry::External {
                title: "Upstream".to_string(),
                href: minijinja::Value::from_safe_string("https://example.org".to_string()),
            }]
        );
    }

    #[test]
    fn test_expand_labels_an_untitled_external_entry_with_its_url() {
        // Given
        let index = ProjectIndex::default();
        let toctree = Toctree {
            entries: vec![TocEntry::External {
                title: None,
                url: "https://example.org".to_string(),
                span: None,
            }],
            options: ToctreeOptions::default(),
        };

        // When
        let entries = expand(&toctree, &index);

        // Then
        assert_eq!(entries[0].title(), "https://example.org");
    }

    #[test]
    fn test_expand_marks_the_current_page() {
        // Given
        let index = index_of(&[("intro", "Introduction"), ("guide", "Guide")]);

        // When — rendering from `guide`.
        let entries = expand_toctree_entries(
            &toctree(&["intro", "guide"]),
            "index.rst",
            &index,
            "guide",
            "guide.rst",
        );

        // Then
        assert!(!entries[0].contains_current());
        assert!(entries[1].contains_current());
    }

    #[test]
    fn test_expand_marks_an_ancestor_of_the_current_page() {
        // Given — the current page is nested under `guide`.
        let mut index = index_of(&[("guide", "Guide"), ("setup", "Setup")]);
        index.toctrees.insert(
            "guide.rst".to_string(),
            vec![DocumentToctree {
                toctree: toctree(&["setup"]),
                section: None,
            }],
        );

        // When
        let entries = expand_toctree_entries(
            &toctree(&["guide"]),
            "index.rst",
            &index,
            "setup",
            "setup.rst",
        );

        // Then
        let ResolvedNavEntry::Page { is_ancestor, .. } = &entries[0] else {
            panic!("expected a page entry");
        };
        assert!(is_ancestor);
    }

    #[test]
    fn test_expand_resolves_self_to_the_owning_document() {
        // Given
        let index = index_of(&[("index", "Home")]);
        let toctree = Toctree {
            entries: vec![TocEntry::SelfRef {
                title: None,
                span: None,
            }],
            options: ToctreeOptions::default(),
        };

        // When
        let entries = expand(&toctree, &index);

        // Then — and no infinite recursion, since the owner starts as an
        // ancestor.
        assert_eq!(shape(&entries), "Home");
    }

    #[test]
    fn test_sidebar_groups_keep_the_caption_of_each_toctree() {
        // Given — a root with a captioned toctree, one without a caption, and
        // one that leads nowhere
        let captioned = |docname: &str, caption: Option<&str>| {
            let mut toctree = toctree(&[docname]);
            toctree.options.caption = caption.map(str::to_string);
            DocumentToctree {
                toctree,
                section: None,
            }
        };
        let mut index = ProjectIndex {
            root_documents: vec!["index.rst".to_string()],
            ..ProjectIndex::default()
        };
        for docname in ["index.rst", "a.rst", "b.rst"] {
            index
                .document_titles
                .insert(docname.to_string(), docname.to_string());
        }
        index.toctrees.insert(
            "index.rst".to_string(),
            vec![
                captioned("a", Some("Start")),
                captioned("missing", Some("Nothing")),
                captioned("b", None),
            ],
        );

        // When
        let groups = sidebar_groups(&index, "index", "index.rst", SidebarTree::Full);

        // Then
        let shown: Vec<(Option<&str>, &str)> = groups
            .iter()
            .map(|group| (group.caption.as_deref(), group.entries[0].title()))
            .collect();
        assert_eq!(shown, [(Some("Start"), "a.rst"), (None, "b.rst")]);
    }
}
