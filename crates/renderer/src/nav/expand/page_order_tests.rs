//! Tests of what a page contributes: its titles, sections and toctrees, in order.

use super::expand_toctree_entries;
use super::test_support::{
    document_entry_named, expand, guide_with_toctrees_among_its_sections, guide_with_two_titles,
    index_of, placed, section, shape, toctree,
};
use crate::nav::collapse::SidebarTree;
use crate::nav::entry::ResolvedNavEntry;
use rinx_ast::{SectionId, TocEntry, Toctree, ToctreeFlag};
use rinx_index::{DocumentOutline, DocumentToctree, ToctreeParent, ToctreePlace};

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
            place: ToctreePlace {
                parent: ToctreeParent::Section(SectionId::from_title("Advanced")),
                sections_before: 0,
            },
        }],
    );

    // When
    let entries = expand(&toctree(&["guide"]), &index);

    // Then — Setup is under Advanced, not beside it.
    assert_eq!(shape(&entries), "Guide(Advanced(Setup))");
}

#[test]
fn test_expand_lists_toctrees_and_sections_in_the_order_of_the_page() {
    // Given
    let index = guide_with_toctrees_among_its_sections();

    // When
    let entries = expand(&toctree(&["guide"]), &index);

    // Then
    assert_eq!(shape(&entries), "Guide(A,One(Sub,B),Two,C)");
}

#[test]
fn test_expand_lists_several_titles_of_a_page_side_by_side() {
    // Given
    let index = guide_with_two_titles();
    let mut toctree = toctree(&["guide"]);

    // When
    let entries = expand(&toctree, &index);
    toctree.options.set(ToctreeFlag::TitlesOnly);
    let titles = expand(&toctree, &index);

    // Then — the first one links the page itself
    assert_eq!(shape(&entries), "B,One(Sub),Two(A)");
    assert_eq!(shape(&titles), "B,One,Two(A)");
    let anchors: Vec<_> = entries
        .iter()
        .map(|entry| match entry {
            ResolvedNavEntry::Page { anchor, .. } => anchor.as_ref().map(SectionId::as_str),
            ResolvedNavEntry::External { .. } => None,
        })
        .collect();
    assert_eq!(anchors, [None, None, Some("two")]);
}

#[test]
fn test_a_written_title_replaces_the_first_of_several() {
    // Given
    let toctree = Toctree {
        entries: vec![document_entry_named("guide")],
        ..Toctree::default()
    };

    // When
    let entries = expand(&toctree, &guide_with_two_titles());

    // Then
    assert_eq!(shape(&entries), "B,Shown(Sub),Two(A)");
}

#[test]
fn test_every_title_of_the_current_page_stays_open() {
    // Given
    let index = guide_with_two_titles();

    // When
    let entries = expand_toctree_entries(
        &toctree(&["guide"]),
        "index.rst",
        &index,
        "guide",
        "guide.rst",
    );

    // Then
    assert_eq!(
        shape(&SidebarTree::CurrentBranch.shape(entries)),
        "B,One(Sub),Two(A)"
    );
}

#[test]
fn test_a_page_without_a_title_is_replaced_by_the_pages_it_lists() {
    // Given
    let mut index = index_of(&[("a", "A"), ("b", "B")]);
    index.documents.insert("list.rst".to_string());
    let mut listed = toctree(&["a"]);
    listed.entries.push(TocEntry::SelfRef {
        title: Some("Here".to_string()),
        span: None,
    });
    listed.entries.push(TocEntry::SelfRef {
        title: None,
        span: None,
    });
    index.toctrees.insert(
        "list.rst".to_string(),
        vec![placed(listed, ToctreeParent::Page, 0)],
    );
    let mut toctree = toctree(&["list", "b"]);
    toctree.options.maxdepth = std::num::NonZeroUsize::new(1);

    // When
    let entries = expand(&toctree, &index);

    // Then — an entry leading back to it has only the title written there
    assert_eq!(shape(&entries), "A,Here,B");
}
