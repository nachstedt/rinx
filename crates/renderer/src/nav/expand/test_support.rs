//! What the tests of the expansion share.

use super::expand_toctree_entries;
use crate::nav::entry::ResolvedNavEntry;
use rinx_ast::{SectionId, TocEntry, Toctree, ToctreeOptions};
use rinx_index::{
    DocumentOutline, DocumentToctree, OutlineSection, ProjectIndex, ToctreeParent, ToctreePlace,
};

pub(super) fn toctree(docnames: &[&str]) -> Toctree {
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

pub(super) fn section(title: &str, children: Vec<OutlineSection>) -> OutlineSection {
    OutlineSection {
        title: title.to_string(),
        id: SectionId::from_title(title),
        children,
    }
}

/// An index knowing `docs` (docname without extension → title).
pub(super) fn index_of(docs: &[(&str, &str)]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (docname, title) in docs {
        index
            .document_titles
            .insert(format!("{docname}.rst"), (*title).to_string());
    }
    index
}

/// A compact shape of the rendered tree: titles, children in parentheses.
pub(super) fn shape(entries: &[ResolvedNavEntry]) -> String {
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

pub(super) fn document_entry_named(docname: &str) -> TocEntry {
    TocEntry::Document {
        title: Some("Shown".to_string()),
        docname: docname.to_string(),
        span: None,
    }
}

pub(super) fn glob_entry(pattern: &str) -> TocEntry {
    TocEntry::Glob {
        pattern: pattern.to_string(),
        span: None,
    }
}

pub(super) fn expand(toctree: &Toctree, index: &ProjectIndex) -> Vec<ResolvedNavEntry> {
    expand_toctree_entries(toctree, "index.rst", index, "index", "index.rst")
}

pub(super) fn placed(toctree: Toctree, parent: ToctreeParent, before: usize) -> DocumentToctree {
    DocumentToctree {
        toctree,
        place: ToctreePlace {
            parent,
            sections_before: before,
        },
    }
}

/// An index of `guide`, which holds the sections One, with Sub in it, and
/// Two, `a` below its title, `b` below Sub in One, and `c` at its end.
pub(super) fn guide_with_toctrees_among_its_sections() -> ProjectIndex {
    let mut index = index_of(&[("guide", "Guide"), ("a", "A"), ("b", "B"), ("c", "C")]);
    index.document_outlines.insert(
        "guide.rst".to_string(),
        DocumentOutline {
            sections: vec![
                section("One", vec![section("Sub", vec![])]),
                section("Two", vec![]),
            ],
            ..DocumentOutline::default()
        },
    );
    let one = ToctreeParent::Section(SectionId::from_title("One"));
    index.toctrees.insert(
        "guide.rst".to_string(),
        vec![
            placed(toctree(&["a"]), ToctreeParent::Title, 0),
            placed(toctree(&["b"]), one, 1),
            placed(toctree(&["c"]), ToctreeParent::Title, 2),
        ],
    );
    index
}

/// An index of `guide`, which has the titles One, with Sub in it, and Two,
/// with `a` in it; `b` stands above both.
pub(super) fn guide_with_two_titles() -> ProjectIndex {
    let mut index = index_of(&[("guide", "One"), ("a", "A"), ("b", "B")]);
    index.document_outlines.insert(
        "guide.rst".to_string(),
        DocumentOutline {
            sections: vec![
                section("One", vec![section("Sub", vec![])]),
                section("Two", vec![]),
            ],
            title_section: Some(SectionId::from_title("One")),
            ..DocumentOutline::default()
        },
    );
    let two = ToctreeParent::Section(SectionId::from_title("Two"));
    index.toctrees.insert(
        "guide.rst".to_string(),
        vec![
            placed(toctree(&["b"]), ToctreeParent::Page, 0),
            placed(toctree(&["a"]), two, 0),
        ],
    );
    index
}
