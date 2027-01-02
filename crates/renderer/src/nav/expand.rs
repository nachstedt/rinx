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
//!
//! # What a page contributes
//!
//! A page is listed as what stands at its top ([`ProjectIndex::toc_of_page`]):
//! its title, all of them side by side where it has several, and the entries of
//! a toctree beside them. A page without a title has no entry of its own, only
//! those of its toctrees.

use std::collections::BTreeSet;

use rinx_ast::{TocEntry, Toctree, ToctreeFlag};
use rinx_index::{DocumentToctree, OutlineSection, ProjectIndex, TocItem};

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
        universe: index
            .documents
            .iter()
            .chain(index.document_titles.keys())
            .cloned()
            .collect(),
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
/// index knows a title for. An entry naming any other links nothing.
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
    let (targets, _) = rinx_toctree::expand_toctree(
        &toctree,
        index.written_in(owner),
        &navigable_documents(index),
    );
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

    let (targets, _) =
        rinx_toctree::expand_toctree(toctree, walk.index.written_in(owner), &walk.universe);
    targets
        .into_iter()
        .flat_map(|target| match target {
            rinx_toctree::TocTarget::External { url, title, .. } => {
                vec![ResolvedNavEntry::External {
                    title: title.unwrap_or_else(|| url.clone()),
                    href: minijinja::Value::from_safe_string(url),
                }]
            }
            rinx_toctree::TocTarget::Document {
                doc_path,
                title,
                span: _,
            } => document_entries(walk, &doc_path, title.as_deref(), depth, ancestors),
        })
        .collect()
}

/// What the toctree entry naming `doc_path` shows at `depth`, with whatever the
/// walk is still allowed to nest inside it. `written_title` is the title written
/// on that entry.
fn document_entries(
    walk: &Walk<'_>,
    doc_path: &str,
    written_title: Option<&str>,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    // A document already on the ancestor chain would nest inside itself, so it
    // is emitted as a leaf and the cycle stops there.
    if !ancestors.insert(doc_path.to_string()) {
        if written_title.is_none() && !walk.index.document_titles.contains_key(doc_path) {
            return Vec::new();
        }
        return vec![page_entry(walk, doc_path, written_title, Vec::new())];
    }

    let mut entries = Vec::new();
    for item in walk.index.toc_of_page(doc_path) {
        match item {
            TocItem::Toctree(placed) => {
                entries.extend(nested_entries(walk, placed, doc_path, depth, ancestors));
            }
            TocItem::Title(section) => {
                let children = entries_below(walk, doc_path, section, depth, ancestors);
                // Of several titles, Sphinx would drop the one written on the
                // toctree entry; it stands for the page, so the page shows it.
                entries.push(page_entry(walk, doc_path, written_title, children));
            }
            TocItem::Section(section) => {
                let mut entry = section_entry(walk, doc_path, section, depth, ancestors);
                // A further title of the page, whose children are the page's.
                if let ResolvedNavEntry::Page { is_ancestor, .. } = &mut entry {
                    *is_ancestor |= doc_path == walk.current_doc;
                }
                entries.push(entry);
            }
        }
    }
    ancestors.remove(doc_path);
    entries
}

/// The entry of the page at `doc_path` itself, with `children` below it.
fn page_entry(
    walk: &Walk<'_>,
    doc_path: &str,
    written_title: Option<&str>,
    children: Vec<ResolvedNavEntry>,
) -> ResolvedNavEntry {
    ResolvedNavEntry::Page {
        title: document_title(doc_path, written_title, walk.index),
        href: document_href(doc_path, None, walk.from_doc),
        anchor: None,
        secnumber: secnumber_for(walk.index, doc_path, None),
        is_current: doc_path == walk.current_doc,
        is_ancestor: children.iter().any(ResolvedNavEntry::contains_current),
        children,
    }
}

/// The entries at `depth` of `placed`, a toctree inside the listed `doc_path`.
fn nested_entries(
    walk: &Walk<'_>,
    placed: &DocumentToctree,
    doc_path: &str,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    // A `:hidden:` toctree contributes structure but displays nothing, so it is
    // skipped unless the toctree being rendered asked for it.
    if placed.toctree.options.has(ToctreeFlag::Hidden) && !walk.include_hidden {
        return Vec::new();
    }
    expand_one(walk, &placed.toctree, doc_path, depth, ancestors)
}

/// What nests under `section` of `doc_path`, itself at `depth`, or under the
/// lone title of the page for `None`: the sections in it and the entries of the
/// toctrees written among them. `:titlesonly:` leaves the entries alone, of all
/// toctrees below.
fn entries_below(
    walk: &Walk<'_>,
    doc_path: &str,
    section: Option<&OutlineSection>,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> Vec<ResolvedNavEntry> {
    if !walk.within_depth(depth + 1) {
        return Vec::new();
    }
    let mut entries = Vec::new();
    for item in walk.index.toc_below(doc_path, section) {
        match item {
            TocItem::Toctree(placed) => {
                entries.extend(nested_entries(walk, placed, doc_path, depth + 1, ancestors));
            }
            TocItem::Section(section) if walk.titles_only => {
                entries.extend(entries_below(
                    walk,
                    doc_path,
                    Some(section),
                    depth,
                    ancestors,
                ));
            }
            TocItem::Section(section) => {
                entries.push(section_entry(walk, doc_path, section, depth + 1, ancestors));
            }
            // Stands at the top of a page only.
            TocItem::Title(_) => {}
        }
    }
    entries
}

/// One section of `doc_path`, with what nests under it.
fn section_entry(
    walk: &Walk<'_>,
    doc_path: &str,
    section: &OutlineSection,
    depth: usize,
    ancestors: &mut BTreeSet<String>,
) -> ResolvedNavEntry {
    let children = entries_below(walk, doc_path, Some(section), depth, ancestors);
    ResolvedNavEntry::Page {
        title: section.title.clone(),
        href: document_href(doc_path, Some(&section.id), walk.from_doc),
        anchor: Some(section.id.clone()),
        secnumber: secnumber_for(walk.index, doc_path, Some(&section.id)),
        // A section is never "the current page"; the document holding it is.
        is_current: false,
        is_ancestor: children.iter().any(ResolvedNavEntry::contains_current),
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
mod depth_tests;
#[cfg(test)]
mod entry_documents_tests;
#[cfg(test)]
mod listing_tests;
#[cfg(test)]
mod page_order_tests;
#[cfg(test)]
mod test_support;
