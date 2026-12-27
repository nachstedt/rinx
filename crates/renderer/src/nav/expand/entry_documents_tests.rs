//! Tests of the documents an entry links.

use super::test_support::{document_entry_named, glob_entry, index_of};
use super::{entry_documents, navigable_documents};
use rinx_ast::TocEntry;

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
    let climbing = entry_documents(&document_entry_named("../setup"), "guide/intro.rst", &index);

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
