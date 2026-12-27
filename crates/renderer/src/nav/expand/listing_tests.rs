//! Tests of the entries of a toctree: documents, links, cycles and the current page.

use super::test_support::{expand, glob_entry, index_of, section, shape, toctree};
use super::{expand_toctree_entries, sidebar_groups};
use crate::nav::collapse::SidebarTree;
use crate::nav::entry::ResolvedNavEntry;
use rinx_ast::{TocEntry, Toctree, ToctreeOptions};
use rinx_index::{DocumentOutline, DocumentToctree, ProjectIndex, ToctreePlace};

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
            place: ToctreePlace::default(),
        }],
    );

    // When
    let entries = expand(&toctree(&["guide"]), &index);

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
            place: ToctreePlace::default(),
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
                place: ToctreePlace::default(),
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
            place: ToctreePlace::default(),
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
            place: ToctreePlace::default(),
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
