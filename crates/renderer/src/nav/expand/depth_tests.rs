//! Tests of `:maxdepth:`, `:titlesonly:` and hidden toctrees.

use super::test_support::{
    expand, guide_with_toctrees_among_its_sections, index_of, section, shape, toctree,
};
use rinx_ast::ToctreeFlag;
use rinx_index::{DocumentOutline, DocumentToctree, ToctreePlace};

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
fn test_titlesonly_keeps_the_pages_listed_inside_sections() {
    // Given
    let index = guide_with_toctrees_among_its_sections();
    let mut toctree = toctree(&["guide"]);
    toctree.options.set(ToctreeFlag::TitlesOnly);

    // When
    let all = expand(&toctree, &index);
    toctree.options.maxdepth = std::num::NonZeroUsize::new(1);
    let first_level = expand(&toctree, &index);

    // Then — directly below the page, whatever section they are in
    assert_eq!(shape(&all), "Guide(A,B,C)");
    assert_eq!(shape(&first_level), "Guide");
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
            place: ToctreePlace::default(),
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
            place: ToctreePlace::default(),
        }],
    );
    let mut outer = toctree(&["guide"]);
    outer.options.set(ToctreeFlag::IncludeHidden);

    // When
    let entries = expand(&outer, &index);

    // Then
    assert_eq!(shape(&entries), "Guide(Setup)");
}
